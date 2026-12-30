//! What a history row says about a version when nobody knows the game.
//!
//! The timeline used to label every row `save_v47 · 2026-08-06 04:16`, which is
//! the one thing the user already knows: that it is a backup, and when. What it
//! never said is *what changed*: which of the 70 Factorio worlds in that folder
//! moved, and by how much. This module derives that from data the server already
//! stores (the per-version file manifests) with no per-game knowledge at all.
//!
//! ## The protagonist
//!
//! A version is a whole folder, but a row can only lead with one thing. The
//! protagonist is the file that best answers "what did you play": among the
//! files that actually changed in this version, the most recently written one
//! that is real player data ([`FileClass::SaveData`]).
//!
//! Its name is the title, because in practice the save's *name* almost never
//! lives inside the binary. It is the file or the folder: `adwdaw.zip`,
//! `SavedGame0/sav.dat`, `Farm_123456/SaveGameInfo`. That makes the generic
//! layer right far more often than it has any business being, and it is the
//! fallback a per-game probe falls back *to* when its parser gives up.
//!
//! Autosaves are pushed down but never excluded: `_autosave1.zip` is genuinely
//! the newest file most of the time, but it names a rotating slot, not a world.
//! When something with a real name changed in the same version, that wins.
//!
//! ## What this deliberately does not do
//!
//! No IO, no game catalogue, no heuristics that need to know which game this
//! is. Everything here is a pure function of the manifest, so it can be
//! computed server-side for versions uploaded years ago by a client that never
//! heard of any of this.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::fileclass::{classify, FileClass};

/// Current shape of the serialised insight. Bumped when a field changes
/// meaning; readers that see a higher number than they know render what they
/// recognise and ignore the rest.
///
/// A stored insight below this is served as-is but queued to be recomputed:
/// the rules that derive it get better, and a label computed by an older
/// version of them should not outlive the improvement.
///
/// * 2, display names drop the game's own bookkeeping (`murray
///   heath_31852938(m)` → `murray heath`).
/// * 3, a UUID, a log or a crash report is nobody's name, and the options come last.
pub const SCHEMA: u8 = 3;

/// How many distinct save entries a folder may hold before we stop counting.
/// The count only feeds a "and N more" suffix, so an exact answer past this is
/// worth nothing and a save with one file per map chunk would make it expensive.
const MAX_ENTRIES_COUNTED: usize = 4096;

/// One file of a version, as the manifest knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    /// Path relative to the save root, `/`-separated.
    pub relative_path: String,
    pub size_bytes: i64,
    /// Source mtime in unix seconds. `None` when the filesystem didn't report
    /// one. Those files can still be picked, they just lose every tie.
    pub modified_at: Option<i64>,
    /// Did this file appear or change content in this version? `false` for
    /// every file when there is no previous version to compare against, which
    /// is why an empty changed-set falls back to considering everything.
    pub changed: bool,
}

/// What kind of value a field holds, so one renderer can draw every game
/// without a component per game. The UI decides the formatting; the value
/// travels as a string so a probe can't be limited by our numeric types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Number,
    /// Seconds, rendered as a duration.
    Duration,
    /// Unix seconds, rendered as a date.
    Date,
    Money,
    Badge,
}

/// One labelled fact about the version, filled by a per-game probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightField {
    pub kind: FieldKind,
    /// i18n key when the probe uses a known one, else literal text.
    pub label: String,
    pub value: String,
}

/// Everything a history row can show beyond version number, date and size.
///
/// Serialised into one column, so the field names are short on purpose: this is
/// stored once per version and the biggest accounts hold hundreds of thousands
/// of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionInsight {
    #[serde(rename = "v")]
    pub schema: u8,
    /// The save's display name, from the protagonist.
    #[serde(rename = "t", default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Free line under the title. Never set by the generic layer.
    #[serde(rename = "s", default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// Manifest path of the protagonist, so a probe (or a lazy backfill) knows
    /// which blob to fetch without walking the manifest again.
    #[serde(rename = "p", default, skip_serializing_if = "Option::is_none")]
    pub primary_path: Option<String>,
    /// Distinct save entries in the folder: worlds, characters, slots. `1`
    /// means the version is about the one thing the title names.
    #[serde(rename = "n", default, skip_serializing_if = "is_zero_u32")]
    pub entries: u32,
    /// Files added or rewritten since the previous version.
    #[serde(rename = "c", default, skip_serializing_if = "is_zero_u32")]
    pub changed_files: u32,
    /// Files the previous version had and this one doesn't.
    #[serde(rename = "r", default, skip_serializing_if = "is_zero_u32")]
    pub removed_files: u32,
    /// Signed size delta against the previous version, in bytes.
    #[serde(rename = "d", default, skip_serializing_if = "is_zero_i64")]
    pub delta_bytes: i64,
    /// sha256 of the thumbnail blob, once there are thumbnails.
    #[serde(rename = "th", default, skip_serializing_if = "Option::is_none")]
    pub thumb_sha: Option<String>,
    #[serde(rename = "f", default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<InsightField>,
    /// `generic`, or the name of the probe that filled this in.
    #[serde(rename = "src")]
    pub source: String,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

