//! Which files of a game's whole folder are its saves, learned by watching the
//! game play.
//!
//! About 1,800 games in the catalogue point at a folder that holds the whole
//! game: the installation (~800) or the game's own folder under the profile,
//! mods, screenshots and replays included (~1,000). Uploading it whole is what
//! sent one self-hoster's evening into four refusals of 16-24 GB folders
//! (Hoard-help, 01-11-2026); keeping only the files the catalogue names leaves
//! saves out (in Sept 2026, on real saves, 131 of 590 came out empty that way).
//!
//! So such a folder is in *learn mode*: what goes up is what the catalogue names,
//! plus what the game was seen to write while it ran. At the start of a session
//! the folder is noted (size and date of every file, and a hash of the small
//! ones); afterwards a file whose CONTENT changed is the game's. Reading a file
//! changes nothing, an identical rewrite leaves the hash alone, and an edit made
//! while the game is closed is outside every session. Only what the kernel calls
//! player data is learned: config and logs stay out unless the catalogue names
//! them. What is learned is never forgotten (forgetting can lose a save), and the
//! user can add or remove files by hand, which wins over both.
//!
//! A folder that already had backups when it entered learn mode is seeded with
//! what was being uploaded, minus the folders that are no save's (mods,
//! screenshots, Workshop): nothing that was safe in the cloud goes missing from
//! the next version. A new one starts with nothing learned, and until a session is
//! seen only the catalogue's files go up; with none, nothing does, and the user is
//! told to play once.
//!
//! And whatever a copy in the cloud holds is a save, whichever machine saw the
//! game write it: a version's files are learned before it is restored, and the
//! newest one's before the first upload from here ([`needs_copies`]). Without that,
//! a new machine left out of the folder every file it had just downloaded, and its
//! next version held only what the game had written there since.
//!
//! The record lives in `<state_dir>/learned.json`, keyed by folder. The service
//! learns and the app edits by hand, so every change re-reads the file first.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use hoard_core::kernel::fileclass::{self, FileClass};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::junkdirs::{self, FolderKind};

/// A file this size or smaller is hashed when a session starts, so an identical
/// rewrite can be told from a real change. Saves are small; the game's own
/// assets, which only change on an update, are not.
const HASH_MAX_FILE: u64 = 4 * 1024 * 1024;
/// What hashing at a session's start may read in all.
const HASH_BUDGET: u64 = 64 * 1024 * 1024;
/// Writes after the game closed still count this long: plenty of games save on
/// the way out, and a launcher can finish the job after the game's process.
pub const AFTER_SESSION: Duration = Duration::from_secs(120);
/// Files a folder is noted with at most. A bigger tree is noted up to here.
const MAX_FILES: usize = 100_000;

/// One folder in learn mode.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    /// Relative paths, `/`-separated, the game wrote in a session, plus the seed.
    #[serde(default)]
    pub files: BTreeSet<String>,
    /// Added by the user.
    #[serde(default)]
    pub added: BTreeSet<String>,
    /// Taken out by the user: never kept, never learned again.
    #[serde(default)]
    pub removed: BTreeSet<String>,
    /// Sessions seen.
    #[serde(default)]
    pub sessions: u32,
    /// It had backups when it entered learn mode and started from what they held.
    #[serde(default)]
    pub seeded: bool,
    /// When that happened, in Unix seconds: the panel says so for a week.
    #[serde(default)]
    pub seeded_at: Option<u64>,
    /// The newest copy in the cloud was read, and its files are in `files`.
    #[serde(default)]
    pub copies_read: bool,
}

/// How long the panel says a folder that was backed up whole now uploads only
/// its saves. A game nobody plays again would otherwise say it on every launch.
pub const SEEDED_NOTICE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

impl Folder {
    /// It came into learn mode already backed up, recently enough to say so.
    pub fn freshly_seeded(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.seeded
            && self
                .seeded_at
                .is_some_and(|t| now.saturating_sub(t) < SEEDED_NOTICE.as_secs())
    }
}

impl Folder {
    /// Whether `rel` stays in the backup by what was learned or chosen.
    pub fn keeps(&self, rel: &str) -> bool {
        !self.removed.contains(rel) && (self.files.contains(rel) || self.added.contains(rel))
    }

