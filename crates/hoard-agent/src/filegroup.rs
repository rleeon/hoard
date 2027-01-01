//! A save that is one game's files inside a folder it shares with others.
//!
//! Which files carry a game's name is the kernel's
//! ([`hoard_core::kernel::filegroup`]). Here is how such a save is written down,
//! and what is on disk for it.
//!
//! It is a path like any other: `saves/snes/Chrono Trigger.*`. The folder is the
//! save's identity everywhere (state, rules, watcher, conflicts), so putting the
//! name in the path keeps every one of those apart for two games of one folder
//! with no field to forget. And nothing on disk has that path, so code that knows
//! nothing of names finds no save there, where a separate field would have let it
//! take the whole folder for this game and write over the rest.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hoard_core::ids::slugify;
use hoard_core::kernel::{fileclass, filegroup as rule};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::emulators::{self, TitleLayout};
use crate::retrobat::RetroBat;

/// How the path of a group ends. No Windows file can be called this.
const SUFFIX: &str = ".*";

/// Files read in one folder at most.
const MAX_FILES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileGroup {
    /// The folder on disk, shared with other games.
    pub dir: PathBuf,
    /// The name this game's files carry here.
    pub stem: String,
}

impl FileGroup {
    /// The group `path` stands for, or `None` when it is a plain folder or file.
    pub fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let stem = name.strip_suffix(SUFFIX).filter(|s| !s.is_empty())?;
        // Off Windows a file could really be called that.
        if cfg!(not(windows)) && path.symlink_metadata().is_ok() {
            return None;
        }
        Some(Self {
            dir: path.parent()?.to_path_buf(),
            stem: stem.to_string(),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(format!("{}{SUFFIX}", self.stem))
    }

    /// Whether the file at `rel` (relative to the folder) is this game's.
    pub fn owns(&self, rel: &str) -> bool {
        rule::belongs(rel, &self.stem)
    }

    /// The game's files on disk, relative to the folder, `/`-separated.
    pub fn files(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        for_each_file(&self.dir, |rel, path| {
            if self.owns(rel) && !is_the_game(rel, path) {
                out.push((rel.to_string(), path.to_path_buf()));
            }
            true
        });
        out
    }

    pub fn is_empty(&self) -> bool {
        let mut found = false;
        for_each_file(&self.dir, |rel, path| {
            found = self.owns(rel) && !is_the_game(rel, path);
            !found
        });
        !found
    }

    /// Where a file of a version goes here. A version taken on a machine that
    /// calls the game something else lands under this machine's name; one that
    /// holds several games (an app that knew nothing of names uploaded the whole
    /// folder) gives up only this game's files.
    pub fn place(&self, rel: &str, version_stem: Option<&str>) -> Option<String> {
        let whose = version_stem.unwrap_or(&self.stem);
        rule::belongs(rel, whose).then(|| rule::renamed(rel, &self.stem))
    }
}

/// The folder on disk a save's path lives in: itself, or the shared one.
pub fn folder_of(path: &Path) -> PathBuf {
    FileGroup::of(path).map_or_else(|| path.to_path_buf(), |g| g.dir)
}

/// `path` resolved, for a group as much as for a folder or a file.
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    match FileGroup::of(path) {
        Some(g) => Ok(FileGroup {
            dir: g.dir.canonicalize()?,
            ..g
        }
        .path()),
        None => path.canonicalize(),
    }
}

/// Whether there is something of the save on disk to read or to write over.
pub fn exists(path: &Path) -> bool {
    match FileGroup::of(path) {
        Some(g) => !g.is_empty(),
        None => path.exists(),
    }
}

/// Whether there is something at `path` worth a copy before it is written over.
/// A folder that cannot be read counts: the copy then fails out loud instead of
/// being skipped without a word.
pub fn has_content(path: &Path) -> bool {
    match FileGroup::of(path) {
        Some(g) => !g.is_empty(),
        None if path.is_dir() => {
            std::fs::read_dir(path).map_or(true, |mut entries| entries.next().is_some())
        }
        None => path.is_file(),
    }
}

/// When each of `paths` was last written, `None` for one with nothing in it. The
/// folder several games share is read once for all of them.
pub(crate) fn last_writes(paths: &[&Path]) -> Vec<Option<SystemTime>> {
    let written = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let mut newest = vec![None; paths.len()];
    let mut shared: BTreeMap<PathBuf, Vec<(usize, FileGroup)>> = BTreeMap::new();
    for (i, path) in paths.iter().enumerate() {
        match FileGroup::of(path) {
            Some(g) => shared.entry(g.dir.clone()).or_default().push((i, g)),
            None if path.is_file() => newest[i] = written(path),
            None => for_each_file(path, |_, file| {
                newest[i] = newest[i].max(written(file));
                true
            }),
        }
    }
    for (dir, games) in shared {
        for_each_file(&dir, |rel, file| {
            for (i, game) in &games {
                if game.owns(rel) && !is_the_game(rel, file) {
                    newest[*i] = newest[*i].max(written(file));
                }
            }
            true
        });
    }
    newest
}

fn for_each_file(dir: &Path, on_file: impl FnMut(&str, &Path) -> bool) {
    walk_files(dir, MAX_FILES, on_file);
}

/// Walks `dir` until `on_file` says stop, or `max` files. `true` when nothing was
/// left unseen: neither stopped, nor cut, nor kept out of a folder.
fn walk_files(dir: &Path, max: usize, mut on_file: impl FnMut(&str, &Path) -> bool) -> bool {
    let mut seen = 0usize;
    let mut whole = true;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&at) else {
            whole = false;
            continue;
        };
        for entry in read {
            let Ok((entry, ft)) = entry.and_then(|e| e.file_type().map(|ft| (e, ft))) else {
                whole = false;
                continue;
            };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            seen += 1;
            if seen > max {
                return false;
            }
            let Ok(rel) = path.strip_prefix(dir) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if ft.is_file() && !on_file(&rel, &path) {
                return false;
            }
        }
    }
    whole
}

// ---- telling the games of a folder apart

/// One game found loose in a shared folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LooseGame {
    /// The title, without the dump's tags.
    pub name: String,
    /// The name its files carry.
    pub stem: String,
    /// The path to track it with.
    pub path: String,
    pub slug: String,
    pub files: usize,
    pub states: usize,
    pub bytes: u64,
}

/// Extensions only an emulator's save or state has.
const EMULATOR_EXTS: &[&str] = &[
    "srm", "rtc", "eep", "fla", "sra", "mpk", "dsv", "oops", "mcr", "mcd", "gme", "nvr", "brm",
];

/// What a console's save folder is called in RetroArch, RetroBat, Batocera and
/// the like. A `.sav` alone is any game's; inside one of these it is a ROM's.
const SYSTEM_DIRS: &[&str] = &[
    "nes",
    "fds",
    "snes",
    "sfc",
    "satellaview",
    "gb",
    "gbc",
    "gba",
    "gb2players",
    "nds",
    "n64",
    "n64dd",
    "virtualboy",
    "pokemini",
    "sg1000",
    "sg-1000",
    "mastersystem",
    "megadrive",
    "genesis",
    "gamegear",
    "sega32x",
    "segacd",
    "megacd",
    "saturn",
    "dreamcast",
    "psx",
    "psp",
    "pcengine",
    "pcenginecd",
    "tg16",
    "supergrafx",
    "pcfx",
    "ngp",
    "ngpc",
    "neogeo",
    "neogeocd",
    "wswan",
    "wonderswan",
    "wswanc",
    "wonderswancolor",
    "lynx",
    "jaguar",
    "atari2600",
    "atari5200",
    "atari7800",
    "atarist",
    "colecovision",
    "intellivision",
    "msx",
    "msx1",
    "msx2",
    "amiga500",
    "amiga1200",
    "amigacd32",
    "c64",
    "zxspectrum",
    "amstradcpc",
    "x68000",
    "x1",
    "pc88",
    "pc98",
    "3do",
    "arcade",
    "mame",
    "fbneo",
    "vectrex",
    "channelf",
    "odyssey2",
];

