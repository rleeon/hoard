//! What each file inside a save folder actually is.
//!
//! A save folder almost never holds only saves. `walk_source` used to take every
//! regular file it found, and that drags into the snapshot things that are not
//! the player's data but *this machine's*: a Unity `Player.log`, the analytics
//! queue carrying the install GUID, this GPU's shader info,
//! `steam_autocloud.vdf`, a `graphics.ini` with this monitor's resolution.
//!
//! Two separate kinds of damage:
//!
//! * Noise. The log is rewritten on every launch, so the cheap signature moves,
//!   the content signature confirms the bytes really did change (they did, it is
//!   a log), and a new cloud version gets cut every single time the game opens
//!   without the save being touched.
//! * Crashes. Restoring PC A's `graphics.ini` onto PC B hands the game a
//!   resolution, a GPU or a path that does not exist on that machine.
//!
//! ## The ladder, least to most destructive
//!
//! [`FileClass::Junk`] is the only thing that stops being uploaded, which is why
//! the list is short and matches exact names wherever it can: a file that is not
//! uploaded cannot be recovered, so doubt never lands here.
//!
//! [`FileClass::DeviceLocal`] is where doubt lands. It does get uploaded (if the
//! disk burns, it is there), but a restore will not write it unless the user
//! asks by hand (`--allow-ini` on the CLI, a switch that is off by default in
//! the desktop dialog). That way the most expensive misclassification possible,
//! calling config something that was the save, costs a click rather than the
//! save.
//!
//! ## Shields from the manifest
//!
//! The catalogue carries a file pattern in 20,499 of its 47,404 templates
//! (`<base>/Saves/*.sav`), and there the community does know what save data is.
//! That pattern arrives here as `shields`: whatever matches one is save data and
//! no rule below touches it. It is genuinely needed, because `.ini` is the save
//! pattern of 582 templates, `.cfg` of 98 and `.log` of 64, so without shields
//! the extension rules would mow down real saves.
//!
//! The reverse is not used: a file the manifest does not list is not thereby
//! condemned. The catalogue has enormous holes (one game is a bare directory
//! with not a single pattern), and trusting it to exclude would mean trusting a
//! hole to delete.
//!
//! ## The user's word per type
//!
//! [`FileRules`] lets the user tick or untick a file type for one folder on one
//! machine, over everything above. Ticked, a type that the rules leave out is
//! uploaded, and a restore writes it where both machines ticked it. That is how
//! the version says so: the uploader puts a [`shared_mark`] for the type in it.
//! Config the user never ticked still goes up as before and nobody writes it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// What a file inside the save folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClass {
    /// The player's data. Uploaded and restored, as always.
    SaveData,
    /// This machine's data rather than the player's: config and settings.
    /// Uploaded so it is never lost, but a restore will not write it without an
    /// explicit request.
    DeviceLocal,
    /// Neither the player's data nor config anyone wants back: OS litter,
    /// temporaries, crash dumps, logs, engine telemetry. Never uploaded, never
    /// restored.
    Junk,
}

impl FileClass {
    /// Does it go into a new snapshot?
    pub fn is_backed_up(self) -> bool {
        !matches!(self, FileClass::Junk)
    }

    /// Does a restore write it to disk? `allow_device_local` is the switch the
    /// user turns on by hand.
    pub fn is_restored(self, allow_device_local: bool) -> bool {
        match self {
            FileClass::SaveData => true,
            FileClass::DeviceLocal => allow_device_local,
            FileClass::Junk => false,
        }
    }
}

/// OS and file-manager litter, by exact name.
const JUNK_NAMES: &[&str] = &[
    ".ds_store",
    "thumbs.db",
    "ehthumbs.db",
    "desktop.ini",
    ".directory",
    // Steam's own bookkeeping, not the game's: which files it had to sync and
    // when. Restoring it on another machine lies to the Steam client.
    "steam_autocloud.vdf",
    "remotecache.vdf",
    // Unity's log under a `.txt` name. Anything ending in `.log` is handled by
    // `classify` itself.
    "output_log.txt",
    "output_log_prev.txt",
    // A lock the game holds open exclusively while it runs. It carries no data,
    // and on Windows it cannot even be opened for reading with the game alive
    // (sharing violation, os error 32), which used to abort the whole backup
    // halfway through the walk.
    "session.lock",
    // Chromium's housekeeping in an Electron or NW.js profile: network state
    // the running game rewrites, nothing it stores. `Cookies`, `History` and
    // `Preferences` stay, since a game could name a save that.
    "local state",
    "network persistent state",
    "transportsecurity",
    "trust tokens",
    "visited links",
    "reporting and nel",
    "network action predictor",
    "sharedstorage",
    "sharedstorage-wal",
];

/// Extensions that are never save data.
const JUNK_EXTS: &[&str] = &[
    // Crash dumps.
    "dmp",
    "mdmp",
    "stackdump", // Escrituras a medias y temporales de editores/descargas.
    "tmp",
    "temp",
    "part",
    "crdownload",
    "swp",
];

