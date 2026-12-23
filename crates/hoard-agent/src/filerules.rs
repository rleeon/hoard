//! The "File types" panel: which types of one tracked folder this machine backs
//! up and syncs, over what the automatic rules decide.
//!
//! The rule itself, and how two machines agree on a type, is the kernel's
//! ([`hoard_core::kernel::fileclass::FileRules`]). Here it is stored and the
//! panel's list is built.
//!
//! The record lives in `<state_dir>/file-rules.json`, keyed by folder like
//! [`crate::learned`]: the folder is a save's identity, and the walk that needs
//! the rule only has the folder in hand. The app writes it and the service reads
//! it, so a read checks the file's stamp first.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use anyhow::Result;
use hoard_core::kernel::fileclass::{self, FileClass, FileRules};
use serde::{Deserialize, Serialize};

use crate::filegroup::FileGroup;

/// Files a folder is listed with at most. Only the panel walks this way.
const MAX_FILES: usize = 200_000;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    folders: BTreeMap<String, FileRules>,
}

fn key(root: &Path) -> String {
    crate::filegroup::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn record_path() -> Result<PathBuf> {
    Ok(crate::config::CliConfig::state_dir()?.join("file-rules.json"))
}

struct Cache {
    stamp: Option<(SystemTime, u64)>,
    record: Record,
}

fn cache() -> &'static Mutex<Option<Cache>> {
    static CACHE: OnceLock<Mutex<Option<Cache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn stamp_of(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// The folder's rule. Empty when the user never touched the panel, which is
/// every folder but a handful, so the common case is one `stat` of a file that
/// is not there.
pub fn for_folder(root: &Path) -> FileRules {
    let Ok(path) = record_path() else {
        return FileRules::default();
    };
    let mut guard = cache().lock().unwrap_or_else(|p| p.into_inner());
    let stamp = stamp_of(&path);
    if stamp.is_none() {
        return FileRules::default();
    }
    let fresh = guard.as_ref().is_some_and(|c| c.stamp == stamp);
    if !fresh {
        let record = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        *guard = Some(Cache { stamp, record });
    }
    let record = &guard.as_ref().expect("filled above").record;
    record.folders.get(&key(root)).cloned().unwrap_or_default()
}

/// Lowercase, no leading dot, no blanks; a type in both lists stays unticked. A
/// single file is kept as it is on disk, and never one outside the folder.
fn normalized(rules: FileRules) -> FileRules {
    let clean = |set: BTreeSet<String>| -> BTreeSet<String> {
        set.into_iter()
            .map(|t| t.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|t| !t.contains('/') && !t.contains('\\'))
            .collect()
    };
    let exclude = clean(rules.exclude);
    let include = clean(rules.include)
        .into_iter()
        .filter(|t| !exclude.contains(t))
        .collect();
    let skip = rules
        .skip
        .into_iter()
        .map(|f| f.trim().replace('\\', "/"))
        .filter(|f| !f.is_empty() && !f.starts_with('/') && !f.split('/').any(|part| part == ".."))
        .collect();
    FileRules {
        include,
        exclude,
        skip,
    }
}

/// Replaces the folder's rule. An empty one removes the entry.
pub fn set(root: &Path, rules: FileRules) -> Result<()> {
    let path = record_path()?;
    let rules = normalized(rules);
    let mut guard = cache().lock().unwrap_or_else(|p| p.into_inner());
    let mut record: Record = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if rules.is_empty() {
        record.folders.remove(&key(root));
    } else {
        record.folders.insert(key(root), rules);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic_write::write_atomic(&path, &serde_json::to_vec_pretty(&record)?)?;
    *guard = Some(Cache {
        stamp: stamp_of(&path),
        record,
    });
    Ok(())
}

/// The empty file every [`fileclass::shared_mark`] is uploaded from. `None` if it
/// cannot be made, and then the marks are left out: the ticked files still go
/// up, the other machines just will not write them.
pub(crate) fn mark_source() -> Option<PathBuf> {
    static MARK: OnceLock<Option<PathBuf>> = OnceLock::new();
    MARK.get_or_init(|| {
        let path = crate::config::CliConfig::state_dir()
            .ok()?
            .join("file-rules.mark");
        let empty = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() == 0);
        if !empty {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).ok()?;
            }
            std::fs::write(&path, b"")
                .map_err(
                    |e| tracing::warn!(error = %e, "file rules: couldn't create the mark file"),
                )
                .ok()?;
        }
        Some(path)
    })
    .clone()
}

