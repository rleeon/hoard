//! One game's saves inside a folder many games share.
//!
//! RetroArch and most console emulators keep every game's save loose in one
//! folder, each file named after the ROM: `snes/Chrono Trigger.srm` next to
//! `snes/Super Metroid.srm`, with the states a folder further down. Tracked as a
//! folder, playing one game uploads all of them and two machines on different
//! games fight over the lot (issues #125 and #145).
//!
//! Such a save is written as its folder, the game's name and `.*`:
//! `saves/snes/Chrono Trigger.*`. It is a path, and not a folder with a filter
//! beside it, because `local_path` is what everything is keyed by: the duplicate
//! checks, the ignore lists, the file rules, the hash cache. Two games in one
//! folder stay two entries in all of them. And code that has not heard of this
//! sees a path that is not on disk and does nothing, instead of taking the whole
//! folder for the game's.
//!
//! Reading or writing those files goes through [`GameFiles`]; anything that wants
//! the real directory asks [`folder_of`].

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hoard_core::ids::slugify;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// What ends the path of a save that is one game's files. No file on Windows can
/// be called that, and a real one elsewhere wins (see [`GameFiles::of`]).
const ANY_EXTENSION: &str = ".*";

/// What a cartridge or a memory card is saved as, by RetroArch's cores and by the
/// emulators that share its folder.
pub(crate) const SAVE_EXTS: &[&str] = &[
    "srm", "sav", "saveram", "dsv", "eep", "fla", "sra", "mpk", "rtc", "mcr", "mcd", "ps2", "brm",
    "bkr", "bcr", "nv", "nvr", "hi", "fs", "flash", "smpc", "eeprom", "sram",
];

/// The longest a [`game_key`] gets before its hash. The slug it goes into also
/// carries the emulator and the system, and has a limit of its own.
const MAX_KEY_LEN: usize = 48;

/// A dash and eight digits, what [`with_hash`] puts behind.
const HASH_LEN: usize = 9;

/// The longest a [`folder_key`] gets. With the longest emulator id and the longest
/// key it still fits `hoard_core::ids::MAX_SLUG_LEN`.
const MAX_FOLDER_KEY_LEN: usize = 17;

/// What sits next to the saves and is none: settings, notes, pictures.
const NOT_SAVES: &[&str] = &[
    "cfg", "ini", "conf", "opt", "txt", "log", "nfo", "md", "json", "xml", "yml", "yaml", "png",
    "jpg", "jpeg", "bmp", "gif", "db", "tmp", "bak", "old", "lock", "bat", "sh", "exe", "dll",
    "lnk", "url",
];

/// How far below the shared folder a game's files are looked for when nobody has
/// named the game yet: `n64/sram`, `snes/libretro.snes9x`.
const DISCOVERY_DEPTH: usize = 2;

/// One game's files in a shared folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFiles {
    /// The folder on disk. Relative paths in the backups hang off it.
    pub folder: PathBuf,
    /// The game, as its files are called.
    pub name: String,
    key: String,
}

impl GameFiles {
    pub fn new(folder: &Path, name: &str) -> Self {
        Self {
            folder: folder.to_path_buf(),
            name: name.to_string(),
            key: game_key(name),
        }
    }

    /// The game `path` stands for, or `None` for an ordinary file or folder.
    pub fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?.strip_suffix(ANY_EXTENSION)?;
        let folder = path.parent()?;
        if name.is_empty() || folder.as_os_str().is_empty() || path.symlink_metadata().is_ok() {
            return None;
        }
        Some(Self::new(folder, name))
    }

    /// The path the save is tracked as.
    pub fn path(&self) -> PathBuf {
        self.folder.join(format!("{}{ANY_EXTENSION}", self.name))
    }

    /// What identifies the game on any machine, and the end of its slug.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Whether the file at `rel` (`/`-separated, relative to the folder) is the
    /// game's: named after it, or inside a folder that is (`nvram/pacman/nvram`).
    /// The whole name counts, so "Mario" leaves "Mario Kart" alone.
    pub fn matches(&self, rel: &str) -> bool {
        keys_of(rel).any(|key| key == self.key)
    }

    /// [`Self::matches`] for a path as the disk or the watcher gives it.
    pub fn owns(&self, path: &Path) -> bool {
        relative(&self.folder, path).is_some_and(|rel| self.matches(&rel))
    }

    /// The game's files on disk right now, from a listing the games of one folder
    /// share: the engine asks every save on every tick, and a folder of 300 games
    /// must not be read 300 times over.
    pub fn files(&self) -> Vec<PathBuf> {
        let listing = listing_of(&self.folder);
        listing.files.get(&self.key).cloned().unwrap_or_default()
    }

    /// Whether the game has no file, known for certain: a folder that could not be
    /// read whole (a network share gone for a moment) does not count as empty.
    pub fn is_empty(&self) -> bool {
        let listing = listing_of(&self.folder);
        listing.whole && !listing.files.contains_key(&self.key)
    }
}