/// A path segment with this name hangs off engine telemetry, not off the save.
const JUNK_SEGMENTS: &[&str] = &[
    // Unity: shader and GPU info for *this* machine.
    "shadervariantanalytics",
    // Unreal.
    "crashreportclient",
    // Chromium's own caches, in every Electron or NW.js game that keeps its
    // profile next to the saves. The running game rewrites them constantly: in
    // oct-2026 a Deck tracking `~/.config/Alabaster Dawn` whole failed 63
    // backups in two hours on `GPUCache/index` changing mid-upload. Exact names
    // only, and never `Local Storage` or `IndexedDB`, where those engines keep
    // the save itself.
    "gpucache",
    "grshadercache",
    "graphitedawncache",
    "dawncache",
    "dawngraphitecache",
    "dawnwebgpucache",
    "code cache",
    "cache_data",
    "crashpad",
    "shared dictionary",
    // What only lives as long as the game is open.
    "session storage",
    "blob_storage",
];

/// Config extensions. Unshielded, a file with one of these uploads but never
/// gets restored over a live machine.
const CONFIG_EXTS: &[&str] = &[
    "ini",
    "cfg",
    "conf",
    "config",
    "toml",
    "yaml",
    "yml",
    "vdf",
    "properties",
];

/// A folder of these names holds what the game writes about itself while it
/// runs. Compared lowercased, against folders only, never the file's own name.
const LOG_DIR_NAMES: &[&str] = &["logs", "log"];

/// A stem ending in one of these is config whatever its extension. Catches
/// `GraphicsSettings.json`, `Fallout4Prefs.ini`, `UserOptions.dat`.
const CONFIG_STEM_SUFFIXES: &[&str] = &[
    "settings",
    "config",
    "configuration",
    "prefs",
    "preferences",
    "options",
];

/// A stem that is exactly one of these is config. Exact rather than
/// "contains", deliberately: `input` is config, `input_puzzle_solved` would be
/// the save.
const CONFIG_STEMS: &[&str] = &[
    "graphics",
    "graphic",
    "video",
    "audio",
    "sound",
    "display",
    "resolution",
    "input",
    "controls",
    "keybinds",
    "keybindings",
    "keyboard",
    "gamepad",
    "launcher",
    "hardware",
];

/// What a restore is allowed to write to disk.
///
/// Travels inside `RestoreOptions` and rides along with the preview, so that
/// what `--dry-run` promises and what the restore does come out of one decision
/// rather than two copies drifting apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreGate {
    /// Manifest patterns that shield a file as save data.
    pub shields: Vec<String>,
    /// The user asked by hand for the snapshot's config to be written over this
    /// machine's (`--allow-ini`, the switch in the dialog). Off by default, and
    /// always off in auto-restore: writing PC A's config onto PC B is precisely
    /// the crash this module exists to prevent.
    pub allow_device_local: bool,
    /// The catalogue tags the destination folder as config and save at once
    /// (`savefilter::catalog_tags_config_as_save` in the agent). A snapshot of
    /// such a folder with no save data but its config has its config written,
    /// because there the config is the save: Space Marine II's campaign is
    /// `story_progression.cfg`. Decided per snapshot by [`Self::settle`].
    pub config_may_be_save: bool,
    /// Files the catalogue names one by one for this game, lowercased
    /// (`savedata.ini`). A snapshot with nothing else that is save data has them
    /// written, since then they are the save. Decided by [`Self::settle`] too.
    pub named_files: Vec<String>,
    /// This machine's [`FileRules`] for the destination folder.
    pub rules: FileRules,
    /// The types the uploading machine ticked, read off the version's
    /// [`shared_mark`]s by [`Self::settle`].
    pub shared: BTreeSet<String>,
}

impl RestoreGate {
    /// Wide open, the way things were before any of this existed. For tests and
    /// for callers that already did their own filtering.
    pub fn permissive() -> Self {
        Self {
            shields: Vec::new(),
            allow_device_local: true,
            config_may_be_save: false,
            named_files: Vec::new(),
            rules: FileRules::default(),
            shared: BTreeSet::new(),
        }
    }