impl VersionInsight {
    /// An insight that knows nothing. Used as the base a probe writes over.
    pub fn empty() -> Self {
        Self {
            schema: SCHEMA,
            title: None,
            subtitle: None,
            primary_path: None,
            entries: 0,
            changed_files: 0,
            removed_files: 0,
            delta_bytes: 0,
            thumb_sha: None,
            fields: Vec::new(),
            source: "generic".into(),
        }
    }

    /// Is there anything here worth storing? A version whose whole insight is
    /// "schema 1, source generic" is a row of JSON that says nothing.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.subtitle.is_none()
            && self.entries == 0
            && self.changed_files == 0
            && self.removed_files == 0
            && self.delta_bytes == 0
            && self.thumb_sha.is_none()
            && self.fields.is_empty()
    }
}

/// The file a row leads with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protagonist {
    pub relative_path: String,
    pub display_name: String,
}

/// Build the generic insight for a version.
///
/// `files` is the version's whole manifest with `changed` already resolved
/// against the previous version; `removed` and `delta_bytes` are the parts of
/// the diff that don't survive in the manifest and so have to be passed in.
/// `shields` are the manifest's save-file patterns, same as [`classify`] takes
/// Empty is fine and only makes the classifier slightly more suspicious.
pub fn generic_insight(
    files: &[FileFacts],
    shields: &[String],
    removed_files: u32,
    delta_bytes: i64,
) -> VersionInsight {
    let mut out = VersionInsight::empty();
    out.changed_files = files.iter().filter(|f| f.changed).count() as u32;
    out.removed_files = removed_files;
    out.delta_bytes = delta_bytes;
    out.entries = count_entries(files, shields);
    if let Some(p) = pick_protagonist(files, shields) {
        out.title = Some(p.display_name);
        out.primary_path = Some(p.relative_path);
    }
    out
}

/// One file as a stored manifest knows it: no `changed` flag, because that is
/// what comparing two of these is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub modified_at: Option<i64>,
}

/// Derive a version's insight from its manifest and the previous version's.
///
/// This is the whole generic layer in one call, and the reason it takes
/// manifests rather than a diff: the server holds both, `manifest_files` being
/// exactly this, so it can compute the insight for a version uploaded long
/// before any of this existed, without asking a client for anything.
///
/// `prev` empty means there is no previous version: nothing is "changed", the
/// diff counters stay at zero, and the protagonist is picked from the whole
/// folder.
pub fn insight_from_manifests(
    cur: &[ManifestFile],
    prev: &[ManifestFile],
    shields: &[String],
) -> VersionInsight {
    let mut before: Vec<(&str, &str, i64)> = prev
        .iter()
        .map(|f| {
            (
                f.relative_path.as_str(),
                f.sha256.as_str(),
                f.size_bytes.max(0),
            )
        })
        .collect();
    before.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let find = |path: &str| {
        before
            .binary_search_by(|probe| probe.0.cmp(path))
            .ok()
            .map(|i| before[i])
    };

    let has_prev = !prev.is_empty();
    let facts: Vec<FileFacts> = cur
        .iter()
        .map(|f| FileFacts {
            relative_path: f.relative_path.clone(),
            size_bytes: f.size_bytes,
            modified_at: f.modified_at,
            // A file with no digest on either side (legacy archive manifests)
            // counts as unchanged: "we don't know" must not read as "rewritten".
            changed: has_prev
                && match find(&f.relative_path) {
                    Some((_, sha, _)) => sha != f.sha256 && !sha.is_empty() && !f.sha256.is_empty(),
                    None => true,
                },
        })
        .collect();

    let removed = if has_prev {
        let mut now: Vec<&str> = cur.iter().map(|f| f.relative_path.as_str()).collect();
        now.sort_unstable();
        before
            .iter()
            .filter(|(path, _, _)| now.binary_search(path).is_err())
            .count() as u32
    } else {
        0
    };

    let delta = if has_prev {
        let after: i64 = cur.iter().map(|f| f.size_bytes.max(0)).sum();
        let before_bytes: i64 = before.iter().map(|(_, _, size)| *size).sum();
        after - before_bytes
    } else {
        0
    };

    generic_insight(&facts, shields, removed, delta)
}