/// Whether the file is the game, which emulators can have right next to its save.
fn is_the_game(rel: &str, path: &Path) -> bool {
    rule::is_rom(rel) || rule::is_disc_dump(rel, path.metadata().map(|m| m.len()).unwrap_or(0))
}

pub(crate) fn is_state(rel: &str) -> bool {
    let ext = fileclass::file_type(rel);
    let digits = |prefix: &str| {
        ext.strip_prefix(prefix)
            .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
    };
    digits("state")
        || (digits("ss") || digits("ml") || digits("ds") || digits("zs")) && ext.len() > 2
        || rel.to_lowercase().contains(".state")
}

/// The games whose saves sit loose in `dir`, one per name, or nothing when the
/// folder is not an emulator's shared one: a PC game's `slot1.sav` and
/// `slot2.sav` are one game, and splitting them would be the bug.
///
/// For a folder the user pointed at, who then picks from the list. [`split`] is
/// the one that nobody looks over.
pub fn loose_games(dir: &Path) -> Vec<LooseGame> {
    let (saves, states) = saves_in(dir);
    let mut games = games_below(&saves);
    if let Some(states) = states {
        let mut apart = games_below(&states);
        for g in apart.iter_mut().filter(|g| !g.slug.ends_with("-states")) {
            mark_states(g);
        }
        games.append(&mut apart);
    }
    // One game alone says nothing of the folder, unless it is known to be where an
    // emulator keeps everybody's states: the next game goes there too.
    if games.len() < 2 && states_root(dir).is_none() {
        return Vec::new();
    }
    games
}

fn games_below(dir: &Path) -> Vec<LooseGame> {
    split(dir).unwrap_or_else(|| {
        // The folder over the consoles' own: each one apart, or the Tetris of two
        // consoles would be one game.
        let consoles = console_dirs(dir);
        if consoles.is_empty() {
            loose_in(dir)
        } else {
            consoles.iter().flat_map(|d| loose_in(d)).collect()
        }
    })
}

/// Where the saves are in a folder that holds more than saves, and the states when
/// they have a folder of their own: a RetroBat, a portable RetroArch, the one EmuDeck
/// makes. Read whole, the Tetris of two consoles would be one game, and a restore
/// would leave its files where no emulator looks.
pub(crate) fn saves_in(dir: &Path) -> (PathBuf, Option<PathBuf>) {
    if let Some(retrobat) = RetroBat::at(dir) {
        return (retrobat.saves, None);
    }
    let saves = dir.join("saves");
    let has_loose = || {
        std::fs::read_dir(dir).is_ok_and(|read| {
            read.flatten().any(|e| {
                e.file_type().is_ok_and(|t| t.is_file())
                    && is_save(&e.file_name().to_string_lossy())
            })
        })
    };
    if is_system_dir(dir) || !saves.is_dir() || has_loose() {
        return (dir.to_path_buf(), None);
    }
    let states = dir.join("states");
    (saves, states.is_dir().then_some(states))
}

/// RetroArch keeps the states in a tree of their own, so a game has a save in each
/// and needs a slug for each.
fn mark_states(game: &mut LooseGame) {
    game.name.push_str(" (states)");
    game.slug.push_str("-states");
}

// ---- taking a folder apart with nobody watching

/// Saves a machine may end up with by splitting a folder; past that it stays one
/// save. Each has a watcher of its own, and Linux gives a user 128 of those for
/// every program.
pub const MAX_SAVES: usize = 100;

/// The emulators that leave every game's save loose in one folder. In the others
/// a game is a folder, or a memory card that several games share.
const LOOSE_EMULATORS: &[&str] = &["retroarch", "retroarch-states"];

/// A memory card holds the saves of several games, whatever its file is called.
const CARD_EXTS: &[&str] = &["mcd", "mcr", "mc2", "gme", "ps2"];

/// What sync tools and file managers leave next to the saves. No game's, and a
/// folder with any of it comes apart all the same.
const LEFT_BY_TOOLS: &[&str] = &[
    ".stfolder",
    ".stversions",
    ".stignore",
    ".sync",
    ".nomedia",
    ".gitkeep",
];

fn is_left_by_tools(rel: &str) -> bool {
    let by_tool = |s: &str| LEFT_BY_TOOLS.iter().any(|t| s.starts_with(t));
    rel.split('/').any(by_tool)
}

/// Takes a shared folder apart: a save per game, and one per subfolder where the
/// files carry no game's name (`PSP`, `User`). `None` leaves it as the one save it
/// is: a PC game's folder, or one that does not come apart cleanly.
///
/// Every file has to end up in exactly one of the parts: in none it would stop
/// being backed up, and in two it would have two saves writing over it.
pub fn split(dir: &Path) -> Option<Vec<LooseGame>> {
    split_up_to(dir, MAX_FILES)
}

/// The emulator whose save folder `dir` is, or a console's folder inside it.
fn owner_of(dir: &Path) -> Option<&'static emulators::EmulatorDef> {
    emulators::save_root_at(dir).or_else(|| emulators::save_root_at(dir.parent()?))
}

/// Whether `dir` belongs to an emulator that keeps every game's save loose.
pub fn is_loose_emulators(dir: &Path) -> bool {
    owner_of(dir).is_some_and(|def| LOOSE_EMULATORS.contains(&def.id))
}

/// Whether the first level of `dir` leaves room for a shared folder. Every folder
/// a scan finds comes through [`split`], and most are a PC game's: this is what
/// keeps those from being walked whole.
fn could_be_shared(dir: &Path) -> bool {
    let Ok(read) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut loose = 0usize;
    for entry in read.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() && is_system_dir(&entry.path()) {
            return true;
        }
        loose += usize::from(ft.is_file() && is_save(&entry.file_name().to_string_lossy()));
        if loose >= 2 {
            return true;
        }
    }
    false
}

