//! RetroBat: a Windows front end that runs every emulator with its saves in one
//! tree, `<RetroBat>\saves\<system>\...`.
//!
//! None of it is where the emulators keep their saves by themselves, so the
//! templates in [`crate::emulators`] find nothing, and nothing in the tree says
//! which emulator a folder is from either. RetroBat does: its launcher writes the
//! folder into each emulator's settings before every run, and [`EMULATOR_FOLDERS`]
//! is that list, read out of its `Generators` (github.com/RetroBat-Official/
//! emulatorlauncher, 19-12-2026).
//!
//! The saves model has no say here. To it the tree is one folder full of saves, and
//! it would track the whole of it as a single game; its walk leaves the install to
//! these rules ([`RetroBat::owns`]).

use std::path::{Component, Path, PathBuf};

use crate::detection::path_is_inside;
use crate::emulators::{self, EmulatorDef, TitleLayout};
use crate::gamefiles;
use crate::manifest::Os;

/// Where each emulator's saves are, below `saves`. A `*` is an account or a fork.
const EMULATOR_FOLDERS: &[(&str, &str)] = &[
    ("duckstation", "psx/duckstation/memcards"),
    ("pcsx2", "ps2/pcsx2/memcards"),
    ("rpcs3", "ps3/rpcs3/dev_hdd0/home/*/savedata"),
    ("shadps4", "ps4/shadps4/home/*/savedata"),
    ("vita3k", "psvita/vita3k/ux0/user/*/savedata"),
    // PPSSPP takes a memory stick folder called `psp` for its `PSP`; RetroArch's
    // core makes one of its own inside.
    ("ppsspp", "psp/SAVEDATA"),
    ("ppsspp", "psp/PSP/SAVEDATA"),
    ("dolphin", "gamecube/dolphin-emu/User/GC"),
    ("dolphin-wii", "wii/dolphin-emu/User/Wii"),
    ("cemu", "wiiu/cemu/mlc01/usr/save"),
    ("citra", "3ds/*/sdmc"),
    ("ryujinx", "switch/ryujinx/portable/bis/user/save"),
    ("flycast", "dreamcast/flycast/vmu"),
    ("xemu", "xbox"),
    ("xenia", "xbox360/xenia/content"),
];

/// The folder the yuzu line shares when the user turns that on in RetroBat.
const SHARED_SWITCH: &str = "switch/user/save";

/// Systems whose folder holds a console's disk, with installed games and updates on
/// it. Never tracked whole.
const CONSOLE_DISKS: &[&str] = &[
    "ps3", "ps4", "psvita", "gamecube", "wii", "wiiu", "3ds", "switch", "xbox", "xbox360",
];

/// A RetroBat on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetroBat {
    pub dir: PathBuf,
    /// Next to the program unless the user moved it.
    pub saves: PathBuf,
}

/// One folder of saves in a RetroBat.
#[derive(Clone)]
pub struct SaveFolder {
    pub def: &'static EmulatorDef,
    pub path: PathBuf,
    /// The system, when the folder is a console's (`snes`) and not an emulator's.
    pub system: Option<String>,
}

/// Every RetroBat here: the one it last ran from, which it writes in the registry,
/// and any sitting where people unpack programs, whatever they called the folder.
pub fn installs() -> Vec<RetroBat> {
    if Os::current() != Os::Windows {
        return Vec::new();
    }
    let mut out: Vec<RetroBat> = Vec::new();
    let beside = crate::roots::portable_install_roots(Os::Windows)
        .into_iter()
        .flat_map(|root| emulators::read_dirs(&root));
    for dir in last_run_from().into_iter().chain(beside) {
        if let Some(found) = RetroBat::at(&dir) {
            if !out.iter().any(|r| path_is_inside(&r.dir, &found.dir)) {
                out.push(found);
            }
        }
    }
    out
}