/// Pick the file the row leads with. `None` when the version holds no player
/// data at all (an all-config, all-junk folder).
pub fn pick_protagonist(files: &[FileFacts], shields: &[String]) -> Option<Protagonist> {
    let saves = save_data(files, shields);

    // Only what moved, when anything did. A version where nothing changed
    // (the first one, or a re-upload) still deserves a title, so there the
    // whole folder is the pool.
    // With only a report changed there is nothing of the player's to name.
    let mut pool = saves;
    if pool.iter().any(|f| f.changed) {
        pool.retain(|f| f.changed);
    }
    pool.retain(|f| !is_report(&f.relative_path));

    let lead = |of: &mut dyn Iterator<Item = &'_ FileFacts>| {
        // Ties go to the path that sorts first, so the same manifest always
        // produces the same row no matter what order it arrived in.
        let best = of.max_by_key(|&f| (rank(f), Reverse(&f.relative_path)))?;
        Some(Protagonist {
            relative_path: best.relative_path.clone(),
            display_name: display_name(&best.relative_path)?,
        })
    };
    // Led by an id, it may still be the save that is called so: only another save's
    // name speaks for it, never whatever else changed (`LastModifiedTime`).
    lead(&mut pool.iter().copied()).or_else(|| {
        let mut others = pool.iter().copied().filter(|f| is_named_save(f));
        lead(&mut others)
    })
}

/// The files of a version a player would call theirs, by what they are.
fn save_data<'a>(files: &'a [FileFacts], shields: &[String]) -> Vec<&'a FileFacts> {
    let theirs = |f: &&FileFacts| classify(&f.relative_path, shields) == FileClass::SaveData;
    files.iter().filter(theirs).collect()
}

/// A log under a `.txt`, or what a crash reporter keeps. They are uploaded with the rest,
/// and change in every version and last, but none is ever the save.
fn is_report(rel_path: &str) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    let reporter = |part: &str| {
        let part = part.trim_start_matches(['_', '.']);
        part.starts_with("sentry")
            || part.starts_with("crash-report")
            || part == "crs"
            || part.ends_with("analytics")
            || part.contains("telemetry")
    };
    let log = |stem: &str| {
        let word = stem.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
        let other = ["catalog", "dialog", "prolog", "epilog"];
        word.ends_with("log") && !other.iter().any(|w| word.ends_with(w))
    };
    lower.split('/').any(reporter) || file_name(&lower).strip_suffix(".txt").is_some_and(log)
}

/// Whether a file's name, in lower case, says it is a save.
fn says_save(name: &str) -> bool {
    let known = [".sav", ".sl2", ".ess"].iter().any(|e| name.ends_with(e));
    known || name.contains("save") || name.contains("slot")
}

/// A file that says it is a save, and which: `Save0003`, not the index of them all. Nor
/// the game's own copy of one, nor its picture.
fn is_named_save(f: &FileFacts) -> bool {
    let path = f.relative_path.to_ascii_lowercase();
    let name = file_name(&path);
    let which = without_id(stem_of(name)).is_some_and(|n| n.contains(|c: char| c.is_ascii_digit()));
    let folders = &path[..path.len() - name.len()];
    let copy = path.contains("backup") || folders.contains("temp");
    let picture = [".png", ".jpg", ".bmp"].iter().any(|e| name.ends_with(e));
    says_save(name) && which && !copy && !picture && display_name(&f.relative_path).is_some()
}

/// Where the first id in `name` is: a UUID, or as many digits or more with no dashes.
/// Not in a name longer than a disk allows: the client writes it, and each id costs a pass.
fn id_in(name: &str) -> Option<Range<usize>> {
    if name.len() > 1024 {
        return None;
    }
    let hex = |c: &u8| c.is_ascii_hexdigit();
    let uuid = |w: &[u8]| {
        let mut at = w.iter().enumerate();
        at.all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => hex(c),
        })
    };
    let bytes = name.as_bytes();
    (0..bytes.len()).find_map(|at| {
        let rest = &bytes[at..];
        let run = rest.iter().take_while(|c| hex(c)).count();
        match run {
            32.. => Some(at..at + run),
            _ => rest.get(..36).filter(|w| uuid(w)).map(|_| at..at + 36),
        }
    })
}