    pub fn kept(&self) -> impl Iterator<Item = &String> {
        self.files
            .union(&self.added)
            .filter(|f| !self.removed.contains(*f))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    folders: BTreeMap<String, Folder>,
}

/// Whether a tracked folder is one to learn rather than upload whole: a game's
/// installation, or a folder holding the game's own stuff beside the saves
/// (mods, Workshop, screenshots, a heavy cache). Installers and Wine prefixes
/// keep their own narrowing (`backup::Narrowing`).
pub fn learn_mode(root: &Path) -> bool {
    if !root.is_dir() {
        return false;
    }
    match junkdirs::folder_kind(root) {
        Some(FolderKind::Install) => true,
        Some(_) => false,
        None => junkdirs::holds_foreign_subdir(root),
    }
}

/// Whether `rel` lies in one of the folders that are no save's (`mods/`,
/// `screenshots/`, a cache), at any depth.
pub fn in_foreign_dir(rel: &str) -> bool {
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    parts
        .into_iter()
        .any(|d| junkdirs::is_foreign_dir_name(d) || junkdirs::is_cache_dir_name(d))
}

fn key(root: &Path) -> String {
    std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn record_path() -> Result<PathBuf> {
    Ok(crate::config::CliConfig::state_dir()?.join("learned.json"))
}

/// The record as last read, and the file's stamp then: walks ask on every pass,
/// and parsing it each time is not free once an install is seeded.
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

fn with_record<T>(path: &Path, f: impl FnOnce(&Record) -> T) -> T {
    let mut guard = cache().lock().unwrap_or_else(|p| p.into_inner());
    let stamp = stamp_of(path);
    let fresh = guard.as_ref().is_some_and(|c| c.stamp == stamp);
    if !fresh {
        let record = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        *guard = Some(Cache { stamp, record });
    }
    f(&guard.as_ref().expect("filled above").record)
}

/// Re-reads the record, changes it and writes it back, under the cache's lock so
/// two threads of one process do not lose each other's change.
fn update<T>(path: &Path, f: impl FnOnce(&mut Record) -> T) -> Result<T> {
    let mut guard = cache().lock().unwrap_or_else(|p| p.into_inner());
    let mut record: Record = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let out = f(&mut record);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic_write::write_atomic(path, &serde_json::to_vec_pretty(&record)?)?;
    *guard = Some(Cache {
        stamp: stamp_of(path),
        record,
    });
    Ok(out)
}

/// The folder's record, when it is in learn mode and has one. `None` leaves the
/// walk as it was before learn mode existed.
pub fn folder_for(root: &Path) -> Option<Folder> {
    if !learn_mode(root) {
        return None;
    }
    let path = record_path().ok()?;
    let k = key(root);
    with_record(&path, |r| r.folders.get(&k).cloned())
}

/// Puts a tracked folder in learn mode if it is one, once. `had_backups`: it
/// was uploaded before, so it starts from `seed` (what the walk without learn
/// mode keeps), less what lies in a folder that is no save's.
pub fn ensure(root: &Path, had_backups: bool, seed: impl FnOnce() -> Vec<String>) -> Result<()> {
    if !learn_mode(root) {
        return Ok(());
    }
    let path = record_path()?;
    let k = key(root);
    if with_record(&path, |r| r.folders.contains_key(&k)) {
        return Ok(());
    }
    let files: BTreeSet<String> = if had_backups {
        seed().into_iter().filter(|f| !in_foreign_dir(f)).collect()
    } else {
        BTreeSet::new()
    };
    tracing::info!(
        path = %root.display(),
        seeded = had_backups,
        files = files.len(),
        "learned: the folder holds the whole game; only its saves will be backed up"
    );
    update(&path, |r| {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .ok();
        r.folders.entry(k).or_insert(Folder {
            files,
            seeded: had_backups,
            seeded_at: if had_backups { now } else { None },
            ..Folder::default()
        });
    })
}

/// Whether nothing may go up from this folder until the newest copy is read: it
/// is in learn mode and what is in the cloud may be more than what it knows.
pub fn needs_copies(root: &Path) -> bool {
    folder_for(root).is_some_and(|f| !f.copies_read)
}

/// Learns the saves of a copy in the cloud. A folder without a record gets none
/// here: [`ensure`] starts it, and starts it better if it was backed up before.
pub fn from_copy(root: &Path, saves: Vec<String>) -> Result<()> {
    let Some(known) = folder_for(root) else {
        return Ok(());
    };
    let new: Vec<String> = saves
        .into_iter()
        .filter(|f| !known.files.contains(f) && !known.removed.contains(f))
        .collect();
    if known.copies_read && new.is_empty() {
        return Ok(());
    }
    tracing::info!(
        path = %root.display(),
        learned = new.len(),
        "learned: the copies in the cloud hold these files, they are its saves"
    );
    let k = key(root);
    update(&record_path()?, |r| {
        let f = r.folders.entry(k).or_default();
        f.files.extend(new);
        f.copies_read = true;
    })
}

/// The user keeps (`keep`) or takes out a file by hand. `file` is relative to
/// the folder, or an absolute path inside it, which is what a file picker gives.
pub fn choose(root: &Path, file: &str, keep: bool) -> Result<()> {
    let path = Path::new(file);
    let rel = if path.is_absolute() {
        let base = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        full.strip_prefix(&base)
            .map_err(|_| anyhow::anyhow!("That file is not inside this save's folder."))?
            .to_string_lossy()
            .into_owned()
    } else {
        file.to_string()
    };
    if rel.is_empty() {
        anyhow::bail!("Pick a file, not the folder itself.");
    }
    set_choice(root, &rel, keep)
}

/// The user keeps (`true`) or takes out (`false`) a file by hand.
pub fn set_choice(root: &Path, rel: &str, keep: bool) -> Result<()> {
    let path = record_path()?;
    let k = key(root);
    let rel = rel.replace('\\', "/");
    update(&path, |r| {
        let f = r.folders.entry(k).or_default();
        if keep {
            f.removed.remove(&rel);
            f.added.insert(rel);
        } else {
            f.added.remove(&rel);
            f.removed.insert(rel);
        }
    })
}

/// What the History page shows about a folder in learn mode.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// What the backup takes from the folder now, `/`-separated.
    pub uploaded: Vec<String>,
    /// Files in the folder the backup would consider at all (not OS litter).
    pub total: usize,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub sessions: u32,
    pub seeded: bool,
}

/// The folder's learn-mode state, `None` when it is not in learn mode. Walks the
/// folder twice (once as the backup does, once whole), so it is for a page the
/// user opened, not for a loop.
pub fn status(root: &Path, slug: &str) -> Option<Status> {
    let folder = folder_for(root)?;
    let uploaded = crate::backup::walk_source(root, &crate::backup::SourceFilter::for_slug(slug))
        .map(|v| {
            v.into_iter()
                .map(|f| f.relative_path)
                .filter(|rel| !fileclass::is_shared_mark(rel))
                .collect()
        })
        .unwrap_or_default();
    let total = crate::backup::walk_source(root, &crate::backup::SourceFilter::default())
        .map(|v| v.len())
        .unwrap_or(0);
    Some(Status {
        uploaded,
        total,
        added: folder.added.into_iter().collect(),
        removed: folder.removed.into_iter().collect(),
        sessions: folder.sessions,
        seeded: folder.seeded,
    })
}

// ---- sessions

#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    size: u64,
    modified: Option<SystemTime>,
    hash: Option<[u8; 32]>,
}