#[cfg(windows)]
fn last_run_from() -> Option<PathBuf> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("SOFTWARE\\RetroBat")
        .and_then(|key| key.get_value::<String, _>("LatestKnownInstallPath"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(not(windows))]
fn last_run_from() -> Option<PathBuf> {
    None
}

impl RetroBat {
    /// The RetroBat installed in `dir`, going by its launcher's config.
    pub fn at(dir: &Path) -> Option<Self> {
        let launcher = dir.join("emulationstation");
        let cfg = std::fs::read(launcher.join("emulatorLauncher.cfg")).ok()?;
        let saves = saves_setting(&String::from_utf8_lossy(&cfg))
            .map(|value| resolve(&launcher, &value))
            .unwrap_or_else(|| dir.join("saves"));
        saves.is_dir().then(|| RetroBat {
            dir: dir.to_path_buf(),
            saves,
        })
    }

    /// The RetroBat `path` is, or is inside the saves of.
    pub fn holding(path: &Path) -> Option<Self> {
        path.ancestors()
            .take(4)
            .find_map(RetroBat::at)
            .into_iter()
            .chain(installs())
            .find(|r| r.dir == path || path_is_inside(path, &r.saves))
    }

    /// Whether `path` is this RetroBat's, saves kept elsewhere included.
    pub fn owns(&self, path: &Path) -> bool {
        path_is_inside(path, &self.dir) || path_is_inside(path, &self.saves)
    }

    /// The folders with saves in them: each emulator's own, and each console's where
    /// the saves lie loose.
    pub fn save_folders(&self) -> Vec<SaveFolder> {
        let systems: Vec<(String, PathBuf)> = emulators::read_dirs(&self.saves)
            .into_iter()
            .filter_map(|dir| {
                let name = dir.file_name()?.to_str()?.to_lowercase();
                (!CONSOLE_DISKS.contains(&name.as_str())).then_some((name, dir))
            })
            .collect();
        let mut out: Vec<SaveFolder> = Vec::new();
        let whole = |out: &mut Vec<SaveFolder>, deep: bool| {
            for (system, dir) in &systems {
                if out.iter().any(|f| path_is_inside(&f.path, dir)) || !holds_saves(dir, deep) {
                    continue;
                }
                if let Some(def) = emulators::find("retroarch") {
                    out.push(SaveFolder {
                        def,
                        path: dir.clone(),
                        system: Some(system.clone()),
                    });
                }
            }
        };

        // A loose save makes the console's folder the one to keep: an emulator's
        // folder inside it goes along, and picking that one would leave the loose
        // saves out without a word.
        whole(&mut out, false);
        for (id, tail) in EMULATOR_FOLDERS {
            let found = emulators::expand_under(&self.saves, tail);
            add_roots(&mut out, id, found);
        }
        let programs = self.dir.join("emulators");
        let shared = self.saves.join(SHARED_SWITCH);
        if let Some(fork) = switch_forks().find(|def| programs.join(def.id).is_dir()) {
            add_roots(&mut out, fork.id, vec![shared]);
        }
        // An emulator with nothing in the tree keeps its saves beside the program:
        // the yuzu line when it does not share, and any other RetroBat has not run.
        for def in emulators::CATALOG {
            if !def.id.starts_with("retroarch") && !out.iter().any(|f| f.def.id == def.id) {
                let found = emulators::portable_saves_in(&programs, def);
                add_roots(&mut out, def.id, found);
            }
        }
        whole(&mut out, true);
        out
    }

    /// The emulators' own folders inside `dir`, a console's, with saves in them that
    /// no game's name is on: PPSSPP's `SAVEDATA` next to loose cartridge saves.
    pub fn unnamed_folders_in(&self, dir: &Path) -> Vec<SaveFolder> {
        let mut out = Vec::new();
        for (id, tail) in EMULATOR_FOLDERS {
            let mut found = emulators::expand_under(&self.saves, tail);
            found.retain(|path| path_is_inside(path, dir) && !gamefiles::has_named_saves(path));
            add_roots(&mut out, id, found);
        }
        out
    }
}

fn switch_forks() -> impl Iterator<Item = &'static EmulatorDef> {
    emulators::CATALOG
        .iter()
        .filter(|def| def.title_layout == Some(TitleLayout::SwitchNand))
}

fn add_roots(out: &mut Vec<SaveFolder>, id: &str, found: Vec<PathBuf>) {
    let Some(def) = emulators::find(id) else {
        return;
    };
    for path in found {
        if emulators::has_any_file(&path) && !out.iter().any(|f| path_is_inside(&path, &f.path)) {
            out.push(SaveFolder {
                def,
                path,
                system: None,
            });
        }
    }
}

/// Whether a console's folder has saves: loose in it, or with `deep` up to two
/// folders down, where some emulators keep theirs (`n64/sram`) and the states go
/// (`snes/libretro.snes9x`).
fn holds_saves(dir: &Path, deep: bool) -> bool {
    let is_save =
        |name: &str| gamefiles::is_cartridge_save(name) || (deep && gamefiles::is_save_file(name));
    let loose = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.file_type().is_ok_and(|t| t.is_file())
                    && is_save(&e.file_name().to_string_lossy())
            })
        })
    };
    loose(dir)
        || deep
            && emulators::read_dirs(dir)
                .iter()
                .any(|sub| loose(sub) || emulators::read_dirs(sub).iter().any(|d| loose(d)))
}

/// `saves=` out of `emulatorLauncher.cfg`.
fn saves_setting(cfg: &str) -> Option<String> {
    let value = cfg.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "saves").then(|| value.trim().trim_matches('"').to_string())
    })?;
    (!value.is_empty()).then_some(value)
}