/// `name` without the id a game stapled onto it: `My World~5891f89b-...` is `My World`.
/// `None` when nothing a player would know is left, as in `cmcc25891f89b-...`.
fn without_id(name: &str) -> Option<Cow<'_, str>> {
    const JOINTS: &[char] = &[' ', '_', '-', '~', '.', '(', ')', '[', ']', '{', '}'];
    let Some(id) = id_in(name) else {
        return Some(name.into());
    };
    let (before, after) = (&name[..id.start], &name[id.end..]);
    let head = before.trim_matches(JOINTS);
    let word = head.to_ascii_lowercase();
    let known = ["character", "player", "profile", "save", "slot", "world"];
    let apart = before.ends_with(JOINTS) || known.iter().any(|w| word.ends_with(w));
    let label = ["", "id", "uid", "user", "usr"].contains(&word.as_str());
    let left = format!("{head}{}", after.trim_end_matches(JOINTS));
    // A name can carry more than one.
    without_id(&left)
        .filter(|_| apart && !label)
        .map(|name| name.into_owned().into())
}

/// The name of what a game keeps beside the save: its options, its numbers, its caches.
/// It is the name that is judged: `My World/cache.dat` is called `My World`.
fn is_bookkeeping(name: &str) -> bool {
    const KEPT: &[&str] = &[
        "option",
        "setting",
        "preference",
        "config",
        "achievement",
        "stats",
        "metric",
        "manifest",
        "cache",
        "analytic",
        "history",
        "report",
        "crashinfo",
        "crashlog",
        "crashdump",
    ];
    let name = name.to_ascii_lowercase();
    KEPT.iter().any(|word| name.contains(word))
}

/// Sort key, highest wins: a save beats the game's bookkeeping, a real name beats a
/// rotating slot, then recency, then size.
fn rank(f: &FileFacts) -> (bool, bool, i64, i64) {
    (
        !display_name(&f.relative_path).is_some_and(|name| is_bookkeeping(&name)),
        !is_rotating_slot(file_name(&f.relative_path)),
        f.modified_at.unwrap_or(i64::MIN),
        f.size_bytes,
    )
}

/// How many distinct saves live in this folder.
///
/// The grouping is the first path segment: a folder per world (Cyberpunk,
/// Minecraft) groups by that folder, and loose files (Factorio's `.zip`s,
/// Skyrim's `.ess`) each count as their own. Both are what a player would
/// count.
fn count_entries(files: &[FileFacts], shields: &[String]) -> u32 {
    let mut saves = save_data(files, shields);
    saves.retain(|f| !is_report(&f.relative_path));
    // A loose file that is only an id may be a save too, unless one beside it says it is.
    let only_id = |f: &FileFacts| {
        let path = f.relative_path.to_ascii_lowercase();
        !path.contains('/') && !says_save(&path) && display_name(&path).is_none()
    };
    if saves.iter().any(|f| is_named_save(f)) {
        saves.retain(|f| !only_id(f));
    }
    let mut seen: Vec<&str> = Vec::new();
    for f in saves {
        let head = f.relative_path.split('/').next().unwrap_or("");
        if head.is_empty() {
            continue;
        }
        if !seen.contains(&head) {
            seen.push(head);
            if seen.len() >= MAX_ENTRIES_COUNTED {
                break;
            }
        }
    }
    seen.len() as u32
}

fn file_name(rel_path: &str) -> &str {
    rel_path.rsplit('/').next().unwrap_or(rel_path)
}

fn stem_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// The name to show for a save file.
///
/// The last path component without its extension, unless that name says nothing
/// about which save this is (`sav.dat`, `level.dat`, `save1`), in which case the
/// folder holding it is the name, which is where Cyberpunk, Stardew and
/// Minecraft keep it.
///
/// `None` when all it has is an id. Under a folder that is one, a file is only named when
/// it says which save it is (`AutoSave_8`): `accountdata` is the same for every version.
fn display_name(rel_path: &str) -> Option<String> {
    let name = file_name(rel_path);
    let stem = Some(stem_of(name)).filter(|s| id_in(name).is_none() || id_in(s).is_some());
    let stem = without_id(stem.unwrap_or(name));
    let folder = rel_path
        .rsplit_once('/')
        .map(|(parent, _)| file_name(parent))
        .filter(|f| !f.is_empty());
    let picked = match (folder.map(without_id), stem) {
        (None, stem) => stem?,
        (Some(None), stem) => stem.filter(|s| {
            let one_of_many = id_in(name).is_some() || s.contains(|c: char| c.is_ascii_digit());
            s.to_ascii_lowercase().contains("save") && one_of_many
        })?,
        (Some(Some(folder)), None) => Some(folder).filter(|f| name_quality(f) > 0)?,
        // The folder wins ties because it is what groups the save: with
        // `SavedGame0/sav.dat` the player's answer to "which one" is the
        // folder, and `sav.dat` is the same in all of them.
        (Some(Some(folder)), Some(stem)) if name_quality(&folder) >= name_quality(&stem) => folder,
        (Some(Some(_)), Some(stem)) => stem,
    };
    Some(tidy_name(&picked))
}