fn split_up_to(dir: &Path, max: usize) -> Option<Vec<LooseGame>> {
    if let Some(def) = states_root(dir) {
        let mut games = games_with_states(dir);
        for g in &mut games {
            g.slug = emulators::title_slug(def, &g.name);
            g.name = format!("{}: {}", def.display_name, g.name);
        }
        return (!games.is_empty()).then_some(games);
    }
    let owner = owner_of(dir);
    let known = is_loose_emulators(dir);
    if !known && (owner.is_some() || !could_be_shared(dir)) {
        return None;
    }

    let mut root: Vec<Loose> = Vec::new();
    let mut subs: BTreeMap<String, Vec<Loose>> = BTreeMap::new();
    // Where there is a file no game would back up, by subfolder: a hidden one, or
    // one that looks like a game and not a save. Only a subfolder that stays whole
    // takes it along.
    let mut unclaimed: HashSet<String> = HashSet::new();
    // Outside an emulator's own folder every file has to be a game's save, so the
    // first that is not ends the walk.
    let seen_whole = walk_files(dir, max, |rel, path| {
        if !fileclass::classify(rel, &[]).is_backed_up() || is_left_by_tools(rel) {
            return true;
        }
        if rel.split('/').any(|s| s.starts_with('.')) || is_the_game(rel, path) {
            let sub = rel.split_once('/').map_or("", |(sub, _)| sub);
            unclaimed.insert(sub.to_string());
        } else {
            let file = Loose::new(rel, path);
            if !known && (!file.save || file.card) {
                return false;
            }
            match rel.split_once('/') {
                Some((sub, _)) => subs.entry(sub.to_string()).or_default().push(file),
                None => root.push(file),
            }
        }
        true
    });
    // A game nobody saw would be in no part, and its files in no backup.
    if !seen_whole {
        return None;
    }

    let mut parts: Vec<LooseGame> = Vec::new();
    let mut names: Vec<(String, bool)> = Vec::new();
    let at_root: HashSet<String> = root.iter().map(|f| f.key()).collect();
    for (sub, inside) in &subs {
        // A game with files in the root takes its own from every subfolder, so
        // what is left to place here is the rest.
        let (own, rest): (Vec<Loose>, Vec<Loose>) = inside
            .iter()
            .cloned()
            .partition(|f| at_root.contains(&f.key()));
        if rest.is_empty() {
            root.extend(own);
            continue;
        }
        let path = dir.join(sub);
        let loose: HashSet<String> = rest
            .iter()
            .filter(|f| f.depth == 1)
            .map(|f| f.key())
            .collect();
        let is_shelf = (known || is_system_dir(&path))
            && rest.iter().any(|f| f.depth == 1 && f.save)
            && rest.iter().all(|f| loose.contains(&f.key()));
        if is_shelf {
            names.extend(evidence(&rest));
            parts.extend(games_of(&path, &rest));
            root.extend(own);
        } else if known && own.is_empty() {
            parts.push(whole_folder(owner, &path, sub, inside));
            unclaimed.remove(sub);
        } else {
            return None;
        }
    }
    if !unclaimed.is_empty() {
        return None;
    }
    names.extend(evidence(&root));
    parts.extend(games_of(dir, &root));

    // And the names have to say it: most of them a dump's or a cartridge's.
    if !known {
        let sure = names.iter().filter(|(_, sure)| *sure).count();
        if sure < 2 || sure * 2 < names.len() {
            return None;
        }
    }
    if parts.iter().all(|g| g.stem.is_empty()) {
        return None;
    }
    if owner.is_some_and(|d| d.id == "retroarch-states") {
        parts
            .iter_mut()
            .filter(|g| !g.stem.is_empty())
            .for_each(mark_states);
    }
    tell_apart(&mut parts);
    parts.sort_by_key(|g| g.name.to_lowercase());
    Some(parts)
}

/// The emulator whose states `dir` has, named after each game's id.
fn states_root(dir: &Path) -> Option<&'static emulators::EmulatorDef> {
    emulators::save_root_at(dir).filter(|d| d.title_layout == Some(TitleLayout::States))
}

/// Whether `dir` is where an emulator keeps its states and has one. The folder alone is
/// not enough, and neither is the picture of a state that is gone.
pub(crate) fn holds_states(dir: &Path) -> bool {
    states_root(dir).is_some() && games_with_states(dir).iter().any(|g| g.states > 0)
}

/// The games with a state in `dir`, each called by its id and with no slug yet. What
/// the emulator keeps there to undo a load is no game's, and is left out.
pub(crate) fn games_with_states(dir: &Path) -> Vec<LooseGame> {
    let mut found: BTreeMap<String, LooseGame> = BTreeMap::new();
    for_each_file(dir, |rel, file| {
        let (id, stem, path) = match rel.split_once('/') {
            // RPCS3 has a folder for each game.
            Some((id, name)) if name.to_lowercase().contains(".savestat") => (id, "", dir.join(id)),
            _ => {
                let Some(id) = rule::id_of_state(rel) else {
                    return true;
                };
                let group = FileGroup {
                    dir: dir.to_path_buf(),
                    stem: id.to_string(),
                };
                (id, id, group.path())
            }
        };
        let g = found.entry(id.to_lowercase()).or_insert_with(|| LooseGame {
            name: id.to_string(),
            stem: stem.to_string(),
            path: path.to_string_lossy().into_owned(),
            slug: String::new(),
            files: 0,
            states: 0,
            bytes: 0,
        });
        g.files += 1;
        g.states += usize::from(!matches!(fileclass::file_type(rel).as_str(), "jpg" | "txt"));
        g.bytes += file.metadata().map(|m| m.len()).unwrap_or(0);
        true
    });
    found.into_values().collect()
}

/// An emulator's save or state, or a `.sav`.
fn is_save(rel: &str) -> bool {
    let ext = fileclass::file_type(rel);
    is_state(rel) || ext == "sav" || EMULATOR_EXTS.contains(&ext.as_str())
}

/// One file of a shared folder, with what its name says.
#[derive(Clone)]
struct Loose {
    stem: String,
    /// Folders between it and the shared one.
    depth: usize,
    bytes: u64,
    save: bool,
    state: bool,
    /// Only a cartridge's save has this extension, or the name is a dump's.
    sure: bool,
    card: bool,
}

impl Loose {
    fn new(rel: &str, path: &Path) -> Self {
        let stem = rule::stem_of(rel).to_string();
        let ext = fileclass::file_type(rel);
        let save = is_save(rel);
        Self {
            depth: rel.matches('/').count(),
            bytes: path.metadata().map(|m| m.len()).unwrap_or(0),
            save,
            state: is_state(rel) && ext != "png",
            sure: ext == "srm" || save && rule::looks_like_rom(&stem),
            card: CARD_EXTS.contains(&ext.as_str()),
            stem,
        }
    }

    fn key(&self) -> String {
        self.stem.to_lowercase()
    }
}

/// Each name in `files`, and whether it is surely a cartridge's.
fn evidence(files: &[Loose]) -> Vec<(String, bool)> {
    let mut by: BTreeMap<String, bool> = BTreeMap::new();
    for f in files {
        *by.entry(f.key()).or_default() |= f.sure;
    }
    by.into_iter().collect()
}

fn games_of(dir: &Path, files: &[Loose]) -> Vec<LooseGame> {
    let mut by_stem: BTreeMap<String, LooseGame> = BTreeMap::new();
    for f in files {
        let g = by_stem.entry(f.key()).or_insert_with(|| LooseGame {
            name: rule::title_of(&f.stem),
            path: FileGroup {
                dir: dir.to_path_buf(),
                stem: f.stem.clone(),
            }
            .path()
            .to_string_lossy()
            .into_owned(),
            stem: f.stem.clone(),
            slug: String::new(),
            files: 0,
            states: 0,
            bytes: 0,
        });
        g.files += 1;
        g.states += usize::from(f.state);
        g.bytes += f.bytes;
    }
    let mut games: Vec<LooseGame> = by_stem.into_values().collect();
    let mut titles: BTreeMap<String, usize> = BTreeMap::new();
    for g in &games {
        *titles.entry(g.name.to_lowercase()).or_default() += 1;
    }
    let system = system_of(dir);
    for g in &mut games {
        // Two dumps of one title keep their tags, as in `loose_in`.
        if titles[&g.name.to_lowercase()] > 1 {
            g.name = g.stem.clone();
        }
        g.slug = slug_for(&g.name, system.as_deref());
    }
    games
}