    /// The gate for one snapshot, once its file list is known: open for config
    /// when not one file is save data otherwise, and either
    /// [`Self::config_may_be_save`] holds or the snapshot carries one of
    /// [`Self::named_files`]. Also where the uploader's [`shared_mark`]s are read.
    pub fn settle<'a>(&self, rel_paths: impl IntoIterator<Item = &'a str>) -> RestoreGate {
        let mut gate = self.clone();
        let guess =
            !gate.allow_device_local && (gate.config_may_be_save || !gate.named_files.is_empty());
        let mut any = false;
        let mut named = false;
        let mut has_save = false;
        for p in rel_paths {
            if let Some(t) = shared_type(p) {
                gate.shared.insert(t);
                continue;
            }
            if !guess || has_save {
                continue;
            }
            any = true;
            if classify(p, &gate.shields) == FileClass::SaveData {
                has_save = true;
                continue;
            }
            let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
            named |= gate.named_files.contains(&name);
        }
        if guess && !has_save {
            gate.allow_device_local = any && (gate.config_may_be_save || named);
        }
        gate
    }

    /// Does this snapshot file get written to disk?
    ///
    /// A type unticked here never is. A ticked one goes past what the automatic
    /// rules write only if the uploader ticked it too: otherwise PC A, which
    /// shares its `graphics.ini` with a laptop on the same monitor, would get
    /// the Deck's, which the Deck only uploaded as insurance.
    pub fn allows(&self, rel_path: &str) -> bool {
        if is_shared_mark(rel_path) {
            return false;
        }
        let automatic = classify(rel_path, &self.shields).is_restored(self.allow_device_local);
        match self.rules.verdict(rel_path) {
            Some(false) => false,
            Some(true) => automatic || self.shared.contains(&file_type(rel_path)),
            None => automatic,
        }
    }
}

/// Classifies a file by its path relative to the save root, `/`-separated, the
/// shape `walk_source` already produces.
///
/// `shields` are filename patterns lifted from the manifest (`*.sav`, `save*`).
/// Anything matching one is save data and leaves by the top door without
/// meeting another rule.
pub fn classify(rel_path: &str, shields: &[String]) -> FileClass {
    let lower = rel_path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);

    // The version's own bookkeeping (`shared_mark`), never a file of the save.
    // `.hoard-shared/ini` has no extension, which would make it player data,
    // and the server would name the version after it.
    if is_shared_mark(rel_path) {
        return FileClass::Junk;
    }

    // 1. The manifest rules: if it says this is a save, it is a save.
    if shielded(name, shields) {
        return FileClass::SaveData;
    }

    // 2. Unambiguous litter, the only thing that stops being uploaded.
    if JUNK_NAMES.contains(&name) {
        return FileClass::Junk;
    }
    // SQLite's rollback journal (`Cookies-journal`, `save.db-journal`): empty or
    // gone between writes, and full only while one is under way, which is the
    // moment a backup should not be copying it. Chromium keeps one per database.
    if name.ends_with("-journal") {
        return FileClass::Junk;
    }
    // The AppleDouble `._foo` files macOS scatters on non-HFS volumes.
    if name.starts_with("._") {
        return FileClass::Junk;
    }
    if let Some(ext) = extension_of(name) {
        if JUNK_EXTS.contains(&ext) {
            return FileClass::Junk;
        }
        // Half-written under the final extension: Factorio fills
        // `_autosave2.tmp.zip`, locked, and renames it to `_autosave2.zip`. Not
        // `.tmp.bak`, which the catalogue does list as a save (Groovekeeper).
        if ext != "bak" && extension_of(stem_of(name)) == Some("tmp") {
            return FileClass::Junk;
        }
    }
    if junk_location(&lower) {
        return FileClass::Junk;
    }

    // 3. Logs. The one broad rule in the junk rung, because a log is rewritten
    //    while the game runs and every rewrite was a version: issue #68, an
    //    Unreal game idling in its menu cut 11 versions in 10 minutes off
    //    `Saved/Logs/SMG029UE5.log` (written every ~2 s), ~200 in a 4 h session,
    //    and carried a 170 MB rotated log along with them. The 64 templates that
    //    save into `.log` come in shielded above, and the "File types" panel can
    //    tick the type back. A database's write-ahead log is the exception: it
    //    is the save's most recent writes, not a diary.
    if extension_of(name) == Some("log") {
        return if is_database_log(name) {
            FileClass::SaveData
        } else {
            FileClass::Junk
        };
    }
    if in_log_dir(&lower) && looks_like_a_log(name) {
        return FileClass::Junk;
    }

    // 4. Config and the rest of this machine's data. Uploaded, never restored
    //    on its own.
    if let Some(ext) = extension_of(name) {
        if CONFIG_EXTS.contains(&ext) {
            return FileClass::DeviceLocal;
        }
    }
    let stem = stem_of(name);
    if CONFIG_STEMS.contains(&stem) || CONFIG_STEM_SUFFIXES.iter().any(|s| stem.ends_with(s)) {
        return FileClass::DeviceLocal;
    }

    FileClass::SaveData
}

/// Under a folder of engine telemetry or caches, whatever the file is. The one
/// kind of junk the user's [`FileRules`] cannot bring back: a ticked `.json`
/// does not mean Unity's analytics queue.
pub fn in_junk_location(rel_path: &str) -> bool {
    junk_location(&rel_path.to_ascii_lowercase())
}

fn junk_location(lower: &str) -> bool {
    let segments: Vec<&str> = lower.split('/').collect();
    // Everything hanging off a telemetry directory.
    if segments
        .iter()
        .take(segments.len().saturating_sub(1))
        .any(|s| JUNK_SEGMENTS.contains(s))
    {
        return true;
    }
    // The Unity Analytics event queue, `Unity/<guid>/Analytics/...`. The GUID
    // identifies the *install*, so restoring it onto another machine clones its
    // analytics identity.
    is_under_unity_analytics(&segments)
}