/// The directory a save lives in: its own, or the one it shares.
pub fn folder_of(path: &Path) -> Cow<'_, Path> {
    match GameFiles::of(path) {
        Some(game) => Cow::Owned(game.folder),
        None => Cow::Borrowed(path),
    }
}

/// `std::fs::canonicalize` for a save's path. One game's files resolve the folder
/// and keep the name.
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    match GameFiles::of(path) {
        Some(game) => {
            let folder = std::fs::canonicalize(&game.folder)?;
            Ok(GameFiles { folder, ..game }.path())
        }
        None => std::fs::canonicalize(path),
    }
}

/// Whether there is somewhere to read the save from: a file, a folder, or the
/// folder the game's files share.
pub fn can_be_read(path: &Path) -> bool {
    let folder = folder_of(path);
    folder.is_dir() || path.is_file()
}

/// Whether a copy of the save as it is now would have anything in it.
pub fn has_files(path: &Path) -> bool {
    match GameFiles::of(path) {
        Some(game) => !game.files().is_empty(),
        None => std::fs::read_dir(path).is_ok_and(|mut entries| entries.any(|e| e.is_ok())),
    }
}

/// The slug part that identifies a game by the name of its files. Every machine
/// has to reach the same one, so it depends on nothing but the name.
///
/// A name [`slugify`] cannot carry whole (accents, Japanese, the pluses of "Red++",
/// too long) gets a hash of it at the end, or every Japanese game would be the same
/// one. Feeding a key back in returns it, which is what lets a save be linked by its
/// slug alone.
pub fn game_key(name: &str) -> String {
    let name: String = name.trim().nfc().collect::<String>().to_lowercase();
    let key = slugify(&name);
    let whole = key.len() <= MAX_KEY_LEN + HASH_LEN
        && name.chars().any(|c| c.is_ascii_alphanumeric())
        && !name.chars().any(|c| match c.is_ascii() {
            true => c.is_ascii_punctuation() && !"-_.,:'!&()[]".contains(c),
            false => c.is_alphanumeric(),
        });
    if whole {
        return key;
    }
    with_hash(&key, &name, MAX_KEY_LEN)
}

/// The slug part of a folder many games share, a console's or a core's. RetroArch
/// can name them after the playlist, and "Nintendo - Super Nintendo Entertainment
/// System" would leave the game no room.
pub(crate) fn folder_key(folder: &str) -> String {
    shortened(&game_key(folder), MAX_FOLDER_KEY_LEN)
}

/// `slug` in no more than `max` characters, and still telling two apart.
pub(crate) fn shortened(slug: &str, max: usize) -> String {
    if slug.len() <= max {
        return slug.to_string();
    }
    with_hash(slug, slug, max - HASH_LEN)
}

/// The first `keep` characters of `slug` and a hash of `whole`.
fn with_hash(slug: &str, whole: &str, keep: usize) -> String {
    let start = slug.get(..keep).unwrap_or(slug).trim_end_matches('-');
    let digest = Sha256::digest(whole.as_bytes());
    format!("{start}-{}", hex::encode(&digest[..4]))
}