/// Strip the bookkeeping a game staples onto the name the player chose.
///
/// The Universim writes `murray heath_31852938(m)`, Stardew writes
/// `<farm name>_150130751`: an id and a marker that mean something to the game
/// and nothing to the person reading a row. What is left, `murray heath`,
/// is what they actually named it.
///
/// Two saves can tidy down to the same name. That is fine for a label: the row
/// carries the full path in its tooltip, and a name that repeats is still more
/// use than a number that never meant anything.
fn tidy_name(name: &str) -> String {
    let trimmed = name.trim();
    // A short parenthesised suffix: `(m)`/`(a)` for manual and auto, `(1)` for
    // a copy. Long ones are left alone, since they may be the name.
    let without_marker = match trimmed.strip_suffix(')').and_then(|s| s.rsplit_once('(')) {
        Some((head, marker)) if marker.len() <= 3 && !head.trim().is_empty() => head.trim(),
        _ => trimmed,
    };
    // A trailing run of digits behind a separator, six or more of them: an id
    // or a timestamp. Below six it is a number the player can read and may have
    // chosen (`mipartida-12379`, `world2`, `save01`) and it stays.
    let cleaned = match without_marker.rsplit_once(['_', '-', ' ']) {
        Some((head, tail))
            if tail.len() >= 6 && tail.chars().all(|c| c.is_ascii_digit()) && !head.is_empty() =>
        {
            head
        }
        _ => without_marker,
    };
    let cleaned = cleaned.trim_end_matches([' ', '_', '-']).trim();
    if cleaned.is_empty() {
        trimmed.to_string()
    } else {
        cleaned.to_string()
    }
}

/// How much a name tells you about *which* save this is.
///
/// `2` a name someone chose, `1` a numbered slot (`SavedGame0`, `world2`:
/// generic, but it still picks one out of the folder), `0` a name that only
/// says what kind of file it is and would read the same for every save.
fn name_quality(name: &str) -> u8 {
    if !is_generic_stem(name) {
        return 2;
    }
    if name.chars().any(|c| c.is_ascii_digit()) {
        return 1;
    }
    0
}

/// Names that describe the *kind* of file rather than the save it belongs to.
/// Trailing digits are dropped first, so `save1`, `slot03` and `SaveGame2` all
/// land here.
fn is_generic_stem(stem: &str) -> bool {
    const GENERIC: &[&str] = &[
        "sav",
        "save",
        "saves",
        "savegame",
        "savedgame",
        "savefile",
        "savedata",
        "savegameinfo",
        "data",
        "game",
        "gamedata",
        "gamestate",
        "level",
        "world",
        "player",
        "playerdata",
        "profile",
        "slot",
        "continue",
        "checkpoint",
        "progress",
        "state",
        "main",
        "current",
        "latest",
        "backup",
        "autosave",
        "auto",
        "quicksave",
        "quick",
        "manualsave",
        "manual",
        "exitsave",
        "index",
        "metadata",
        "meta",
        "header",
        "info",
    ];
    let lower = stem.to_ascii_lowercase();
    let trimmed = lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-');
    let trimmed = if trimmed.is_empty() { &lower } else { trimmed };
    GENERIC.contains(&trimmed)
}