/// LevelDB and RocksDB name their write-ahead log `000003.log`: Electron and
/// NW.js games keep the save in one (`Local Storage/leveldb`), and so does a
/// Bedrock world (`db/`). Restoring the tables without it, or next to another
/// machine's, loses or mixes the latest writes.
fn is_database_log(name: &str) -> bool {
    let stem = stem_of(name);
    stem.len() >= 6 && stem.bytes().all(|b| b.is_ascii_digit())
}

/// Under a `Logs` folder, whatever the file is called (`logs/latest.log.gz`).
fn in_log_dir(lower: &str) -> bool {
    let segments: Vec<&str> = lower.split('/').collect();
    segments
        .iter()
        .take(segments.len().saturating_sub(1))
        .any(|s| LOG_DIR_NAMES.contains(s))
}

/// What a game leaves in its `Logs` folder besides `.log` files: rotated ones
/// (`latest.log.gz`, `game.log.1`) and plain text. The folder's name alone is
/// not enough to stop uploading a file: a game that keeps its progress in
/// `Log/` (a captain's log, a quest journal) would lose it with no way back.
/// Anything else in there meets the rules below as it would anywhere.
fn looks_like_a_log(name: &str) -> bool {
    name.contains(".log.") || extension_of(name) == Some("txt")
}

/// Is this folder, relative to the save root, one of logs or inside one? For the
/// watcher, whose events name folders too: a log folder changing says nothing a
/// backup would carry.
pub fn is_log_dir(rel_dir: &str) -> bool {
    rel_dir
        .to_ascii_lowercase()
        .split('/')
        .any(|s| LOG_DIR_NAMES.contains(&s))
}

/// `Unity/<something>/Analytics/...` at any depth. The `unity` ancestor is
/// required so a game's own `analytics` folder is not mistaken for it.
fn is_under_unity_analytics(segments: &[&str]) -> bool {
    let Some(unity_at) = segments.iter().position(|s| *s == "unity") else {
        return false;
    };
    // The file itself does not count as a containing directory.
    segments
        .iter()
        .enumerate()
        .any(|(i, s)| i > unity_at && i + 1 < segments.len() && *s == "analytics")
}

/// Lowercase extension without the dot. `None` when there is none, or when the
/// dot opens the name: `.bashrc` has no extension, that is its name.
fn extension_of(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(ext)
}

/// The name without its extension.
fn stem_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// Is this manifest pattern any use as a shield?
///
/// `*` and `*.*` match everything, so they would shield the whole folder and
/// leave the filter doing nothing. They do not say *what* a save is, only "there
/// are files here", and 1,519 catalogue templates are exactly that.
pub fn is_useful_shield(pattern: &str) -> bool {
    let p = pattern.trim();
    if !p.contains('*') && !p.contains('?') {
        // A literal name is informative, and then it is not acting as a
        // wildcard at all: it still works as an exact shield.
        return !p.is_empty();
    }
    !matches!(p, "*" | "*.*" | "?" | "**")
}

/// Does the manifest name this file?
///
/// [`classify`] answers the wider question, since a file no pattern covers can
/// still be save data by its own name. This is the narrow one, and the
/// difference matters to detection: the manifest naming a file inside a folder
/// is the only evidence strong enough to keep a folder the name rules would
/// throw away.
pub fn matches_shield(rel_path: &str, shields: &[String]) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    shielded(&lower, shields)
}

/// [`matches_shield`] with the lowercasing already done, for [`classify`], which
/// runs once per file of every backup and has the lowered path in hand.
fn shielded(lower: &str, shields: &[String]) -> bool {
    let name = lower.rsplit('/').next().unwrap_or(lower);
    shields.iter().any(|p| glob_match(p, name))
}

/// Single-segment glob: `*` is anything including empty, `?` is one character.
/// No classes and no alternatives, because the manifest does not use them in the
/// last segment.
///
/// Written here rather than reused from `pathexpand` because the kernel does not
/// depend on `hoard-agent` (ADR 0021's hard rule: the kernel imports no shells).
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    // The last `*` seen and where the name was then, so we can backtrack.
    let (mut star, mut backtrack) = (usize::MAX, 0usize);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            backtrack = ni;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            backtrack += 1;
            ni = backtrack;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

// ---- the user's word per type

/// What the user ticked and unticked in one folder's "File types" panel, on
/// this machine. Extensions are lowercase and without the dot, and `""` is a
/// file with none. Only what differs from the automatic rules is stored, so a
/// folder nobody touched has none and behaves as it always did.
///
/// It does not travel: each machine has its own. See [`RestoreGate::allows`]
/// for how two machines agree on a type without knowing each other's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRules {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub include: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub exclude: BTreeSet<String>,
    /// Single files left out, relative to the folder and `/`-separated.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub skip: BTreeSet<String>,
}