/// The game a save file is named after: `Chrono Trigger.srm`,
/// `Chrono Trigger.state1`, `Chrono Trigger.state.auto.png`, `Crash_1.mcd`.
pub fn name_of(file: &str) -> &str {
    if let Some((name, _)) = split_save_name(file) {
        return name;
    }
    match file.rsplit_once('.') {
        // An extension has no spaces: "Dr. Mario" has none and "Dr. Mario.oops" one.
        Some((name, ext)) if !name.is_empty() && !ext.is_empty() && !ext.contains(' ') => name,
        _ => file,
    }
}

/// Whether the file is a cartridge save, a memory card or a state, going by what
/// it is called.
pub(crate) fn is_save_file(file: &str) -> bool {
    split_save_name(file).is_some()
}

/// Whether the file is a cartridge save or a memory card. A state is not one.
pub(crate) fn is_cartridge_save(file: &str) -> bool {
    split_save_name(file).is_some_and(|(_, state)| !state)
}

/// The name in a file known to be a save, and whether it is a state.
fn split_save_name(file: &str) -> Option<(&str, bool)> {
    let (stem, ext) = file.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    let ext = ext.to_ascii_lowercase();
    // The picture of a state, and the copy some cores keep of the last save.
    if ext == "png" || ext == "bak" {
        return split_save_name(stem);
    }
    if is_state_ext(&ext) {
        return Some((stem, true));
    }
    if ext == "auto" {
        let (name, inner) = stem.rsplit_once('.')?;
        return (!name.is_empty() && is_state_ext(&inner.to_ascii_lowercase()))
            .then_some((name, true));
    }
    if ext == "zip" {
        // DOSBox Pure keeps the game's disk changes as `<game>.pure.zip`.
        let (name, inner) = stem.rsplit_once('.')?;
        return (!name.is_empty() && inner.eq_ignore_ascii_case("pure")).then_some((name, false));
    }
    if !SAVE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let name = if ext == "mcd" || ext == "mcr" {
        without_card_slot(stem)
    } else {
        stem
    };
    Some((name, false))
}

/// `state`, `state1`, `state12`.
fn is_state_ext(ext: &str) -> bool {
    ext.strip_prefix("state")
        .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

/// The card's slot is not part of the game's name: `Crash_1` from DuckStation,
/// `Crash.1` from Beetle PSX.
fn without_card_slot(stem: &str) -> &str {
    if is_shared_card(stem) {
        return stem;
    }
    match stem.rsplit_once(['_', '.']) {
        Some((name, slot))
            if !name.is_empty() && slot.len() == 1 && slot.as_bytes()[0].is_ascii_digit() =>
        {
            name
        }
        _ => stem,
    }
}

/// A memory card every game writes to: `Mcd001` (PCSX2), `shared_card_1`
/// (DuckStation), `pcsx-card1` (PCSX ReARMed). It is no game's.
pub(crate) fn is_shared_card(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["mcd", "shared_card_", "pcsx-card"].iter().any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The games with a save in `folder` or a couple of folders below it, by the name
/// of their files, each one once. Empty when all there is are cards every game
/// shares: there is no telling the games apart in those, and the folder is kept
/// whole.
///
/// Next to files known to be saves, a loose one of a kind not known (ScummVM's
/// `monkey.s00`) is a game too: it was in the backup when the folder went up whole,
/// and leaving it out would be leaving it out in silence.
pub fn games_in(folder: &Path) -> Vec<String> {
    without_only_shared_cards(names_below(folder, DISCOVERY_DEPTH))
}

/// [`games_in`] for the files loose in `folder` alone.
pub(crate) fn games_loose_in(folder: &Path) -> Vec<String> {
    without_only_shared_cards(names_below(folder, 0))
}

/// Whether [`games_in`] would look at anything in `folder`, shared cards included.
pub(crate) fn has_named_saves(folder: &Path) -> bool {
    !names_below(folder, DISCOVERY_DEPTH).is_empty()
}

fn without_only_shared_cards(names: Vec<String>) -> Vec<String> {
    if names.iter().all(|n| is_shared_card(n)) {
        return Vec::new();
    }
    names
}

fn names_below(folder: &Path, depth: usize) -> Vec<String> {
    let mut found: HashMap<String, String> = HashMap::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, level)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file = entry.file_name();
            if (kind.is_file() || kind.is_dir()) && file.to_str().is_some_and(is_save_file) {
                let name = file.to_str().map_or("", name_of);
                // Whichever spelling sorts first, so every scan names it alike.
                found
                    .entry(game_key(name))
                    .and_modify(|kept| {
                        if name < kept.as_str() {
                            *kept = name.to_string();
                        }
                    })
                    .or_insert_with(|| name.to_string());
            } else if kind.is_dir() && level < depth {
                stack.push((entry.path(), level + 1));
            } else if kind.is_file() && level == 0 {
                unknown.extend(file.to_str().and_then(unknown_save).map(str::to_string));
            }
        }
    }
    if found.values().any(|name| !is_shared_card(name)) {
        unknown.sort();
        for name in unknown {
            found.entry(game_key(&name)).or_insert(name);
        }
    }
    let mut names: Vec<String> = found.into_values().collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// The name in a file that may be a save of a kind not known.