/// Does this name describe a slot the game overwrites on a timer rather than a
/// save the player named?
fn is_rotating_slot(name: &str) -> bool {
    let stem = stem_of(name).to_ascii_lowercase();
    let squashed: String = stem
        .chars()
        .filter(|c| !c.is_ascii_digit() && *c != '_' && *c != '-' && *c != ' ')
        .collect();
    matches!(
        squashed.as_str(),
        "autosave"
            | "autosav"
            | "auto"
            | "quicksave"
            | "quicksav"
            | "quick"
            | "backup"
            | "bak"
            | "temp"
            | "tmp"
            | "exitsave"
            | "crashsave"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, size: i64, mtime: i64, changed: bool) -> FileFacts {
        FileFacts {
            relative_path: path.into(),
            size_bytes: size,
            modified_at: Some(mtime),
            changed,
        }
    }

    #[test]
    fn the_newest_changed_save_leads_the_row() {
        let files = vec![
            f("adwdaw.zip", 8_199_644, 1_000, false),
            f("s21.zip", 8_844_199, 3_000, true),
            f("d2.zip", 8_257_317, 2_000, false),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.relative_path, "s21.zip");
        assert_eq!(p.display_name, "s21");
    }

    #[test]
    fn a_named_save_beats_a_newer_autosave() {
        // Factorio rewrites `_autosave1.zip` every minute; it is nearly always
        // the newest file in the folder and it names a slot, not a world.
        let files = vec![
            f("_autosave1.zip", 8_740_833, 9_000, true),
            f("adwdaw.zip", 8_199_644, 8_000, true),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "adwdaw");
    }

    #[test]
    fn a_phone_games_trackers_name_nothing() {
        let id = "5891f89b-00df-4627-8d80-c1db568d8f67";
        let folder = |saved: bool| {
            vec![
                f("Vault4.sav", 100_332, 1_000, saved),
                f("Swrve_JoinedDate", 13, 500, false),
                f("DebugLog 2026-12-30 16-09-20.txt", 6_709, 3_000, true),
                f(&format!("cmcc2{id}"), 5_776, 2_000, true),
                f(&format!("swrve.q2{id}_SGT"), 24, 2_000, true),
                f(&format!("swrve.q2{id}"), 44, 2_000, true),
            ]
        };
        let named = pick_protagonist(&folder(true), &[]).expect("the vault moved");
        assert_eq!(named.display_name, "Vault4");
        assert_eq!(pick_protagonist(&folder(false), &[]), None);
        assert_eq!(count_entries(&folder(true), &[]), 2);
    }

    #[test]
    fn an_id_goes_and_the_rest_of_the_name_stays() {
        let id = "5891f89b-00df-4627-8d80-c1db568d8f67";
        let title = |paths: &[&str]| {
            let files: Vec<_> = (0i64..)
                .zip(paths)
                .map(|(at, p)| f(&p.replace("ID", id), 10, -at, true))
                .collect();
            pick_protagonist(&files, &[]).map(|p| p.display_name)
        };
        let named = |paths: &[&str], name: &str| assert_eq!(title(paths).as_deref(), Some(name));
        named(&["Worlds/My World~ID/WorldSetting.json"], "My World");
        named(&["Worlds/Bob~ID/WorldSetting.json"], "Bob");
        named(&["Character ID/LastModifiedTime"], "Character");
        named(&["SaveGames/CharacterID/LastModifiedTime"], "Character");
        named(&["autosave_ID.eu5"], "autosave");
        named(&["SP_HOL_1346_08_01_ID.eu5"], "SP_HOL_1346_08_01");
        named(&["Career/ID/manualsave_ID.save"], "manualsave");
        named(
            &["UECC-Windows-279556244DA5C2AE2C8EF69387CA0DE1_0000/x.dat"],
            "UECC-Windows_0000",
        );
        named(
            &["campaign_necron_ID_autosave_3.sav"],
            "campaign_necron_autosave_3",
        );
        named(&["LoggedInfo_live_ID_ID.sav"], "LoggedInfo_live");
        named(&["My Farm/ID.dat"], "My Farm");
        named(&["v4/ID/AutoSave_8.save"], "AutoSave_8");
        named(
            &[
                "accounts/ID/accountdata.a8s",
                "accounts/ID/Marcus/Autosave 71.a8s",
            ],
            "Marcus",
        );
        assert_eq!(title(&["ID.chr", "Options.opt"]), None);
        assert_eq!(title(&["ID/history.json", "ID/screenshot.jpg"]), None);
        assert_eq!(
            title(&["ID/Level.sav", "ID/backup/2026.11.02/Level.sav"]),
            None
        );
        assert_eq!(title(&["Data/ID.sav", "SaveGameScreenshot.png"]), None);
        assert_eq!(title(&["Data/ID.sav", "CampaignsSave.sav"]), None);
        assert_eq!(title(&["usr_ID"]), None);
        assert_eq!(title(&["279556244DA5C2AE2C8EF69387CA0DE1/registry"]), None);
    }

    #[test]
    fn a_crash_report_names_nothing() {
        let run = "sentry/5891f89b-00df-4627-8d80-c1db568d8f67.run";
        let files = vec![
            f("profile1/saves/Ironclad.save", 100, 1_000, true),
            f(&format!("{run}/__sentry-event"), 10, 2_000, true),
            f("crs/temp/crash-report.jpg", 10, 3_000, true),
            f("GameLog.txt", 10, 4_000, true),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save moved");
        assert_eq!(p.relative_path, "profile1/saves/Ironclad.save");
        assert_eq!(pick_protagonist(&files[1..], &[]), None);
        // Nor does it lend the version the name of a save that did not move.
        let mut still = files.clone();
        still[0].changed = false;
        assert_eq!(pick_protagonist(&still, &[]), None);
        assert!(!is_report("catalog.txt"));
    }

    #[test]
    fn bookkeeping_names_a_version_only_when_nothing_else_moved() {
        let mut files = vec![
            f("Game[Options].save", 10, 9_000, true),
            f("Game[AutoSave0].save", 100, 1_000, true),
        ];
        let title = |files: &[FileFacts]| pick_protagonist(files, &[]).map(|p| p.display_name);
        assert_eq!(title(&files).as_deref(), Some("Game[AutoSave0]"));
        files[1].changed = false;
        assert_eq!(title(&files).as_deref(), Some("Game[Options]"));
        // A cache inside the player's world is still that world.
        let world = [
            f("worlds/Midgard/cacheMap", 10, 9_000, true),
            f("bannedlist.txt", 10, 1_000, true),
        ];
        assert_eq!(title(&world).as_deref(), Some("Midgard"));
    }

    #[test]
    fn a_name_no_disk_would_take_is_left_alone() {
        let long = "save_5891f89b-00df-4627-8d80-c1db568d8f67_".repeat(50_000);
        let p = pick_protagonist(&[f(&long, 10, 1, true)], &[]).expect("a save");
        assert_eq!(p.relative_path, long);
    }

    #[test]
    fn saves_that_are_all_ids_are_still_counted() {
        let id = "5891f89b-00df-4627-8d80-c1db568d8f67";
        let slots = [f(id, 10, 1, true), f(&id.replace('5', "6"), 10, 1, true)];
        assert_eq!(pick_protagonist(&slots, &[]), None);
        assert_eq!(count_entries(&slots, &[]), 2);
        // Nor are they lost beside one with a name, as long as they say they are saves.
        let beside = [
            f(&format!("{id}.sav"), 10, 1, true),
            f(&format!("{id}/world.dat"), 10, 1, true),
            f("quicksave-2.sav", 10, 1, true),
            f(&format!("cmcc2{id}"), 10, 1, true),
        ];
        assert_eq!(count_entries(&beside, &[]), 3);
    }

    #[test]
    fn an_autosave_still_leads_when_it_is_all_that_moved() {
        let files = vec![
            f("_autosave1.zip", 8_740_833, 9_000, true),
            f("adwdaw.zip", 8_199_644, 8_000, false),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "_autosave1");
    }

    #[test]
    fn with_nothing_changed_the_whole_folder_is_the_pool() {
        let files = vec![
            f("old.zip", 10, 1_000, false),
            f("newer.zip", 10, 2_000, false),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "newer");
    }

    #[test]
    fn a_generic_file_name_takes_the_folders_name() {
        let files = vec![f("SavedGame0/sav.dat", 4_000, 5_000, true)];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "SavedGame0");

        // And the id Stardew hangs off the end is not part of the name.
        let files = vec![f("Farm_123456/SaveGameInfo", 4_000, 5_000, true)];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "Farm");
    }

    /// A file-type mark is new in the version that ticks it, and has no
    /// extension: both would make it lead.
    #[test]
    fn a_shared_mark_never_names_the_version() {
        let files = vec![
            f("slot1.sav", 100, 10, false),
            f(".hoard-shared/ini", 0, 20, true),
        ];
        let p = pick_protagonist(&files, &[]).expect("slot1 leads");
        assert_eq!(p.relative_path, "slot1.sav");
        assert_eq!(count_entries(&files, &[]), 1);
    }

    #[test]
    fn config_and_junk_never_lead() {
        // The .ini is newer than the save, and it is exactly the file we must
        // not name the row after: it is this machine's, not the player's.
        let files = vec![
            f("graphics.ini", 400, 9_999, true),
            f("Thumbs.db", 4_000, 9_998, true),
            f("mygame.sav", 1_000, 1, true),
        ];
        let p = pick_protagonist(&files, &[]).expect("a save is present");
        assert_eq!(p.display_name, "mygame");
    }

    #[test]
    fn the_games_own_bookkeeping_is_not_part_of_the_name() {
        // The Universim: id + a marker for manual vs auto.
        assert_eq!(tidy_name("murray heath_31852938(m)"), "murray heath");
        // Stardew: the farm's name is what the player typed; the id is not.
        assert_eq!(tidy_name("Roble_150130751"), "Roble");
        // Short numbers are readable and may well be the name.
        assert_eq!(tidy_name("mipartida-12379"), "mipartida-12379");
        assert_eq!(tidy_name("world2"), "world2");
        assert_eq!(tidy_name("_autosave1"), "_autosave1");
        // Nothing to strip.
        assert_eq!(tidy_name("adwdaw"), "adwdaw");
        // Stripping everything would leave the row nameless, so it doesn't.
        assert_eq!(tidy_name("31852938"), "31852938");
        assert_eq!(tidy_name("(m)"), "(m)");
    }

    #[test]
    fn a_folder_with_no_player_data_has_no_protagonist() {
        let files = vec![
            f("settings.ini", 400, 1, true),
            f("Player.log", 40, 2, true),
        ];
        assert!(pick_protagonist(&files, &[]).is_none());
    }

    #[test]
    fn a_shielded_pattern_rescues_a_config_looking_save() {
        // 582 catalogue templates say `.ini` IS the save data.
        let files = vec![f("profile.ini", 400, 1, true)];
        assert!(pick_protagonist(&files, &[]).is_none());
        let shields = vec!["*.ini".to_string()];
        let p = pick_protagonist(&files, &shields).expect("the shield makes it save data");
        assert_eq!(p.display_name, "profile");
    }

    #[test]
    fn entries_count_worlds_not_files() {
        let files = vec![
            f("world1/level.dat", 10, 1, true),
            f("world1/region/r.0.0.mca", 10, 1, true),
            f("world2/level.dat", 10, 1, true),
            f("loose.sav", 10, 1, true),
        ];
        assert_eq!(count_entries(&files, &[]), 3);
    }

    #[test]
    fn the_same_manifest_always_picks_the_same_row() {
        let mut files = vec![
            f("a.sav", 10, 1_000, true),
            f("b.sav", 10, 1_000, true),
            f("c.sav", 10, 1_000, true),
        ];
        let first = pick_protagonist(&files, &[]).unwrap();
        files.reverse();
        let second = pick_protagonist(&files, &[]).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn an_insight_that_says_nothing_knows_it() {
        assert!(VersionInsight::empty().is_empty());
        let out = generic_insight(&[f("a.sav", 10, 1, true)], &[], 0, 0);
        assert!(!out.is_empty());
        assert_eq!(out.title.as_deref(), Some("a"));
        assert_eq!(out.changed_files, 1);
        assert_eq!(out.entries, 1);
    }

    fn m(path: &str, sha: &str, size: i64, mtime: i64) -> ManifestFile {
        ManifestFile {
            relative_path: path.into(),
            sha256: sha.into(),
            size_bytes: size,
            modified_at: Some(mtime),
        }
    }

    #[test]
    fn two_manifests_make_the_whole_row() {
        let prev = vec![
            m("adwdaw.zip", "aaa", 8_000_000, 1_000),
            m("gone.zip", "ccc", 1_000_000, 500),
        ];
        let cur = vec![
            m("adwdaw.zip", "bbb", 8_200_000, 2_000),
            m("_autosave1.zip", "ddd", 500_000, 3_000),
        ];
        let out = insight_from_manifests(&cur, &prev, &[]);
        assert_eq!(out.title.as_deref(), Some("adwdaw"));
        assert_eq!(out.changed_files, 2);
        assert_eq!(out.removed_files, 1);
        assert_eq!(out.delta_bytes, 8_700_000 - 9_000_000);
        assert_eq!(out.entries, 2);
    }

    #[test]
    fn the_first_version_has_no_diff_to_show() {
        let cur = vec![m("adwdaw.zip", "aaa", 8_000_000, 1_000)];
        let out = insight_from_manifests(&cur, &[], &[]);
        assert_eq!(out.title.as_deref(), Some("adwdaw"));
        assert_eq!(out.changed_files, 0);
        assert_eq!(out.removed_files, 0);
        assert_eq!(out.delta_bytes, 0);
    }

    #[test]
    fn a_missing_digest_is_not_a_rewrite() {
        // Legacy whole-archive manifests carry no per-file sha; an empty one on
        // either side must not read as "this file changed".
        let prev = vec![m("a.sav", "", 10, 1)];
        let cur = vec![m("a.sav", "", 10, 2)];
        assert_eq!(insight_from_manifests(&cur, &prev, &[]).changed_files, 0);
    }

    #[test]
    fn the_json_keeps_only_what_it_knows() {
        let mut i = VersionInsight::empty();
        i.title = Some("adwdaw".into());
        i.changed_files = 3;
        let json = serde_json::to_string(&i).unwrap();
        assert_eq!(json, r#"{"v":3,"t":"adwdaw","c":3,"src":"generic"}"#);
        let back: VersionInsight = serde_json::from_str(&json).unwrap();
        assert_eq!(back, i);
    }
}