struct Session {
    before: Arc<HashMap<String, Seen>>,
    /// When the game closed; `None` while it runs.
    ended: Option<Instant>,
    /// When a walk last looked for what the game wrote. The engine samples the
    /// folder every few seconds while the game runs, and noting a whole install
    /// that often is disk work in the middle of someone's game.
    looked: Option<Instant>,
}

/// How often a walk during a session looks for what the game wrote.
const LOOK_EVERY: Duration = Duration::from_secs(30);

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static S: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn hash_file(path: &Path) -> Option<[u8; 32]> {
    let bytes = std::fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).into())
}

/// Every file in the folder, `/`-separated relative path to what it looks like.
/// Hashes the small ones when `hash` is set.
fn note(root: &Path, hash: bool) -> HashMap<String, Seen> {
    let mut out = HashMap::new();
    let mut budget = HASH_BUDGET;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            if out.len() >= MAX_FILES {
                return out;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let p = entry.path();
            if ft.is_dir() {
                stack.push(p);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(rel) = p.strip_prefix(root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let size = meta.len();
            let h = if hash && size <= HASH_MAX_FILE && size <= budget {
                budget -= size;
                hash_file(&p)
            } else {
                None
            };
            out.insert(
                rel,
                Seen {
                    size,
                    modified: meta.modified().ok(),
                    hash: h,
                },
            );
        }
    }
    out
}

/// The game started: note the folder as it is. Reads the small files, so it
/// belongs off the agent's loop.
pub fn session_started(root: &Path) {
    if !learn_mode(root) {
        return;
    }
    let before = Arc::new(note(root, true));
    let mut s = sessions().lock().unwrap_or_else(|p| p.into_inner());
    s.insert(
        key(root),
        Session {
            before,
            ended: None,
            looked: None,
        },
    );
}

/// The game closed. Learns what it wrote now, and keeps looking for
/// [`AFTER_SESSION`] more, on every walk of the folder ([`catch_up`]).
pub fn session_stopped(root: &Path, shields: &[String]) {
    let k = key(root);
    {
        let mut s = sessions().lock().unwrap_or_else(|p| p.into_inner());
        match s.get_mut(&k) {
            Some(session) => session.ended = Some(Instant::now()),
            None => return,
        }
    }
    learn_now(root, &k, shields, true);
}

/// A walk of the folder during a session or just after it: learn what the game
/// wrote since it started, so a backup taken mid-session already carries it.
/// Cheap when no session is open, a single lookup.
pub fn catch_up(root: &Path, shields: &[String]) {
    let k = key(root);
    let open = {
        let mut s = sessions().lock().unwrap_or_else(|p| p.into_inner());
        let expired = s
            .get(&k)
            .and_then(|x| x.ended)
            .is_some_and(|t| t.elapsed() > AFTER_SESSION);
        if expired {
            s.remove(&k);
        }
        match s.get_mut(&k) {
            Some(x) if x.looked.is_none_or(|t| t.elapsed() >= LOOK_EVERY) => {
                x.looked = Some(Instant::now());
                true
            }
            _ => false,
        }
    };
    if open {
        learn_now(root, &k, shields, false);
    }
}

fn learn_now(root: &Path, k: &str, shields: &[String], closing: bool) {
    // The walk runs outside the lock: other folders' sessions go on meanwhile.
    let before = {
        let s = sessions().lock().unwrap_or_else(|p| p.into_inner());
        let Some(session) = s.get(k) else { return };
        Arc::clone(&session.before)
    };
    let new = written_since(root, &before, shields);
    let Ok(path) = record_path() else { return };
    // Mid-session this runs every half minute: the record is only written when
    // there is something new in it, not on every look.
    let known = with_record(&path, |r| {
        r.folders.get(k).is_some_and(|f| {
            new.iter()
                .all(|rel| f.files.contains(rel) || f.removed.contains(rel))
        })
    });
    if known && !closing {
        return;
    }
    let result = update(&path, |r| {
        let f = r.folders.entry(k.to_string()).or_default();
        let before = f.files.len();
        for rel in new {
            if !f.removed.contains(&rel) {
                f.files.insert(rel);
            }
        }
        if closing {
            f.sessions += 1;
        }
        f.files.len() - before
    });
    match result {
        Ok(n) if n > 0 => tracing::info!(
            path = %root.display(),
            learned = n,
            "learned: the game wrote these files, they are its saves"
        ),
        Ok(_) => {}
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), "learned: couldn't save what was learned")
        }
    }
}