/// A subfolder that stays whole, called as detection calls it on its own.
fn whole_folder(
    owner: Option<&emulators::EmulatorDef>,
    path: &Path,
    sub: &str,
    files: &[Loose],
) -> LooseGame {
    let (id, emulator) = owner.map_or(("retroarch", "RetroArch"), |d| (d.id, d.display_name));
    LooseGame {
        name: format!("{emulator}: {sub}"),
        stem: String::new(),
        path: path.to_string_lossy().into_owned(),
        slug: format!("emu-{id}-{}", slugify(sub)),
        files: files.len(),
        states: 0,
        bytes: files.iter().map(|f| f.bytes).sum(),
    }
}

/// One slug per part. Two cores can each have a Tetris, and one slug for both
/// would leave the second one out: a game is tracked once.
fn tell_apart(parts: &mut [LooseGame]) {
    let repeated = |parts: &[LooseGame]| -> HashSet<String> {
        let mut seen = HashSet::new();
        let slugs = parts.iter().map(|g| g.slug.clone());
        slugs.filter(|s| !seen.insert(s.clone())).collect()
    };
    let twice = repeated(parts);
    for g in parts.iter_mut().filter(|g| twice.contains(&g.slug)) {
        let shelf = folder_of(Path::new(&g.path));
        let shelf = shelf.file_name().and_then(|n| n.to_str()).unwrap_or("");
        g.name = format!("{} ({shelf})", g.name);
        g.slug = format!("{}-{}", g.slug, slugify(shelf));
    }
    // `Mega_Man` and `Mega Man` in one folder: only the file's name is left.
    let twice = repeated(parts);
    for g in parts.iter_mut().filter(|g| twice.contains(&g.slug)) {
        let name = if g.stem.is_empty() { &g.path } else { &g.stem };
        g.slug = with_hash(&g.slug, name);
    }
}

/// The folders right inside `dir` that are named after a console.
fn console_dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_system_dir(p) && p.is_dir())
        .collect();
    out.sort();
    out
}

fn loose_in(dir: &Path) -> Vec<LooseGame> {
    struct Found {
        stem: String,
        files: usize,
        states: usize,
        bytes: u64,
        saves: bool,
        emulated: bool,
    }
    let mut by_stem: BTreeMap<String, Found> = BTreeMap::new();
    for_each_file(dir, |rel, path| {
        if !fileclass::classify(rel, &[]).is_backed_up() || is_the_game(rel, path) {
            return true;
        }
        let stem = rule::stem_of(rel);
        let ext = fileclass::file_type(rel);
        let state = is_state(rel);
        let known = state || EMULATOR_EXTS.contains(&ext.as_str());
        let f = by_stem.entry(stem.to_lowercase()).or_insert_with(|| Found {
            stem: stem.to_string(),
            files: 0,
            states: 0,
            bytes: 0,
            saves: false,
            emulated: false,
        });
        f.files += 1;
        f.states += usize::from(state && ext != "png");
        f.bytes += path.metadata().map(|m| m.len()).unwrap_or(0);
        f.saves |= known || ext == "sav";
        f.emulated |= known || rule::looks_like_rom(stem);
        true
    });
    by_stem.retain(|_, f| f.saves);
    if !(is_system_dir(dir) || by_stem.values().any(|f| f.emulated)) {
        return Vec::new();
    }

    let mut titles: BTreeMap<String, usize> = BTreeMap::new();
    for f in by_stem.values() {
        *titles
            .entry(rule::title_of(&f.stem).to_lowercase())
            .or_default() += 1;
    }
    let system = system_of(dir);
    let mut out: Vec<LooseGame> = by_stem
        .into_values()
        .map(|f| {
            let title = rule::title_of(&f.stem);
            // Two dumps of one title here keep their tags, or they would be one
            // save fighting over two files.
            let name = if titles[&title.to_lowercase()] > 1 {
                f.stem.clone()
            } else {
                title
            };
            LooseGame {
                slug: slug_for(&name, system.as_deref()),
                name,
                path: FileGroup {
                    dir: dir.to_path_buf(),
                    stem: f.stem.clone(),
                }
                .path()
                .to_string_lossy()
                .into_owned(),
                stem: f.stem,
                files: f.files,
                states: f.states,
                bytes: f.bytes,
            }
        })
        .collect();
    out.sort_by_key(|g| g.name.to_lowercase());
    out
}

/// The console `dir` belongs to, when it is named after one.
fn system_of(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_str()?.to_lowercase();
    SYSTEM_DIRS.contains(&name.as_str()).then_some(name)
}

fn is_system_dir(dir: &Path) -> bool {
    system_of(dir).is_some()
}

/// The game in a slug filed by console: `chrono-trigger` in `emu-snes-chrono-trigger`.
/// A PS5 game's console is not a folder's name ([`crate::anyps5`]).
pub(crate) fn without_console(slug: &str) -> &str {
    let Some(rest) = slug.strip_prefix("emu-") else {
        return slug;
    };
    let after = |console: &&str| rest.strip_prefix(*console)?.strip_prefix('-');
    let titles = SYSTEM_DIRS.iter().chain(&["ps5"]).filter_map(after);
    titles.min_by_key(|title| title.len()).unwrap_or(rest)
}

/// A slug of its own for a ROM. `emu-` keeps the catalogue away from it: the
/// SNES's Chrono Trigger is not the one on Steam, and sharing its slug would put
/// both in one save.
pub(crate) fn slug_for(name: &str, system: Option<&str>) -> String {
    let mut slug = match system {
        Some(system) => format!("emu-{system}-{}", slugify(name)),
        None => format!("emu-{}", slugify(name)),
    };
    // Slugs are ASCII, so two Japanese titles would come out the same.
    if name.chars().any(|c| c.is_alphanumeric() && !c.is_ascii()) {
        slug = with_hash(&slug, name);
    }
    slug
}

fn with_hash(slug: &str, name: &str) -> String {
    let hash = Sha256::digest(name.to_lowercase().as_bytes());
    format!("{slug}-{}", hex::encode(&hash[..4]))
}

/// The emulators that could be writing in the shared folder of the group at
/// `path`: whichever saves there, or RetroArch, which is what leaves saves loose
/// most of the time. Empty when `path` is no group.
///
/// They are shared by every game of the folder, so on their own they do not say
/// which one is being played (`SaveState::shared_processes`).
pub fn players(path: &Path) -> Vec<String> {
    let Some(group) = FileGroup::of(path) else {
        return Vec::new();
    };
    let def = emulators::save_root_at(&group.dir)
        .or_else(|| emulators::save_root_above(&group.dir).map(|(def, _)| def))
        .or_else(|| emulators::find("retroarch"));
    def.map(|d| d.processes.iter().map(|p| p.to_string()).collect())
        .unwrap_or_default()
}

// ---- a game that comes from another machine

/// Whether a version is one game's files of a shared folder, and under what
/// name. The mark says so: a folder with only `save.dat` and `save.bak` in it
/// also carries a single name.
pub fn version_stem<'a>(rel_paths: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut marked = false;
    let files: Vec<&str> = rel_paths
        .into_iter()
        .filter(|p| {
            marked |= *p == mark();
            !fileclass::is_shared_mark(p)
        })
        .collect();
    if !marked {
        return None;
    }
    rule::only_stem(files.iter().copied()).map(str::to_string)
}

/// The empty file a version of a group carries. In [`fileclass::SHARED_MARK_DIR`],
/// so no restore writes it; an app that predates groups reads it as a ticked type
/// nobody has.
pub fn mark() -> String {
    format!("{}/(one-game)", fileclass::SHARED_MARK_DIR)
}

/// Extensions that are never the game itself, so they do not say its ROM is here.
fn could_be_rom(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !matches!(
        ext.as_str(),
        "" | "txt" | "xml" | "png" | "jpg" | "jpeg" | "mp4" | "pdf" | "cfg" | "ini" | "lpl" | "nfo"
    )
}