impl FileRules {
    pub fn is_empty(&self) -> bool {
        self.include.is_empty() && self.exclude.is_empty() && self.skip.is_empty()
    }

    /// Whether the user took out this very file. Without case, as Windows reads
    /// it: a game that rewrites `Replay.dat` as `replay.dat` still means it.
    pub fn skips(&self, rel_path: &str) -> bool {
        !self.skip.is_empty()
            && (self.skip.contains(rel_path)
                || self
                    .skip
                    .iter()
                    .any(|f| f.to_lowercase() == rel_path.to_lowercase()))
    }

    /// `Some(true)` ticked, `Some(false)` unticked, `None` left to the automatic
    /// rules. Unticked wins a tie, and a telemetry folder is never ticked.
    pub fn verdict(&self, rel_path: &str) -> Option<bool> {
        if self.skips(rel_path) {
            return Some(false);
        }
        let t = file_type(rel_path);
        if self.exclude.contains(&t) {
            return Some(false);
        }
        if self.include.contains(&t) && !in_junk_location(rel_path) {
            return Some(true);
        }
        None
    }
}

/// The type the panel files `rel_path` under: its extension, lowercase, or `""`.
pub fn file_type(rel_path: &str) -> String {
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let name = name.to_ascii_lowercase();
    extension_of(&name).unwrap_or("").to_string()
}

/// The folder a version carries its [`shared_mark`]s in. A restore never writes
/// it and a walk never uploads one found on disk (an older app restoring a newer
/// version leaves it there).
pub const SHARED_MARK_DIR: &str = ".hoard-shared";

/// How a mark names a file with no extension.
const NO_EXT_MARK: &str = "(none)";

/// An empty file in the version that says "the machine that uploaded this
/// ticked `file_type`".
pub fn shared_mark(file_type: &str) -> String {
    let t = if file_type.is_empty() {
        NO_EXT_MARK
    } else {
        file_type
    };
    format!("{SHARED_MARK_DIR}/{t}")
}

/// Whether `rel_path` lies in [`SHARED_MARK_DIR`].
pub fn is_shared_mark(rel_path: &str) -> bool {
    rel_path
        .split('/')
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case(SHARED_MARK_DIR))
        && rel_path.contains('/')
}