/// A folder setting, relative to the launcher's folder unless it has a drive or a
/// share. Worked out by name: `canonicalize` would answer with a `\\?\` path.
fn resolve(launcher: &Path, value: &str) -> PathBuf {
    if value.contains(':') || value.starts_with("\\\\") {
        return PathBuf::from(value);
    }
    let mut out = launcher.to_path_buf();
    for part in Path::new(&value.replace('\\', "/")).components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => out.push(name),
            _ => {}
        }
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

    /// A RetroBat with the config it ships with.
    fn install(dir: &Path) {
        put(dir.join("emulationstation/emulatorLauncher.cfg"));
        fs::write(
            dir.join("emulationstation/emulatorLauncher.cfg"),
            "# Folders\r\nbios=.\\..\\bios\r\nsaves=.\\..\\saves\r\n",
        )
        .unwrap();
        fs::create_dir_all(dir.join("saves")).unwrap();
    }

    fn found(rb: &RetroBat) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = rb
            .save_folders()
            .into_iter()
            .map(|f| {
                let rel = f.path.strip_prefix(&rb.dir).unwrap();
                (
                    f.def.id.to_string(),
                    rel.to_string_lossy().replace('\\', "/"),
                )
            })
            .collect();
        out.sort();
        out
    }

    fn pairs(want: &[(&str, &str)]) -> Vec<(String, String)> {
        want.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn each_emulator_is_found_in_the_shared_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("My Arcade");
        install(&dir);
        let saves = dir.join("saves");
        put(saves.join("ps3/rpcs3/dev_hdd0/home/00000001/savedata/BLUS30443/A.DAT"));
        put(saves.join("ps3/rpcs3/dev_hdd0/game/BLUS30443/EBOOT.BIN"));
        put(saves.join("wiiu/cemu/mlc01/usr/save/00050000/101c9400/user/s.sav"));
        put(saves.join("ps4/shadps4/home/1000/savedata/CUSA00207/s.bin"));
        put(saves.join("snes/Chrono Trigger.srm"));
        put(saves.join("snes/libretro.snes9x/Chrono Trigger.state1"));
        put(saves.join("n64/sram/Zelda.sra"));
        // RetroBat makes these on every run, saves or not.
        fs::create_dir_all(saves.join("ps2/pcsx2/memcards")).unwrap();
        put(saves.join("megadrive/_info.txt"));

        let rb = RetroBat::at(&dir).unwrap();
        assert_eq!(rb.saves, saves);
        assert_eq!(
            found(&rb),
            pairs(&[
                ("cemu", "saves/wiiu/cemu/mlc01/usr/save"),
                ("retroarch", "saves/n64"),
                ("retroarch", "saves/snes"),
                ("rpcs3", "saves/ps3/rpcs3/dev_hdd0/home/00000001/savedata"),
                ("shadps4", "saves/ps4/shadps4/home/1000/savedata"),
            ])
        );
    }

    #[test]
    fn every_listed_emulator_is_in_the_catalogue() {
        for (id, _) in EMULATOR_FOLDERS {
            assert!(emulators::find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn a_memory_card_goes_with_the_loose_saves_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        install(tmp.path());
        let card = tmp.path().join("saves/psx/duckstation/memcards/FF7_1.mcd");
        put(card);
        let rb = RetroBat::at(tmp.path()).unwrap();
        assert_eq!(
            found(&rb),
            pairs(&[("duckstation", "saves/psx/duckstation/memcards")])
        );
        put(tmp.path().join("saves/psx/Crash.srm"));
        assert_eq!(found(&rb), pairs(&[("retroarch", "saves/psx")]));
    }

    #[test]
    fn switch_saves_are_found_shared_or_beside_the_program() {
        const GAME: &str = "0000000000000000/AB12/0100F2C0115B6000/s.sav";
        let tmp = tempfile::tempdir().unwrap();
        install(tmp.path());
        let own = tmp.path().join("emulators/eden/user/nand/user/save");
        put(own.join(GAME));
        let rb = RetroBat::at(tmp.path()).unwrap();
        assert_eq!(
            found(&rb),
            pairs(&[("eden", "emulators/eden/user/nand/user/save")])
        );
        put(rb.saves.join("switch/user/save").join(GAME));
        assert_eq!(found(&rb), pairs(&[("eden", "saves/switch/user/save")]));
    }

    #[test]
    fn a_moved_saves_folder_is_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("RetroBat");
        install(&dir);
        let moved = tmp.path().join("Saves");
        put(moved.join("gba/Emerald.srm"));
        fs::write(
            dir.join("emulationstation/emulatorLauncher.cfg"),
            "saves = \"..\\..\\Saves\"\n",
        )
        .unwrap();
        let rb = RetroBat::at(&dir).unwrap();
        assert_eq!(rb.saves, moved);
        assert!(rb.owns(&moved.join("gba")));
        assert!(rb.owns(&dir.join("roms")));
        assert!(!rb.owns(tmp.path()));
        assert_eq!(
            resolve(Path::new("/x"), "D:\\Saves"),
            PathBuf::from("D:\\Saves")
        );
    }

    #[test]
    fn a_folder_without_the_launcher_is_not_one() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("RetroBat/saves/snes")).unwrap();
        assert_eq!(RetroBat::at(&tmp.path().join("RetroBat")), None);
        assert_eq!(RetroBat::holding(tmp.path()), None);
    }
}