/// The files whose content the game changed since `before`: new ones, and old
/// ones whose size or date moved and whose hash, where there was one, too.
/// Player data only, outside the folders that are no save's.
fn written_since(root: &Path, before: &HashMap<String, Seen>, shields: &[String]) -> Vec<String> {
    let now = note(root, false);
    let mut out = Vec::new();
    for (rel, seen) in now {
        if in_foreign_dir(&rel) || fileclass::classify(&rel, shields) != FileClass::SaveData {
            continue;
        }
        let changed = match before.get(&rel) {
            None => true,
            Some(old) if old.size == seen.size && old.modified == seen.modified => false,
            Some(old) => match old.hash {
                Some(h) if seen.size <= HASH_MAX_FILE => hash_file(&root.join(&rel)) != Some(h),
                _ => true,
            },
        };
        if changed {
            out.push(rel);
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        // What `junkdirs::folder_kind` reads as a game's installation.
        std::fs::write(dir.join("UnityPlayer.dll"), b"engine").unwrap();
        std::fs::write(dir.join("Game.exe"), b"game").unwrap();
    }

    #[test]
    fn an_install_and_a_folder_with_mods_learn_a_save_folder_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Game");
        install(&game);
        assert!(learn_mode(&game));
        let ets = tmp.path().join("Euro Truck Simulator 2");
        std::fs::create_dir_all(ets.join("mod")).unwrap();
        std::fs::write(ets.join("mod").join("truck.scs"), b"mod").unwrap();
        assert!(learn_mode(&ets));
        let saves = tmp.path().join("Saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot1.sav"), b"save").unwrap();
        assert!(!learn_mode(&saves));
    }

    #[test]
    fn a_read_or_an_identical_rewrite_is_not_learned_a_change_is() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("slot1.sav"), b"one").unwrap();
        std::fs::write(root.join("slot2.sav"), b"two").unwrap();
        std::fs::write(root.join("read.sav"), b"read").unwrap();
        let before = note(root, true);
        // Read: nothing moves.
        let _ = std::fs::read(root.join("read.sav")).unwrap();
        // The same bytes written again: the date moves, the content does not.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(root.join("slot2.sav"), b"two").unwrap();
        // A real save.
        std::fs::write(root.join("slot1.sav"), b"ONE").unwrap();
        // A new one.
        std::fs::write(root.join("slot3.sav"), b"three").unwrap();
        assert_eq!(
            written_since(root, &before, &[]),
            vec!["slot1.sav".to_string(), "slot3.sav".to_string()]
        );
    }

    #[test]
    fn config_logs_and_mods_are_not_learned() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let before = note(root, true);
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods").join("new.pak"), b"mod").unwrap();
        std::fs::write(root.join("settings.ini"), b"[video]").unwrap();
        std::fs::write(root.join("game.log"), b"log").unwrap();
        std::fs::write(root.join("profile.sav"), b"save").unwrap();
        assert_eq!(
            written_since(root, &before, &[]),
            vec!["profile.sav".to_string()]
        );
    }

    #[test]
    fn the_users_choice_wins() {
        let mut f = Folder::default();
        f.files.insert("a.sav".into());
        assert!(f.keeps("a.sav"));
        f.removed.insert("a.sav".into());
        assert!(!f.keeps("a.sav"));
        f.added.insert("b.dat".into());
        assert!(f.keeps("b.dat"));
        assert_eq!(
            f.kept().cloned().collect::<Vec<_>>(),
            vec!["b.dat".to_string()]
        );
    }

    #[test]
    fn the_seeded_notice_lasts_a_week() {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut f = Folder {
            seeded: true,
            seeded_at: Some(now - 60),
            ..Folder::default()
        };
        assert!(f.freshly_seeded());
        f.seeded_at = Some(now - SEEDED_NOTICE.as_secs() - 1);
        assert!(!f.freshly_seeded());
        // A record written before the stamp existed says nothing.
        f.seeded_at = None;
        assert!(!f.freshly_seeded());
    }

    #[test]
    fn foreign_folders_at_any_depth() {
        assert!(in_foreign_dir("mods/x.pak"));
        assert!(in_foreign_dir("UserData/Screenshots/1.png"));
        assert!(in_foreign_dir("ShaderCache/1.bin"));
        assert!(!in_foreign_dir("profiles/abc/game.sii"));
        assert!(!in_foreign_dir("mods"));
    }
}