/// The type a [`shared_mark`] stands for.
pub fn shared_type(rel_path: &str) -> Option<String> {
    if !is_shared_mark(rel_path) {
        return None;
    }
    let (_, t) = rel_path.split_once('/')?;
    if t.is_empty() || t.contains('/') {
        return None;
    }
    Some(if t == NO_EXT_MARK {
        String::new()
    } else {
        t.to_ascii_lowercase()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(path: &str) -> FileClass {
        classify(path, &[])
    }

    #[test]
    fn plain_save_files_are_save_data() {
        for p in [
            "save1.sav",
            "autosave/autosave0.sav",
            "bmonster_4_6_2026_auto_1242.pss",
            "savedGames.gd",
            "level.dat",
            "world/region/r.0.0.mca",
        ] {
            assert_eq!(c(p), FileClass::SaveData, "{p}");
        }
    }

    /// A real user's folder that currently syncs whole. This is the case that
    /// motivated the module.
    #[test]
    fn the_unity_folder_that_started_this() {
        assert_eq!(c("Player.log"), FileClass::Junk);
        assert_eq!(c("Player-prev.log"), FileClass::Junk);
        assert_eq!(c("steam_autocloud.vdf"), FileClass::Junk);
        assert_eq!(
            c("Unity/0a8833bc-a8ad-47f7-abed-f8d04a6f02f8/Analytics/values"),
            FileClass::Junk
        );
        assert_eq!(
            c("Unity/ShaderVariantAnalytics/ShaderRuntimeInfoEvent.json"),
            FileClass::Junk
        );
        // And the saves in the same folder come out untouched.
        assert_eq!(c("savedGames2.gd"), FileClass::SaveData);
        assert_eq!(c("savedGamesDeepBackup.gd.restore"), FileClass::SaveData);
    }

    #[test]
    fn an_electron_profile_keeps_its_saves_and_drops_its_caches() {
        for p in [
            "Default/GPUCache/index",
            "GraphiteDawnCache/index",
            "Default/Code Cache/js/index",
            "Default/Cache/Cache_Data/data_0",
            "Crashpad/settings.dat",
            "Local State",
            "Network Persistent State",
            "Default/TransportSecurity",
            "Default/Trust Tokens",
            "Default/Cookies-journal",
            "History-journal",
            "Default/Session Storage/000003.log",
            "blob_storage/6f1c/0",
        ] {
            assert_eq!(c(p), FileClass::Junk, "{p}");
        }
        for p in [
            "Saves/Default/file1.rpgsave",
            "Default/Local Storage/leveldb/000003.log",
            "Default/IndexedDB/file__0.indexeddb.leveldb/CURRENT",
            // A game could call its save any of these.
            "Cookies",
            "History",
            "Saves/state.db-wal",
        ] {
            assert_ne!(c(p), FileClass::Junk, "{p}");
        }
    }

    #[test]
    fn os_and_temp_junk() {
        for p in [
            ".DS_Store",
            "Thumbs.db",
            "desktop.ini",
            "._save.sav",
            "crash_2026.dmp",
            "save.sav.tmp",
            "download.part",
            "_autosave2.tmp.zip",
            "saves/World.TMP.zip",
        ] {
            assert_eq!(c(p), FileClass::Junk, "{p}");
        }
    }

    #[test]
    fn a_name_that_only_mentions_tmp_is_still_a_save() {
        for p in [
            "_autosave2.zip",
            "tmp.zip",
            ".tmp.zip",
            "save_tmp.zip",
            "Game_0_backup_27tmp.db",
            "tmp.d/save.zip",
            "save_slot_1.es3.tmp.bak",
        ] {
            assert_eq!(c(p), FileClass::SaveData, "{p}");
        }
        assert_eq!(
            classify("world.tmp.zip", &["*.zip".to_string()]),
            FileClass::SaveData,
            "the catalogue's pattern outranks the rule"
        );
    }

    #[test]
    fn config_is_device_local_not_junk() {
        for p in [
            "graphics.ini",
            "settings.toml",
            "config.json",
            "GraphicsSettings.json",
            "Fallout4Prefs.ini",
            "UserOptions.dat",
            "keybinds.cfg",
            "video.yaml",
        ] {
            assert_eq!(c(p), FileClass::DeviceLocal, "{p}");
        }
    }

    /// Issue #68: the tracked folder was the Unreal project's, and its live log
    /// cut a version a minute while the game sat in its menu.
    #[test]
    fn logs_stay_out_of_the_backup() {
        for p in [
            "Saved/Logs/SMG029UE5.log",
            "Saved/Logs/SMG029UE5-backup-2026.11.07-22.53.50.log",
            "debug.log",
            "Player.log",
            "logs/latest.log.gz",
            "Logs/2026-11-07.txt",
        ] {
            assert_eq!(c(p), FileClass::Junk, "{p}");
        }
        assert_eq!(c("Saved/SaveGames/OptionPCOnly.sav"), FileClass::SaveData);
        assert_eq!(
            c("Saved/Config/Windows/GameUserSettings.ini"),
            FileClass::DeviceLocal
        );
        // A file merely called `log` is not in a log folder.
        assert_eq!(c("captain/log"), FileClass::SaveData);
    }

    /// Only what looks like a log goes. A save that happens to live in a
    /// folder called `Log` still uploads.
    #[test]
    fn a_log_folder_does_not_swallow_saves() {
        for p in [
            "logs/game.log.1",
            "Logs/old/client.log.old",
            "log/notes.txt",
        ] {
            assert_eq!(c(p), FileClass::Junk, "{p}");
        }
        for p in [
            "Log/progress.json",
            "CaptainsLog/log/entry_03.sav",
            "logs/world.dat",
            "logs/voyage.logbook",
        ] {
            assert_eq!(c(p), FileClass::SaveData, "{p}");
        }
        assert_eq!(c("Logs/LogSettings.ini"), FileClass::DeviceLocal);
    }

    #[test]
    fn a_database_write_ahead_log_is_the_save() {
        for p in [
            "Default/Local Storage/leveldb/000003.log",
            "Default/IndexedDB/file__0.indexeddb.leveldb/000005.log",
            "minecraftWorlds/abc=/db/000012.log",
        ] {
            assert_eq!(c(p), FileClass::SaveData, "{p}");
        }
        assert_eq!(
            c("123.log"),
            FileClass::Junk,
            "too short for a database log"
        );
    }

    #[test]
    fn a_log_the_catalogue_or_the_user_names_comes_back() {
        let shield = vec!["*.log".to_string()];
        assert_eq!(classify("journal.log", &shield), FileClass::SaveData);
        assert_eq!(classify("Logs/journal.log", &shield), FileClass::SaveData);

        let ticked = FileRules {
            include: ["log".to_string()].into(),
            ..FileRules::default()
        };
        assert_eq!(ticked.verdict("Saved/Logs/SMG029UE5.log"), Some(true));
    }

    #[test]
    fn the_watcher_knows_a_log_folder() {
        assert!(is_log_dir("Saved/Logs"));
        assert!(is_log_dir("logs"));
        assert!(is_log_dir("Saved/Logs/old"));
        assert!(!is_log_dir("Saved/SaveGames"));
        assert!(!is_log_dir("Saved/Catalogs"));
    }

    /// The ladder's rule: anything doubtful still uploads. Only unambiguous
    /// litter stays out of the snapshot.
    #[test]
    fn only_junk_is_dropped_from_the_backup() {
        assert!(!FileClass::Junk.is_backed_up());
        assert!(FileClass::DeviceLocal.is_backed_up());
        assert!(FileClass::SaveData.is_backed_up());
    }

    #[test]
    fn device_local_needs_an_explicit_yes_to_be_restored() {
        assert!(!FileClass::DeviceLocal.is_restored(false));
        assert!(FileClass::DeviceLocal.is_restored(true));
        // Litter does not come back even on request; the switch is for config.
        assert!(!FileClass::Junk.is_restored(true));
        assert!(FileClass::SaveData.is_restored(false));
    }

    /// 582 catalogue templates use `*.ini` as their save pattern. Unshielded,
    /// the extension rule would take them all.
    #[test]
    fn the_manifest_shield_beats_every_rule_below_it() {
        let shields = vec!["*.ini".to_string()];
        assert_eq!(classify("save01.ini", &shields), FileClass::SaveData);
        assert_eq!(classify("save01.ini", &[]), FileClass::DeviceLocal);

        let log_shield = vec!["*.log".to_string()];
        assert_eq!(classify("player.log", &log_shield), FileClass::SaveData);
        assert_eq!(classify("player.log", &[]), FileClass::Junk);
    }

    #[test]
    fn shields_match_on_the_basename_at_any_depth() {
        let shields = vec!["*.bksav".to_string()];
        assert_eq!(
            classify("Saves/slot3/quick.bksav", &shields),
            FileClass::SaveData
        );
    }

    #[test]
    fn degenerate_patterns_are_not_shields() {
        // These would shield the whole folder and leave the filter doing
        // nothing.
        assert!(!is_useful_shield("*"));
        assert!(!is_useful_shield("*.*"));
        assert!(!is_useful_shield("**"));
        assert!(is_useful_shield("*.sav"));
        assert!(is_useful_shield("save*"));
        assert!(is_useful_shield("gamedata.bin"));
    }

    #[test]
    fn the_gate_is_shut_for_config_by_default() {
        let gate = RestoreGate::default();
        assert!(gate.allows("slot1.sav"));
        assert!(!gate.allows("graphics.ini"));
        assert!(!gate.allows("Player.log"));
    }

    #[test]
    fn the_gate_opens_for_config_when_asked_but_never_for_junk() {
        let gate = RestoreGate {
            shields: Vec::new(),
            allow_device_local: true,
            config_may_be_save: false,
            named_files: Vec::new(),
            ..RestoreGate::default()
        };
        assert!(gate.allows("graphics.ini"));
        // Litter does not come back even on request.
        assert!(!gate.allows("Player.log"));
        assert!(!gate.allows(".DS_Store"));
    }

    #[test]
    fn a_shielded_config_file_still_goes_through_a_shut_gate() {
        let gate = RestoreGate {
            shields: vec!["*.ini".to_string()],
            allow_device_local: false,
            config_may_be_save: false,
            named_files: Vec::new(),
            ..RestoreGate::default()
        };
        assert!(gate.allows("save01.ini"));
    }

    #[test]
    fn a_config_only_snapshot_of_a_config_and_save_folder_writes_its_config() {
        let gate = RestoreGate {
            config_may_be_save: true,
            ..RestoreGate::default()
        };
        let settled = gate.settle(["story_progression.cfg", "weapon_progression.cfg"]);
        assert!(settled.allows("story_progression.cfg"));
        // With real save data beside it, the config is this machine's again.
        let settled = gate.settle(["slot1.sav", "graphics.cfg"]);
        assert!(!settled.allows("graphics.cfg"));
        // And never without the catalogue's word.
        let settled = RestoreGate::default().settle(["story_progression.cfg"]);
        assert!(!settled.allows("story_progression.cfg"));
    }

    #[test]
    fn a_file_the_catalogue_names_is_written_when_it_is_all_there_is() {
        let gate = RestoreGate {
            named_files: vec!["savedata.ini".into()],
            ..RestoreGate::default()
        };
        assert!(gate.settle(["savedata.ini"]).allows("savedata.ini"));
        // Next to real saves it is config again.
        assert!(!gate
            .settle(["slot1.sav", "savedata.ini"])
            .allows("savedata.ini"));
        // And a snapshot without it opens nothing.
        assert!(!gate.settle(["graphics.ini"]).allows("graphics.ini"));
    }

    fn rules(include: &[&str], exclude: &[&str]) -> FileRules {
        FileRules {
            include: include.iter().map(|s| s.to_string()).collect(),
            exclude: exclude.iter().map(|s| s.to_string()).collect(),
            skip: BTreeSet::new(),
        }
    }

    #[test]
    fn a_skipped_file_is_out_and_its_type_stays() {
        let r = FileRules {
            skip: ["replays/Long.sav".to_string()].into(),
            ..rules(&["sav"], &[])
        };
        assert_eq!(r.verdict("replays/long.sav"), Some(false));
        assert_eq!(r.verdict("replays/short.sav"), Some(true));
        assert_eq!(r.verdict("Long.sav"), Some(true));
        assert!(!r.is_empty());
        let gate = RestoreGate {
            rules: r,
            allow_device_local: true,
            ..RestoreGate::default()
        };
        // Another machine's copy of it is never written over this one's.
        let gate = gate.settle(["replays/Long.sav", "slot1.sav"]);
        assert!(!gate.allows("replays/Long.sav"));
        assert!(gate.allows("slot1.sav"));
    }

    #[test]
    fn a_rule_goes_by_extension_and_never_into_telemetry() {
        let r = rules(&["json", ""], &["log"]);
        assert_eq!(r.verdict("Saves/GraphicsSettings.JSON"), Some(true));
        assert_eq!(r.verdict("README"), Some(true));
        assert_eq!(r.verdict("debug.log"), Some(false));
        assert_eq!(r.verdict("slot1.sav"), None);
        assert_eq!(
            r.verdict("Unity/ShaderVariantAnalytics/ShaderRuntimeInfoEvent.json"),
            None
        );
        // Unticked wins a tie.
        assert_eq!(rules(&["ini"], &["ini"]).verdict("a.ini"), Some(false));
    }

    #[test]
    fn marks_round_trip() {
        assert_eq!(shared_mark("ini"), ".hoard-shared/ini");
        assert_eq!(shared_type(".hoard-shared/ini"), Some("ini".into()));
        assert_eq!(shared_type(&shared_mark("")), Some(String::new()));
        assert_eq!(shared_type(".hoard-shared"), None);
        assert_eq!(shared_type("saves/.hoard-shared/ini"), None);
        assert!(is_shared_mark(".hoard-shared/whatever/deep"));
        assert!(!is_shared_mark("graphics.ini"));
        // Not even a catalogue pattern makes one a save.
        assert_eq!(
            classify(".hoard-shared/ini", &["*".to_string()]),
            FileClass::Junk
        );
    }

    /// The whole point: PC and laptop tick `.ini`, the Deck does not.
    #[test]
    fn config_crosses_only_where_both_ends_ticked_it() {
        let pc = RestoreGate {
            rules: rules(&["ini"], &[]),
            ..RestoreGate::default()
        };
        // The laptop ticked it too: its version carries the mark.
        let from_laptop = pc.settle(["slot1.sav", "graphics.ini", ".hoard-shared/ini"]);
        assert!(from_laptop.allows("graphics.ini"));
        assert!(!from_laptop.allows(".hoard-shared/ini"));
        // The Deck uploaded its own as insurance: no mark, not written.
        let from_deck = pc.settle(["slot1.sav", "graphics.ini"]);
        assert!(!from_deck.allows("graphics.ini"));
        assert!(from_deck.allows("slot1.sav"));
        // And the Deck, which did not tick it, writes nobody's.
        let deck =
            RestoreGate::default().settle(["slot1.sav", "graphics.ini", ".hoard-shared/ini"]);
        assert!(!deck.allows("graphics.ini"));
    }

    #[test]
    fn unticked_is_never_written_and_ticked_junk_needs_the_mark() {
        let gate = RestoreGate {
            rules: rules(&["dmp"], &["sav"]),
            allow_device_local: true,
            ..RestoreGate::default()
        };
        assert!(!gate.settle(["slot1.sav"]).allows("slot1.sav"));
        assert!(!gate.settle(["crash.dmp"]).allows("crash.dmp"));
        assert!(gate
            .settle(["crash.dmp", ".hoard-shared/dmp"])
            .allows("crash.dmp"));
    }

    /// The marks are not files of the save: they must not count as the save
    /// data that keeps a config-only snapshot's config shut.
    #[test]
    fn a_mark_is_not_save_data_for_the_config_guess() {
        let gate = RestoreGate {
            config_may_be_save: true,
            ..RestoreGate::default()
        };
        let settled = gate.settle([".hoard-shared/cfg", "story_progression.cfg"]);
        assert!(settled.allows("story_progression.cfg"));
        assert!(settled.shared.contains("cfg"));
    }

    #[test]
    fn glob_basics() {
        assert!(glob_match("*.sav", "slot1.sav"));
        assert!(!glob_match("*.sav", "slot1.savx"));
        assert!(glob_match("save*", "save"));
        assert!(glob_match("profile?.sav", "profile1.sav"));
        assert!(!glob_match("profile?.sav", "profile12.sav"));
        assert!(glob_match("*save*.dat", "my_save_2.dat"));
    }

    /// A game's own `analytics` folder is not Unity telemetry. The `Unity/`
    /// ancestor is what condemns it.
    #[test]
    fn analytics_alone_is_not_enough() {
        assert_eq!(c("analytics/run1.sav"), FileClass::SaveData);
        assert_eq!(c("Unity/x/Analytics/run1.sav"), FileClass::Junk);
    }

    #[test]
    fn dotfiles_have_no_extension() {
        assert_eq!(extension_of(".bashrc"), None);
        assert_eq!(extension_of("save.sav"), Some("sav"));
        assert_eq!(stem_of("graphicssettings.json"), "graphicssettings");
    }
}
