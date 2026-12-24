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

use hoard_core::ids::slugify;
use hoard_core::kernel::{fileclass, filegroup as rule};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::emulators;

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
            if self.owns(rel) {
                out.push((rel.to_string(), path.to_path_buf()));
            }
            true
        });
        out
    }

    pub fn is_empty(&self) -> bool {
        let mut found = false;
        for_each_file(&self.dir, |rel, _| {
            found = self.owns(rel);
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

/// Every file under `dir`, relative to it, `/`-separated.
pub(crate) fn relative_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for_each_file(dir, |rel, _| {
        out.push(rel.to_string());
        true
    });
    out
}

/// Walks `dir` until `on_file` says stop.
fn for_each_file(dir: &Path, mut on_file: impl FnMut(&str, &Path) -> bool) {
    let mut seen = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in read.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            seen += 1;
            if seen > MAX_FILES {
                return;
            }
            let Ok(rel) = path.strip_prefix(dir) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if ft.is_file() && !on_file(&rel, &path) {
                return;
            }
        }
    }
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

fn is_state(rel: &str) -> bool {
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
    let games = split(dir).unwrap_or_else(|| {
        // The folder over the consoles' own: each one apart, or the Tetris of two
        // consoles would be one game.
        let consoles = console_dirs(dir);
        if consoles.is_empty() {
            loose_in(dir)
        } else {
            consoles.iter().flat_map(|d| loose_in(d)).collect()
        }
    });
    if games.len() < 2 {
        return Vec::new();
    }
    games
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

/// Takes a shared folder apart: a save per game, and one per subfolder where the
/// files carry no game's name (`PSP`, `User`). `None` leaves it as the one save it
/// is: a PC game's folder, or one that does not come apart cleanly.
///
/// Every file has to end up in exactly one of the parts: in none it would stop
/// being backed up, and in two it would have two saves writing over it.
pub fn split(dir: &Path) -> Option<Vec<LooseGame>> {
    let owner = emulators::save_root_at(dir).or_else(|| emulators::save_root_at(dir.parent()?));
    let known = match owner {
        Some(def) if LOOSE_EMULATORS.contains(&def.id) => true,
        Some(_) => return None,
        None => false,
    };

    let mut root: Vec<Loose> = Vec::new();
    let mut subs: BTreeMap<String, Vec<Loose>> = BTreeMap::new();
    let mut files = 0usize;
    for_each_file(dir, |rel, path| {
        files += 1;
        let hidden = rel.split('/').any(|s| s.starts_with('.'));
        if !hidden && fileclass::classify(rel, &[]).is_backed_up() {
            let file = Loose::new(rel, path);
            match rel.split_once('/') {
                Some((sub, _)) => subs.entry(sub.to_string()).or_default().push(file),
                None => root.push(file),
            }
        }
        true
    });
    if files > MAX_FILES {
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
        } else {
            return None;
        }
    }
    names.extend(evidence(&root));
    parts.extend(games_of(dir, &root));

    // Outside an emulator's own folder the names have to say it: most of them a
    // dump's or a cartridge's, and every one a save.
    if !known {
        let sure = names.iter().filter(|(_, sure)| *sure).count();
        let games_only = root
            .iter()
            .chain(subs.values().flatten())
            .all(|f| f.save && !f.card);
        if sure < 2 || sure * 2 < names.len() || !games_only {
            return None;
        }
    }
    if parts.iter().all(|g| g.stem.is_empty()) {
        return None;
    }
    // RetroArch keeps the states in a tree of their own, so a game has a save in
    // each and needs a slug for each.
    if owner.is_some_and(|d| d.id == "retroarch-states") {
        for g in parts.iter_mut().filter(|g| !g.stem.is_empty()) {
            g.name.push_str(" (states)");
            g.slug.push_str("-states");
        }
    }
    tell_apart(&mut parts);
    parts.sort_by_key(|g| g.name.to_lowercase());
    Some(parts)
}

/// One file of a shared folder, with what its name says.
#[derive(Clone)]
struct Loose {
    stem: String,
    /// Folders between it and the shared one.
    depth: usize,
    bytes: u64,
    /// An emulator's save or state, or a `.sav`.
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
        let state = is_state(rel);
        let known = state || EMULATOR_EXTS.contains(&ext.as_str());
        Self {
            depth: rel.matches('/').count(),
            bytes: path.metadata().map(|m| m.len()).unwrap_or(0),
            save: known || ext == "sav",
            state: state && ext != "png",
            sure: ext == "srm" || (known || ext == "sav") && rule::looks_like_rom(&stem),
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
        if !fileclass::classify(rel, &[]).is_backed_up() {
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

/// A slug of its own for a ROM. `emu-` keeps the catalogue away from it: the
/// SNES's Chrono Trigger is not the one on Steam, and sharing its slug would put
/// both in one save.
fn slug_for(name: &str, system: Option<&str>) -> String {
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
    let def = emulators::save_root_above(&group.dir)
        .map(|(def, _)| def)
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

    /// The parts of `dir`, checked: every file in exactly one, a slug for each.
    fn parts_of(dir: &Path) -> Vec<LooseGame> {
        let Some(parts) = split(dir) else {
            return Vec::new();
        };
        let mut owners: BTreeMap<String, usize> = BTreeMap::new();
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
                *owners.entry(f.display().to_string()).or_default() += 1;
            }
        }
        for rel in relative_files(dir) {
            let owned = owners.get(&dir.join(&rel).display().to_string());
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