fn unknown_save(file: &str) -> Option<&str> {
    let (stem, ext) = file.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let may_be =
        !stem.is_empty() && !stem.starts_with('.') && !ext.is_empty() && !ext.contains(' ');
    (may_be && !NOT_SAVES.contains(&ext.as_str())).then_some(stem)
}

/// The name `title`, the end of a game's slug, stands for among the files of one of
/// its versions: `snes9x-chrono-trigger` is "Chrono Trigger" where there is a
/// `Chrono Trigger.srm`. Nothing in the slug says where the folder's name ends and
/// the game's begins.
pub(crate) fn name_in_version(title: &str, files: &[String]) -> Option<String> {
    files
        .iter()
        .flat_map(|rel| names_of(rel))
        .map(|name| (game_key(name), name))
        .filter(|(key, _)| {
            title
                .strip_suffix(key.as_str())
                .is_some_and(|folder| folder.is_empty() || folder.ends_with('-'))
        })
        .max_by_key(|(key, _)| key.len())
        .map(|(_, name)| name.to_string())
}

/// The game's name without the tags a ROM set hangs on it: `Chrono Trigger (USA)`
/// is "Chrono Trigger".
pub fn title_of(name: &str) -> &str {
    let end = [" (", " ["].iter().filter_map(|tag| name.find(tag)).min();
    match end.map(|at| name[..at].trim()) {
        Some(title) if !title.is_empty() => title,
        _ => name,
    }
}

/// Every name on the way to a file: the folders it is in and its own. PCSX2 can keep
/// a card as a folder, `Crash.ps2/`, and that is named as the file would be.
fn names_of(rel: &str) -> impl Iterator<Item = &str> + '_ {
    let (dirs, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    dirs.split('/')
        .filter(|dir| !dir.is_empty())
        .map(|dir| split_save_name(dir).map_or(dir, |(name, _)| name))
        .chain(std::iter::once(name_of(file)))
}

fn keys_of(rel: &str) -> impl Iterator<Item = String> + '_ {
    names_of(rel).map(game_key)
}

fn relative(folder: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(folder).ok()?;
    let rel = rel.to_string_lossy().replace('\\', "/");
    (!rel.is_empty()).then_some(rel)
}

/// What a shared folder holds.
#[derive(Default)]
struct Listing {
    /// Every file, by the games it can belong to.
    files: HashMap<String, Vec<PathBuf>>,
    /// Nothing in it failed to be read. A folder that is not there holds nothing,
    /// and that is known.
    whole: bool,
}

/// How long a listing serves. Under the engine's fastest tick, so every tick sees
/// the folder as it is then.
const LISTING_TTL: Duration = Duration::from_secs(1);

fn listing_of(folder: &Path) -> Arc<Listing> {
    type Cache = Mutex<HashMap<PathBuf, (Instant, Arc<Listing>)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let kept = |at: &Instant| !cfg!(test) && at.elapsed() < LISTING_TTL;
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|_, (at, _)| kept(at));
        if let Some((_, listing)) = cache.get(folder) {
            return Arc::clone(listing);
        }
    }
    let listing = Arc::new(list(folder));
    if !listing.whole {
        return listing;
    }
    if let Ok(mut cache) = cache.lock() {
        cache.insert(folder.to_path_buf(), (Instant::now(), Arc::clone(&listing)));
    }
    listing
}