/// The folders where the ROMs of a save folder usually are: next to the saves,
/// or in the `roms` beside `saves`, by console.
fn rom_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![dir.to_path_buf()];
    let system = dir.file_name().map(|n| n.to_os_string());
    for up in dir.ancestors().skip(1).take(3) {
        for roms in ["roms", "ROMs", "Roms"] {
            let roms = up.join(roms);
            if let Some(system) = &system {
                out.push(roms.join(system));
            }
            out.push(roms);
        }
    }
    out.retain(|d| d.is_dir());
    out.dedup();
    out
}

/// The names of the games that are on this machine for the save folder `dir`:
/// the ones with a save in it already, then the ones whose ROM is found.
fn names_here(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |stem: &str| {
        if !out.iter().any(|s| rule::same_stem(s, stem)) {
            out.push(stem.to_string());
        }
    };
    for_each_file(dir, |rel, _| {
        push(rule::stem_of(rel));
        true
    });
    for roms in rom_dirs(dir) {
        let Ok(read) = std::fs::read_dir(&roms) else {
            continue;
        };
        for entry in read.flatten().take(MAX_FILES) {
            let path = entry.path();
            if !could_be_rom(&path) {
                continue;
            }
            // Only the last extension: a ROM's name is what its save will carry.
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                push(stem);
            }
        }
    }
    out
}

/// The games whose ROM is found for the save folder `dir`, saved in it or not.
pub fn games_with_rom(dir: &Path) -> Vec<LooseGame> {
    let dir = &saves_in(dir).0;
    let consoles = console_dirs(dir);
    if !consoles.is_empty() {
        return consoles.iter().flat_map(|d| games_with_rom(d)).collect();
    }
    let system = system_of(dir);
    names_here(dir)
        .into_iter()
        .map(|stem| {
            let name = rule::title_of(&stem);
            LooseGame {
                slug: slug_for(&name, system.as_deref()),
                name,
                path: FileGroup {
                    dir: dir.to_path_buf(),
                    stem: stem.clone(),
                }
                .path()
                .to_string_lossy()
                .into_owned(),
                stem,
                files: 0,
                states: 0,
                bytes: 0,
            }
        })
        .collect()
}

/// Where a game that another machine saves under `stem` belongs in `dir` here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupHome {
    pub path: String,
    /// The game was found here, by its save or by its ROM. When it was not, the
    /// path carries the other machine's name and the user has the last word.
    pub found: bool,
}