// ---- the panel's list

/// What the automatic rules do with a type, before the user says anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Auto {
    /// Backed up and written on the other machines.
    Save,
    /// Backed up as insurance, never written elsewhere on its own.
    Copy,
    /// Left out.
    Off,
}

/// Why the automatic rules leave a type out, for the panel's note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    /// A crash dump.
    Dump,
    /// OS litter, temporaries, Steam's own bookkeeping.
    Junk,
    /// The game's own files, in a folder that holds the install.
    Game,
    /// Learn mode has not seen the game write it.
    Learn,
    /// Taken out by hand in learn mode.
    Removed,
}

#[derive(Debug, Clone, Serialize)]
pub struct TypeRow {
    /// Lowercase, no dot; `""` for files without one.
    pub ext: String,
    pub files: u64,
    pub bytes: u64,
    pub auto: Auto,
    /// When the type is [`Auto::Save`], its files the automatic rules only
    /// copy (a `GraphicsSettings.json` next to `.json` saves)…
    pub copies: u64,
    /// …and the ones they leave out. Either makes the row's box half-ticked.
    pub left_out: u64,
    pub reason: Option<Reason>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileTypes {
    pub rows: Vec<TypeRow>,
    pub rules: FileRules,
    /// The save is one file, not a folder: it is always copied whole and the
    /// panel has nothing to choose.
    pub single_file: bool,
}

#[derive(Default)]
struct Tally {
    files: u64,
    bytes: u64,
    save: u64,
    copy: u64,
    off: u64,
    reason: Option<Reason>,
}

fn is_dump(rel: &str) -> bool {
    matches!(
        fileclass::file_type(rel).as_str(),
        "dmp" | "mdmp" | "stackdump"
    )
}

/// One file of a type, for the panel to leave out on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypeFile {
    /// Relative to the folder, `/`-separated.
    pub path: String,
    pub bytes: u64,
    pub skipped: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TypeFiles {
    pub files: Vec<TypeFile>,
    /// How many more there are past the ones listed.
    pub more: usize,
}

/// Files a type is listed with. The heaviest go first, which are the ones
/// anybody wants out.
const MAX_TYPE_FILES: usize = 300;

/// The files of one type in `root`. The ones already left out are always there,
/// on disk or not, so they can be put back.
pub fn files_of_type(root: &Path, ext: &str) -> Result<TypeFiles> {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let rules = for_folder(root);
    let mut files = Vec::new();
    each_file(
        root,
        |_| false,
        |rel, size| {
            if fileclass::file_type(rel) == ext {
                files.push(TypeFile {
                    skipped: rules.skips(rel),
                    path: rel.to_string(),
                    bytes: size,
                });
            }
        },
    );
    for gone in rules.skip.iter().filter(|f| fileclass::file_type(f) == ext) {
        if !files
            .iter()
            .any(|f| f.path.to_lowercase() == gone.to_lowercase())
        {
            files.push(TypeFile {
                path: gone.clone(),
                bytes: 0,
                skipped: true,
            });
        }
    }
    files.sort_by(|a, b| {
        b.skipped
            .cmp(&a.skipped)
            .then(b.bytes.cmp(&a.bytes))
            .then(a.path.cmp(&b.path))
    });
    let more = files.len().saturating_sub(MAX_TYPE_FILES);
    files.truncate(MAX_TYPE_FILES);
    Ok(TypeFiles { files, more })
}

/// Every file the panel counts: what is under `root`, or only the game's own
/// when the save is a name inside a shared folder.
fn each_file(root: &Path, prunes: impl Fn(&str) -> bool, mut on_file: impl FnMut(&str, u64)) {
    let group = FileGroup::of(root);
    let base = group.as_ref().map_or(root, |g| g.dir.as_path());
    let mut seen = 0usize;
    let mut stack = vec![base.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            let Ok(rel) = path.strip_prefix(base) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if ft.is_dir() {
                if !prunes(&rel) && !rel.eq_ignore_ascii_case(fileclass::SHARED_MARK_DIR) {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file()
                || fileclass::in_junk_location(&rel)
                || group.as_ref().is_some_and(|g| !g.owns(&rel))
            {
                continue;
            }
            seen += 1;
            if seen > MAX_FILES {
                return;
            }
            on_file(&rel, entry.metadata().map(|m| m.len()).unwrap_or(0));
        }
    }
}

/// The panel's rows for `root`: every type on disk with what the automatic
/// rules make of it, plus the types the rule names that are not there yet.
/// Walks the whole folder without reading a byte; for a page the user opened.
pub fn types(root: &Path, slug: &str) -> Result<FileTypes> {
    let rules = for_folder(root);
    if root.is_file() {
        return Ok(FileTypes {
            rows: Vec::new(),
            rules,
            single_file: true,
        });
    }
    let filter = crate::backup::SourceFilter::for_slug(slug);
    let narrowing = crate::backup::Narrowing::automatic(root, &filter);

    let mut tally: BTreeMap<String, Tally> = BTreeMap::new();
    each_file(
        root,
        |rel| narrowing.prunes(rel),
        |rel, size| {
            let t = tally.entry(fileclass::file_type(rel)).or_default();
            t.files += 1;
            t.bytes += size;
            match fileclass::classify(rel, &filter.shields) {
                FileClass::Junk => {
                    t.off += 1;
                    t.reason.get_or_insert(if is_dump(rel) {
                        Reason::Dump
                    } else {
                        Reason::Junk
                    });
                }
                class => match narrowing.left_out_because(rel, size) {
                    Some(reason) => {
                        t.off += 1;
                        t.reason.get_or_insert(reason);
                    }
                    None if class == FileClass::DeviceLocal => t.copy += 1,
                    None => t.save += 1,
                },
            }
        },
    );

    let mut rows: Vec<TypeRow> = tally
        .into_iter()
        .map(|(ext, t)| {
            let auto = if t.save > 0 {
                Auto::Save
            } else if t.copy > 0 {
                Auto::Copy
            } else {
                Auto::Off
            };
            TypeRow {
                ext,
                files: t.files,
                bytes: t.bytes,
                auto,
                copies: if auto == Auto::Save { t.copy } else { 0 },
                left_out: if auto == Auto::Save { t.off } else { 0 },
                reason: if auto == Auto::Off { t.reason } else { None },
            }
        })
        .collect();
    for ext in rules.include.iter().chain(rules.exclude.iter()) {
        if !rows.iter().any(|r| &r.ext == ext) {
            rows.push(TypeRow {
                ext: ext.clone(),
                files: 0,
                bytes: 0,
                auto: Auto::Off,
                copies: 0,
                left_out: 0,
                reason: None,
            });
        }
    }
    // What the backup keeps first, then by weight: the panel is read top-down.
    rows.sort_by(|a, b| {
        let rank = |r: &TypeRow| match r.auto {
            Auto::Save => 0,
            Auto::Copy => 1,
            Auto::Off => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(b.bytes.cmp(&a.bytes))
            .then(a.ext.cmp(&b.ext))
    });
    Ok(FileTypes {
        rows,
        rules,
        single_file: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_cleaned_and_unticked_wins() {
        let r = normalized(FileRules {
            include: [".INI", " cfg ", "log", "a/b"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            exclude: ["log"].iter().map(|s| s.to_string()).collect(),
            skip: ["replays\\big.sav", "../out.sav", "/etc/passwd", " "]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        });
        assert_eq!(
            r.skip.into_iter().collect::<Vec<_>>(),
            vec!["replays/big.sav".to_string()]
        );
        assert_eq!(
            r.include.into_iter().collect::<Vec<_>>(),
            vec!["cfg".to_string(), "ini".to_string()]
        );
        assert_eq!(
            r.exclude.into_iter().collect::<Vec<_>>(),
            vec!["log".to_string()]
        );
    }
}