fn list(folder: &Path) -> Listing {
    let mut out = Listing {
        whole: true,
        ..Listing::default()
    };
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                out.whole &= e.kind() == std::io::ErrorKind::NotFound;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                out.whole = false;
                continue;
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => stack.push(path),
                Ok(kind) if kind.is_file() => {
                    let Some(rel) = relative(folder, &path) else {
                        continue;
                    };
                    for key in keys_of(&rel).collect::<std::collections::HashSet<_>>() {
                        out.files.entry(key).or_default().push(path.clone());
                    }
                }
                _ => {}
            }
        }
    }
    for files in out.files.values_mut() {
        files.sort();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn put(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"data").unwrap();
    }

    #[test]
    fn a_save_file_gives_away_its_game() {
        for (file, name) in [
            ("Chrono Trigger.srm", "Chrono Trigger"),
            ("Chrono Trigger.state", "Chrono Trigger"),
            ("Chrono Trigger.state12", "Chrono Trigger"),
            ("Chrono Trigger.state.auto", "Chrono Trigger"),
            ("Chrono Trigger.state1.png", "Chrono Trigger"),
            ("Chrono Trigger.state.auto.png", "Chrono Trigger"),
            ("Chrono Trigger.srm.bak", "Chrono Trigger"),
            ("Chrono Trigger.000", "Chrono Trigger"),
            ("Dr. Mario.srm", "Dr. Mario"),
            ("Dr. Mario", "Dr. Mario"),
            ("Crash Bandicoot_1.mcd", "Crash Bandicoot"),
            ("Crash Bandicoot.1.mcr", "Crash Bandicoot"),
            ("Tomb Raider 2.mcd", "Tomb Raider 2"),
            ("DOOM.pure.zip", "DOOM"),
            ("shared_card_1.mcd", "shared_card_1"),
        ] {
            assert_eq!(name_of(file), name, "{file}");
        }
    }

    #[test]
    fn only_the_exact_name_matches() {
        let mario = GameFiles::new(Path::new("/saves/snes"), "Mario");
        for rel in ["Mario.srm", "mario.SRM", "libretro.snes9x/Mario.state3"] {
            assert!(mario.matches(rel), "{rel}");
        }
        for rel in [
            "Mario Kart.srm",
            "Dr. Mario.srm",
            "libretro.snes9x/Mario Kart.state",
        ] {
            assert!(!mario.matches(rel), "{rel}");
        }
        let doctor = GameFiles::new(Path::new("/saves/nes"), "Dr");
        assert!(!doctor.matches("Dr. Mario.srm"));
        let pacman = GameFiles::new(Path::new("/saves/mame"), "pacman");
        assert!(pacman.matches("nvram/pacman/nvram"));
        assert!(!pacman.matches("nvram/mspacman/nvram"));
    }

    #[test]
    fn a_path_and_its_game_are_the_same_thing() {
        let game = GameFiles::new(Path::new("/saves/snes"), "Chrono Trigger");
        assert_eq!(game.path(), Path::new("/saves/snes/Chrono Trigger.*"));
        assert_eq!(GameFiles::of(&game.path()), Some(game.clone()));
        assert_eq!(folder_of(&game.path()), Path::new("/saves/snes"));
        assert_eq!(GameFiles::of(Path::new("/saves/snes")), None);
        assert_eq!(GameFiles::of(Path::new("/saves/snes/a.srm")), None);
        assert_eq!(GameFiles::of(Path::new("/saves/snes/.*")), None);
        assert_eq!(GameFiles::of(Path::new("Chrono Trigger.*")), None);
    }

    /// A real folder with that name is that folder.
    #[cfg(unix)]
    #[test]
    fn a_folder_really_called_that_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let odd = tmp.path().join("odd.*");
        fs::create_dir(&odd).unwrap();
        assert_eq!(GameFiles::of(&odd), None);
        assert_eq!(folder_of(&odd), odd);
    }

    #[test]
    fn a_key_is_stable_and_tells_games_apart() {
        assert_eq!(game_key("Chrono Trigger (USA)"), "chrono-trigger-usa");
        // Two names slugify would merge.
        let (red, green) = (game_key("ポケモン 赤"), game_key("ポケモン 緑"));
        assert_ne!(red, green);
        assert_ne!(red, game_key("game"));
        assert_ne!(game_key("Pokemon Red"), game_key("Pokemon Red++"));
        // macOS hands names out decomposed.
        assert_eq!(game_key("Pok\u{e9}mon"), game_key("Poke\u{301}mon"));
        let long = "The Legend of Something Really Rather Long, The - A Subtitle to Go With It";
        assert_ne!(game_key(long), game_key(&format!("{long} 2")));
        for name in ["Chrono Trigger (USA)", "ポケモン 赤", "Pokémon", long, "+"] {
            let key = game_key(name);
            assert_eq!(game_key(&key), key, "{name}");
            assert!(key.len() <= MAX_KEY_LEN + 9, "{key}");
        }
    }

    #[test]
    fn a_shared_folder_lists_its_games() {
        let tmp = tempfile::tempdir().unwrap();
        let snes = tmp.path().join("snes");
        for file in [
            "Chrono Trigger.srm",
            "Super Metroid.srm",
            "_info.txt",
            "libretro.snes9x/Chrono Trigger.state1",
            "libretro.snes9x/Only States.state.auto",
        ] {
            put(snes.join(file));
        }
        assert_eq!(
            games_in(&snes),
            ["Chrono Trigger", "Only States", "Super Metroid"]
        );
        assert_eq!(games_loose_in(&snes), ["Chrono Trigger", "Super Metroid"]);

        let chrono = GameFiles::new(&snes, "Chrono Trigger");
        assert_eq!(
            chrono.files(),
            [
                snes.join("Chrono Trigger.srm"),
                snes.join("libretro.snes9x/Chrono Trigger.state1"),
            ]
        );
        assert!(chrono.owns(&snes.join("Chrono Trigger.rtc")));
        assert!(!chrono.owns(&tmp.path().join("nes/Chrono Trigger.srm")));
    }

    /// A save of a kind not known goes with the others. Settings and notes do not, nor
    /// does anything where no file is known to be a save: that folder stays whole.
    #[test]
    fn a_save_of_an_unknown_kind_is_not_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("scummvm");
        for file in ["monkey.s00", "scummvm.ini", ".DS_Store", "README"] {
            put(saves.join(file));
        }
        assert!(games_in(&saves).is_empty());
        put(saves.join("Chrono Trigger.srm"));
        put(saves.join("Chrono Trigger.000"));
        assert_eq!(games_in(&saves), ["Chrono Trigger", "monkey"]);
        assert_eq!(GameFiles::new(&saves, "monkey").files().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let states = tmp.path().join("states");
        fs::create_dir(&states).unwrap();
        let mario = GameFiles::new(tmp.path(), "Mario");
        assert!(mario.is_empty());
        assert!(GameFiles::new(&tmp.path().join("nowhere"), "Mario").is_empty());
        fs::set_permissions(&states, fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it all the same.
        let unreadable = fs::read_dir(&states).is_err();
        let is_empty = mario.is_empty();
        fs::set_permissions(&states, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(is_empty, !unreadable);
    }

    #[test]
    fn cards_every_game_shares_name_no_game() {
        let tmp = tempfile::tempdir().unwrap();
        put(tmp.path().join("Mcd001.ps2"));
        put(tmp.path().join("Mcd002.ps2"));
        assert!(games_in(tmp.path()).is_empty());
        assert!(has_named_saves(tmp.path()));
        // Next to a game's own card they are kept too, each under its name. A card
        // can be a folder.
        put(tmp.path().join("Final Fantasy X.ps2/BASLUS-20312/save"));
        assert_eq!(
            games_in(tmp.path()),
            ["Final Fantasy X", "Mcd001", "Mcd002"]
        );
        let ffx = GameFiles::new(tmp.path(), "Final Fantasy X");
        assert_eq!(ffx.files().len(), 1);
    }

    #[test]
    fn a_title_loses_its_rom_tags() {
        assert_eq!(title_of("Chrono Trigger (USA) [!]"), "Chrono Trigger");
        assert_eq!(title_of("Super Metroid"), "Super Metroid");
        assert_eq!(title_of("(Untitled)"), "(Untitled)");
    }
}