pub fn home_in(dir: &Path, stem: &str) -> GroupHome {
    // A game's id is the same on every machine, and another version of the game has
    // another: its states would not load in this one's.
    if states_root(dir).is_some() {
        let home = FileGroup {
            dir: dir.to_path_buf(),
            stem: stem.to_string(),
        };
        return GroupHome {
            path: home.path().to_string_lossy().into_owned(),
            found: true,
        };
    }
    let dir = &saves_in(dir).0;
    // Given the folder over the consoles' own, the one that has the game.
    if let Some(home) = console_dirs(dir)
        .iter()
        .map(|d| home_in(d, stem))
        .find(|h| h.found)
    {
        return home;
    }
    let names = names_here(dir);
    let title = rule::title_of(stem).to_lowercase();
    let exact = names.iter().find(|n| rule::same_stem(n, stem));
    // Another dump of the same title, when there is no doubt which.
    let same_title: Vec<&String> = names
        .iter()
        .filter(|n| rule::title_of(n).to_lowercase() == title)
        .collect();
    let here = exact.or(match same_title.as_slice() {
        [only] => Some(*only),
        _ => None,
    });
    GroupHome {
        path: FileGroup {
            dir: dir.to_path_buf(),
            stem: here.cloned().unwrap_or_else(|| stem.to_string()),
        }
        .path()
        .to_string_lossy()
        .into_owned(),
        found: here.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, files: &[&str]) {
        for f in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, f.as_bytes()).unwrap();
        }
    }

    #[test]
    fn a_file_a_group_and_a_folder_all_count_as_content() {
        let dir = tempfile::tempdir().unwrap();
        let at = |rel: &str| dir.path().join(rel);
        assert!(!has_content(&at("gone")));
        assert!(!has_content(dir.path()));
        assert!(!has_content(&at("Zelda.*")));
        std::fs::write(at("Zelda.srm"), b"x").unwrap();
        assert!(has_content(dir.path()));
        assert!(has_content(&at("Zelda.srm")));
        assert!(has_content(&at("Zelda.*")));
        assert!(!has_content(&at("Metroid.*")));
    }

    #[test]
    fn a_group_is_a_path_that_is_not_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("Chrono Trigger.*");
        let g = FileGroup::of(&path).unwrap();
        assert_eq!(
            (g.dir.as_path(), g.stem.as_str()),
            (tmp.path(), "Chrono Trigger")
        );
        assert_eq!(g.path(), path);
        assert!(g.is_empty());
        assert!(FileGroup::of(tmp.path()).is_none());
        assert!(FileGroup::of(&tmp.path().join("save.dat")).is_none());
        assert!(FileGroup::of(&tmp.path().join(".*")).is_none());
        #[cfg(unix)]
        {
            std::fs::write(&path, b"x").unwrap();
            assert!(FileGroup::of(&path).is_none());
        }
    }

    #[test]
    fn every_game_of_the_folder_gets_its_files_and_no_other() {
        let tmp = tempfile::tempdir().unwrap();
        let snes = tmp.path().join("snes");
        write(
            &snes,
            &[
                "Mario.srm",
                "Mario Kart.srm",
                "Mario Kart (Europe).srm",
                "Chrono Trigger (USA).srm",
                "libretro.snes9x/Chrono Trigger (USA).state1",
                "libretro.snes9x/Chrono Trigger (USA).state1.png",
            ],
        );
        let games = loose_games(&snes);
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Chrono Trigger",
                "Mario",
                "Mario Kart",
                "Mario Kart (Europe)"
            ]
        );
        assert_eq!((games[0].files, games[0].states), (3, 1));
        assert_eq!(games[0].slug, "emu-snes-chrono-trigger");
        let total: usize = games.iter().map(|g| g.files).sum();
        assert_eq!(total, 6);
        let mario = FileGroup::of(Path::new(&games[1].path)).unwrap();
        assert_eq!(mario.files().len(), 1);
    }

    #[test]
    fn a_pc_games_slots_are_one_game() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("SaveGames");
        write(
            &game,
            &["slot1.sav", "slot2.sav", "autosave.sav", "slot1.bak"],
        );
        assert!(loose_games(&game).is_empty());
        // The same files in a console's folder are three ROMs.
        let gba = tmp.path().join("gba");
        write(&gba, &["Metroid.sav", "Zelda.sav"]);
        assert_eq!(loose_games(&gba).len(), 2);
        // One game alone has nothing to be split from.
        let one = tmp.path().join("nes");
        write(&one, &["Metroid.srm", "Metroid.state1"]);
        assert!(loose_games(&one).is_empty());
    }

    // ---- split

    /// Every file under `dir`, relative to it, `/`-separated.
    fn relative_files(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        for_each_file(dir, |rel, _| {
            out.push(rel.to_string());
            true
        });
        out
    }

    /// The parts of `dir`, checked: every file in exactly one, a slug for each.
    fn parts_of(dir: &Path) -> Vec<LooseGame> {
        let Some(parts) = split(dir) else {
            return Vec::new();
        };
        // By path, not by text: Windows writes these with both separators.
        let mut owners: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for p in &parts {
            let path = Path::new(&p.path);
            let files = match FileGroup::of(path) {
                Some(g) => g.files().into_iter().map(|(_, f)| f).collect(),
                None => relative_files(path)
                    .into_iter()
                    .map(|r| path.join(r))
                    .collect::<Vec<_>>(),
            };
            for f in files {
                *owners.entry(f).or_default() += 1;
            }
        }
        for rel in relative_files(dir) {
            let owned = owners.get(&dir.join(&rel));
            assert_eq!(owned, Some(&1), "{rel}");
        }
        let slugs: HashSet<&str> = parts.iter().map(|p| p.slug.as_str()).collect();
        assert_eq!(slugs.len(), parts.len(), "{slugs:?}");
        parts
    }

    fn slugs_of(dir: &Path) -> Vec<String> {
        parts_of(dir).into_iter().map(|p| p.slug).collect()
    }

    #[test]
    fn retroarchs_folder_comes_apart_with_nothing_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("retroarch/saves");
        write(
            &saves,
            &[
                "Pokemon Red.srm",
                "vmu_save_A1.bin",
                "Gambatte/Pokemon Red.srm",
                "Gambatte/Tetris (World).srm",
                "Gambatte/Tetris (World).rtc",
                "FCEUmm/Tetris (USA).srm",
                "fbneo/mslug.fs",
                "fbneo/fbneo/hiscore.dat",
                "PSP/SAVEDATA/ULUS10041/DATA.BIN",
                "User/GC/USA/Card A/zelda.gci",
            ],
        );
        assert_eq!(
            slugs_of(&saves),
            [
                "emu-pokemon-red",
                "emu-retroarch-fbneo",
                "emu-retroarch-psp",
                "emu-retroarch-user",
                "emu-tetris-fceumm",
                "emu-tetris-gambatte",
                "emu-vmu-save-a1",
            ]
        );
        // The first game counts too, or its folder would be one save for good.
        let first = tmp.path().join("one/retroarch/saves");
        write(&first, &["Kirby.srm"]);
        assert_eq!(slugs_of(&first), ["emu-kirby"]);
        // Two files whose names only differ in what a slug leaves out.
        let alike = tmp.path().join("alike/retroarch/saves");
        write(&alike, &["Mega_Man.srm", "Mega Man.srm", "Mega Man!.srm"]);
        assert_eq!(slugs_of(&alike).len(), 3);
        // A game's states are another save than its cartridge.
        let states = tmp.path().join("retroarch/states");
        write(&states, &["snes/Kirby.state1", "snes/Kirby.state1.png"]);
        assert_eq!(slugs_of(&states), ["emu-snes-kirby-states"]);
    }

    #[test]
    fn a_hidden_file_that_no_part_would_back_up_keeps_the_folder_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = |name: &str, hidden: &str| {
            let saves = tmp.path().join(name).join("retroarch/saves");
            write(
                &saves,
                &["A.srm", "snes/B.srm", "PSP/SAVEDATA/X/D.BIN", hidden],
            );
            split(&saves).map(|parts| parts.len())
        };
        // Sync-tool marker files and OS/media metadata left out of backups anyway.
        for (i, rel) in [".stignore", ".stfolder/x", "snes/.nomedia", ".DS_Store"]
            .iter()
            .enumerate()
        {
            assert_eq!(folder(&format!("tool-{i}"), rel), Some(3), "{rel}");
        }
        for (i, rel) in [".odd", ".odd/A.srm", "snes/.odd"].iter().enumerate() {
            assert_eq!(folder(&format!("odd-{i}"), rel), None, "{rel}");
        }
        // In a subfolder that stays whole it goes with the rest.
        assert_eq!(folder("whole", "PSP/.odd"), Some(3));
        // The same for what looks like a game: it could be a copy someone keeps.
        assert_eq!(folder("copy", "old saves.zip"), None);
        assert_eq!(folder("eboot", "PSP/GAME/X/EBOOT.PBP"), Some(3));
    }

    #[test]
    fn a_folder_not_seen_whole_is_not_taken_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("retroarch/saves");
        write(&saves, &["A.srm", "B.srm", "snes/C.srm", "snes/D.srm"]);
        assert_eq!(split_up_to(&saves, 4).unwrap().len(), 4);
        // The game past the limit would be in no part, and no longer backed up.
        assert_eq!(split_up_to(&saves, 3), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let shut = |mode| {
                let shut = std::fs::Permissions::from_mode(mode);
                std::fs::set_permissions(saves.join("snes"), shut).unwrap();
            };
            shut(0o000);
            // Root reads it all the same.
            let refused = std::fs::read_dir(saves.join("snes")).is_err();
            let parts = split(&saves);
            shut(0o755);
            assert!(!refused || parts.is_none(), "{parts:?}");
        }
    }

    /// Names taken from real folders, each of which came apart by mistake once.
    #[test]
    fn a_pc_game_never_comes_apart() {
        let tmp = tempfile::tempdir().unwrap();
        for (i, files) in [
            &[
                "autosave 1 - mike (75DB535A-4F20).sav",
                "autosave 2 - mike (75DB535A-4F20).sav",
                "quicksave.sav",
            ][..],
            &["_autosave_0.dsv", "_autosave_1.dsv", "GSSave.dsv"],
            &["MAP_EP_1 (2026-10-15_22-08).sav", "LastSave.sav"],
            &["AutoSave[0].sav", "AutoSave[1].sav"],
            &["region/r.0.0.mcr", "region/r.0.1.mcr", "level.dat"],
            &["arcade/score1.sav", "arcade/score2.sav", "story/slot1.sav"],
            &["2026-10-04_02p.state", "2026-10-04_02n.state"],
            &["save.srm"],
        ]
        .into_iter()
        .enumerate()
        {
            let dir = tmp.path().join(format!("Game {i}/Saves"));
            write(&dir, files);
            assert_eq!(split(&dir), None, "{files:?}");
        }
    }

    #[test]
    fn an_emulator_nobody_knows_is_told_by_its_files_and_a_card_is_never_split() {
        let tmp = tempfile::tempdir().unwrap();
        let unknown = tmp.path().join("bsnes-hd/saves");
        write(
            &unknown,
            &[
                "Chrono Trigger (USA).srm",
                "EarthBound.srm",
                "Mother 3 (Japan).sav",
            ],
        );
        assert_eq!(slugs_of(&unknown).len(), 3);
        // One file that is no save, and there is no telling what the rest is.
        write(&unknown, &["profiles.db"]);
        assert_eq!(split(&unknown), None);

        for cards in ["duckstation/memcards", "PCSX2/memcards", "other/cards"] {
            let dir = tmp.path().join(cards);
            write(&dir, &["Crash (USA)_1.mcd", "Spyro (USA)_1.mcd"]);
            assert_eq!(split(&dir), None, "{cards}");
        }
    }

    #[test]
    fn the_mark_tells_a_group_from_a_folder_with_one_name() {
        let m = mark();
        assert!(version_stem(["save.dat", "save.bak"]).is_none());
        assert_eq!(
            version_stem(["CT.srm", "states/CT.state1", m.as_str()]).as_deref(),
            Some("CT")
        );
        assert!(version_stem(["CT.srm", "Other.srm", m.as_str()]).is_none());
        assert!(fileclass::is_shared_mark(&m));
    }

    #[test]
    fn a_version_lands_under_the_name_of_this_machine() {
        let g = FileGroup {
            dir: PathBuf::from("/s"),
            stem: "CT (Europe)".into(),
        };
        assert_eq!(
            g.place("st/CT (USA).state1", Some("CT (USA)")).as_deref(),
            Some("st/CT (Europe).state1")
        );
        // A version with other games in it only gives up this one's.
        assert_eq!(
            g.place("CT (Europe).srm", None).as_deref(),
            Some("CT (Europe).srm")
        );
        assert_eq!(g.place("Mario.srm", None), None);
    }

    #[test]
    fn the_rom_says_what_the_game_is_called_here() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            &[
                "roms/snes/Chrono Trigger (Europe).sfc",
                "roms/snes/Mario (Japan).sfc",
                "roms/snes/Mario (USA).sfc",
                "saves/snes/Zelda.srm",
            ],
        );
        let saves = tmp.path().join("saves/snes");
        let ct = home_in(&saves, "Chrono Trigger (USA)");
        assert!(
            ct.found && ct.path.ends_with("Chrono Trigger (Europe).*"),
            "{ct:?}"
        );
        let mario = home_in(&saves, "Mario (USA)");
        assert!(mario.found && mario.path.ends_with("Mario (USA).*"));
        // Two dumps and neither is the one: nobody guesses.
        let doubt = home_in(&saves, "Mario (Europe)");
        assert!(!doubt.found && doubt.path.ends_with("Mario (Europe).*"));
        assert!(!home_in(&saves, "Metroid").found);
    }

    /// The folder of the whole RetroBat, with the games in it.
    fn retrobat() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("RetroBat");
        write(
            &dir,
            &[
                "emulationstation/emulatorLauncher.cfg",
                "saves/gb/Tetris.srm",
                "saves/nes/Tetris.srm",
                "saves/snes/Chrono Trigger.srm",
                "saves/snes/libretro.snes9x/Chrono Trigger.state1",
                "roms/gb/Tetris.gb",
                "roms/nes/Tetris.nes",
                "roms/snes/Chrono Trigger.sfc",
                "roms/snes/Super Metroid.sfc",
            ],
        );
        (tmp, dir)
    }

    #[test]
    fn the_folder_of_the_whole_program_gives_what_its_saves_do() {
        let (_tmp, dir) = retrobat();
        let games = loose_games(&dir);
        assert_eq!(games, loose_games(&dir.join("saves")));
        let mut slugs: Vec<&str> = games.iter().map(|g| g.slug.as_str()).collect();
        slugs.sort_unstable();
        assert_eq!(
            slugs,
            ["emu-gb-tetris", "emu-nes-tetris", "emu-snes-chrono-trigger"]
        );
        for g in &games {
            let files = FileGroup::of(Path::new(&g.path)).unwrap().files();
            assert_eq!(files.len(), g.files, "{}", g.name);
            assert!(files.iter().all(|(rel, _)| !rule::is_rom(rel)));
        }

        // A save that comes from another machine lands where the emulator reads it.
        let home = home_in(&dir, "Super Metroid");
        assert!(home.found);
        assert_eq!(
            PathBuf::from(home.path),
            dir.join("saves/snes/Super Metroid.*")
        );
        assert!(games_with_rom(&dir)
            .iter()
            .any(|g| g.slug == "emu-snes-super-metroid"));
    }

    #[test]
    fn a_portable_retroarch_keeps_saves_and_states_apart() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            &[
                "saves/Tetris.srm",
                "saves/Zelda.srm",
                "states/Tetris.state",
                "states/Zelda.state",
                "thumbnails/Named_Boxarts/Tetris.png",
            ],
        );
        let games = loose_games(tmp.path());
        let slugs: Vec<&str> = games.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(
            slugs,
            [
                "emu-tetris",
                "emu-zelda",
                "emu-tetris-states",
                "emu-zelda-states"
            ]
        );
        assert!(games.iter().all(|g| g.files == 1));
    }

    /// mGBA, DeSmuME and the rest save next to the game unless told otherwise.
    #[test]
    fn a_save_next_to_its_game_goes_without_it() {
        use crate::backup::{walk_source, SourceFilter};
        let tmp = tempfile::tempdir().unwrap();
        let gba = tmp.path().join("gba");
        write(&gba, &["Kirby.gba", "Kirby.sav", "Zelda.gba", "Zelda.sav"]);
        std::fs::File::create(gba.join("Kirby.bin"))
            .and_then(|f| f.set_len(700 << 20))
            .unwrap();
        let games = loose_games(&gba);
        assert_eq!(games.len(), 2);
        assert!(games.iter().all(|g| g.files == 1 && g.bytes < 100));
        let kirby = PathBuf::from(&games[0].path);
        let filter = SourceFilter::for_slug(&games[0].slug);
        let rels: Vec<String> = walk_source(&kirby, &filter)
            .unwrap()
            .into_iter()
            .map(|f| f.relative_path)
            .collect();
        assert_eq!(rels, [mark(), "Kirby.sav".to_string()]);
        assert!(crate::agent::dir_size_bytes(&kirby) < 100);
        std::fs::remove_file(gba.join("Kirby.sav")).unwrap();
        assert!(!exists(&kirby), "the game alone is nothing to back up");
    }

    // ---- states named after a game's id

    /// A phone's PPSSPP, with two games and what it keeps to undo a load.
    fn ppsspp_states() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("PPSSPP/PSP/PPSSPP_STATE");
        write(
            &dir,
            &[
                ".nomedia",
                "load_undo.ppst",
                "ULUS10160_1.03_0.ppst",
                "ULUS10160_1.03_0.jpg",
                "ULUS10160_1.03_1.ppst",
                "ULUS10466_1.00_0.ppst",
            ],
        );
        (tmp, dir)
    }

    #[test]
    fn every_emulators_states_come_apart_by_game() {
        for (at, files, want) in [
            (
                "PCSX2/sstates",
                &[
                    "SLUS-20312 (5B2C1F4A).01.p2s",
                    "SLUS-20312 (5B2C1F4A).01.p2s.backup",
                    "SLUS-20312 (5B2C1F4A).resume.p2s",
                    "SLES-50330 (0A1B2C3D).02.p2s",
                ][..],
                &[
                    ("emu-pcsx2-sles-50330-0a1b2c3d-states", 1),
                    ("emu-pcsx2-slus-20312-5b2c1f4a-states", 3),
                ][..],
            ),
            (
                "DuckStation/savestates",
                &[
                    "SLUS-00594_1.sav",
                    "SLUS-00594_resume.sav",
                    "savestate_1.sav",
                ],
                &[
                    ("emu-duckstation-savestate-states", 1),
                    ("emu-duckstation-slus-00594-states", 2),
                ],
            ),
            (
                "dolphin-emu/StateSaves",
                &["GALE01.s01", "GALE01.s02", "RSBE01.s01", "lastState.sav"],
                &[
                    ("emu-dolphin-gale01-states", 2),
                    ("emu-dolphin-rsbe01-states", 1),
                ],
            ),
            (
                "azahar-emu/states",
                &["0004000000030800.01.cst", "0004000000055D00.01.cst"],
                &[
                    ("emu-citra-0004000000030800-states", 1),
                    ("emu-citra-0004000000055d00-states", 1),
                ],
            ),
            (
                "rpcs3/savestates",
                &[
                    "BLUS30443/BLUS30443_1_0.SAVESTAT.zst",
                    "BCUS98111/BCUS98111_1_0.SAVESTAT",
                ],
                &[
                    ("emu-rpcs3-bcus98111-states", 1),
                    ("emu-rpcs3-blus30443-states", 1),
                ],
            ),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join(at);
            write(&dir, files);
            let games = split(&dir).unwrap_or_default();
            let got: Vec<(&str, usize)> =
                games.iter().map(|g| (g.slug.as_str(), g.files)).collect();
            assert_eq!(got, want, "{at}");
            for g in &games {
                assert!(exists(Path::new(&g.path)), "{}", g.path);
            }
        }
    }

    #[test]
    fn a_games_states_are_backed_up_alone_and_with_their_pictures() {
        use crate::backup::{walk_source, SourceFilter};
        let (_tmp, dir) = ppsspp_states();
        let games = split(&dir).unwrap();
        let names: Vec<(&str, usize, usize)> = games
            .iter()
            .map(|g| (g.name.as_str(), g.files, g.states))
            .collect();
        assert_eq!(
            names,
            [
                ("PPSSPP States: ULUS10160_1.03", 3, 2),
                ("PPSSPP States: ULUS10466_1.00", 1, 1),
            ]
        );
        let vice_city = PathBuf::from(&games[0].path);
        assert_eq!(vice_city, dir.join("ULUS10160_1.03.*"));
        let mut rels: Vec<String> =
            walk_source(&vice_city, &SourceFilter::for_slug(&games[0].slug))
                .unwrap()
                .into_iter()
                .map(|f| f.relative_path)
                .collect();
        rels.sort();
        assert_eq!(
            rels,
            [
                mark().as_str(),
                "ULUS10160_1.03_0.jpg",
                "ULUS10160_1.03_0.ppst",
                "ULUS10160_1.03_1.ppst",
            ]
        );
        assert_eq!(
            version_stem(rels.iter().map(String::as_str)).as_deref(),
            Some("ULUS10160_1.03")
        );
        // Pointed at by hand it gives the same, with one game in it too.
        assert_eq!(loose_games(&dir), games);
        std::fs::remove_file(dir.join("ULUS10466_1.00_0.ppst")).unwrap();
        assert_eq!(loose_games(&dir), games[..1]);
        // PPSSPP is what writes them, and not RetroArch.
        assert!(players(&vice_city).iter().any(|p| p == "PPSSPPSDL"));
    }

    /// The machine it comes to may have no state of it yet, or one of another version
    /// of the game, which is not the same save.
    #[test]
    fn a_games_states_go_by_the_same_name_on_another_machine() {
        let (_tmp, dir) = ppsspp_states();
        for stem in ["ULES00502_1.00", "ULUS10160_1.01"] {
            let home = home_in(&dir, stem);
            assert!(home.found);
            assert_eq!(PathBuf::from(home.path), dir.join(format!("{stem}.*")));
        }
    }

    #[tokio::test]
    async fn restoring_a_games_states_leaves_the_others_alone() {
        let (tmp, dir) = ppsspp_states();
        let staging = tmp.path().join("staging");
        write(
            &staging,
            &["ULUS10160_1.03_0.ppst", "ULUS10160_1.03_4.ppst"],
        );
        std::fs::write(staging.join("ULUS10160_1.03_0.ppst"), b"further on").unwrap();
        crate::agent::restore_files_into_with(
            &dir.join("ULUS10160_1.03.*"),
            &staging,
            &[],
            Some(&tmp.path().join("conflicts")),
            &crate::backup::SourceFilter::for_slug("emu-ppsspp-ulus10160-1-03-states"),
            true,
        )
        .await
        .unwrap();
        assert_eq!(read(&dir.join("ULUS10160_1.03_0.ppst")), "further on");
        assert!(dir.join("ULUS10160_1.03_4.ppst").is_file());
        for other in ["ULUS10466_1.00_0.ppst", "load_undo.ppst"] {
            assert_eq!(read(&dir.join(other)), other);
        }
    }

    // ---- the shared folder through the engine's own steps

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap_or_default()
    }

    fn shared_folder() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let snes = tmp.path().join("snes");
        write(
            &snes,
            &[
                "Mario.srm",
                "Mario Kart.srm",
                "libretro.snes9x/Mario.state1",
                "libretro.snes9x/Mario Kart.state1",
            ],
        );
        (tmp, snes)
    }

    #[test]
    fn a_backup_carries_one_game_and_a_neighbour_does_not_change_it() {
        use crate::backup::{compute_set_signature, walk_source, SourceFilter};
        let (_tmp, snes) = shared_folder();
        let mario = snes.join("Mario.*");
        let walk = || walk_source(&mario, &SourceFilter::for_slug("emu-snes-mario")).unwrap();
        let rels: Vec<String> = walk().into_iter().map(|f| f.relative_path).collect();
        assert_eq!(
            rels,
            [
                mark(),
                "Mario.srm".to_string(),
                "libretro.snes9x/Mario.state1".to_string()
            ]
        );
        let before = compute_set_signature(&walk());
        std::fs::write(snes.join("Mario Kart.srm"), b"another lap").unwrap();
        std::fs::write(snes.join("Zelda.srm"), b"new game").unwrap();
        assert_eq!(compute_set_signature(&walk()), before);
        std::fs::write(snes.join("Mario.srm"), b"another star").unwrap();
        assert_ne!(compute_set_signature(&walk()), before);
        assert_eq!(crate::agent::dir_size_bytes(&mario), 12 + 28);
    }

    #[tokio::test]
    async fn an_automatic_restore_leaves_the_neighbours_alone() {
        let (tmp, snes) = shared_folder();
        // Uploaded by a machine where the game has another name, and with a file
        // of a neighbour that slipped in.
        let staging = tmp.path().join("staging");
        write(&staging, &["Mario (USA).srm", "st/Mario (USA).state2"]);
        let stats = crate::agent::restore_files_into_with(
            &snes.join("Mario.*"),
            &staging,
            &[],
            Some(&tmp.path().join("conflicts")),
            &crate::backup::SourceFilter::for_slug("emu-snes-mario"),
            true,
        )
        .await
        .unwrap();
        assert_eq!(read(&snes.join("st/Mario.state2")), "st/Mario (USA).state2");
        assert!(!snes.join("Mario (USA).srm").exists());
        assert_eq!(read(&snes.join("Mario Kart.srm")), "Mario Kart.srm");
        // Its own state1, which the version does not have. Not Mario Kart's.
        assert_eq!(stats.target_only, 1);

        let mixed = tmp.path().join("mixed");
        write(&mixed, &["Mario.srm"]);
        std::fs::write(mixed.join("Mario Kart.srm"), b"from an old app").unwrap();
        crate::agent::restore_files_into_with(
            &snes.join("Mario.*"),
            &mixed,
            &[],
            None,
            &crate::backup::SourceFilter::for_slug("emu-snes-mario"),
            false,
        )
        .await
        .unwrap();
        assert_eq!(read(&snes.join("Mario Kart.srm")), "Mario Kart.srm");
    }

    #[test]
    fn the_folder_over_the_consoles_keeps_each_console_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("saves");
        write(&saves, &["nes/Tetris.srm", "gb/Tetris.srm", "gb/Kirby.srm"]);
        let games = loose_games(&saves);
        let slugs: Vec<&str> = games.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(slugs, ["emu-gb-kirby", "emu-gb-tetris", "emu-nes-tetris"]);
        let home = home_in(&saves, "Kirby");
        assert!(home.found);
        assert_eq!(PathBuf::from(home.path), saves.join("gb").join("Kirby.*"));
        // One console with one game is not a shared folder.
        write(tmp.path(), &["one/nes/Tetris.srm"]);
        assert!(loose_games(&tmp.path().join("one")).is_empty());
    }
}
