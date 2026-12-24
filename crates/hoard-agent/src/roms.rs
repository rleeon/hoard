//! Where the saves of the ROMs on this machine go.
//!
//! A save another machine uploaded for one game of an emulator's shared folder
//! ([`crate::gamefiles`]) belongs here when that game is here, and otherwise it
//! would only fill the disk with saves for games nobody can play on it (issue
//! #125). The game's files do not tell: on a new machine there are none yet, and
//! that is the machine that needs the save. The ROM does, because the saves are
//! named after it.
//!
//! Only RetroArch and RetroBat are looked at, since they name the saves after the
//! ROM's file. DuckStation and PCSX2 name their cards after the disc's title or
//! serial, so those are linked by hand.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::emulators::{self, retroarch_dir, retroarch_setting};
use crate::gamefiles::GameFiles;
use crate::manifest::Os;
use crate::retrobat;

/// The save of each ROM on this machine: the slug it would be tracked under, and
/// where its files go.
pub type Homes = HashMap<String, PathBuf>;

/// Entries read below one folder of ROMs. A set of every arcade game is ~40,000.
const MAX_ENTRIES: usize = 200_000;

/// What front ends keep among the ROMs that is not one.
const NOT_ROMS: &[&str] = &[
    "txt", "xml", "cfg", "ini", "dat", "png", "jpg", "jpeg", "gif", "mp4", "pdf", "srm", "sav",
    "state", "bak", "db", "log", "nfo",
];

/// A ROM as RetroArch sees it: what it names the save after, and the folder it can
/// sort the saves by.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Rom {
    name: String,
    folder: String,
}

/// Whether `slug` is one [`homes`] can answer for, before reading any disk.
pub fn answers_for(slug: &str) -> bool {
    emulators::of_slug(slug)
        .is_some_and(|(def, title)| def.id.starts_with("retroarch") && !title.is_empty())
}

/// Reads the ROM folders and the playlists, so not on an async thread.
pub fn homes() -> Homes {
    let mut out = Homes::new();
    for install in retrobat::installs() {
        retrobat_homes(&install.dir.join("roms"), &install.saves, &mut out);
    }
    for (cfg_dir, cfg) in emulators::retroarch_configs()
        .into_iter()
        .chain(portable_retroarchs())
    {
        retroarch_homes(&cfg_dir, &cfg, &mut out);
    }
    out
}

/// RetroArch unpacked in a folder of its own, which is what its Windows installer
/// does too (`C:\RetroArch-Win64`): the config sits next to the program.
fn portable_retroarchs() -> Vec<(PathBuf, String)> {
    crate::roots::portable_install_roots(Os::current())
        .iter()
        .flat_map(|root| subfolders(root))
        .filter(|dir| {
            dir.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("retroarch"))
        })
        .filter_map(|dir| {
            let cfg = std::fs::read_to_string(dir.join("retroarch.cfg")).ok()?;
            Some((dir, cfg))
        })
        .collect()
}

/// RetroBat gives every console one folder of saves, wherever below the console's
/// ROMs the game is.
fn retrobat_homes(roms: &Path, saves: &Path, out: &mut Homes) {
    for system_dir in subfolders(roms) {
        let Some(system) = system_dir.file_name().map(|n| n.to_string_lossy()) else {
            continue;
        };
        let system = system.to_lowercase();
        for rom in roms_in(&system_dir) {
            add(out, "retroarch", Some(&system), &saves.join(&system), &rom);
        }
    }
}

fn retroarch_homes(cfg_dir: &Path, cfg: &str, out: &mut Homes) {
    let is_on = |key: &str| retroarch_setting(cfg, key) == Some("true");
    let mut roms: Option<HashSet<Rom>> = None;
    for (id, setting, default, in_content_dir, by_content, by_core) in [
        (
            "retroarch",
            "savefile_directory",
            "saves",
            "savefiles_in_content_dir",
            "sort_savefiles_by_content_enable",
            "sort_savefiles_enable",
        ),
        (
            "retroarch-states",
            "savestate_directory",
            "states",
            "savestates_in_content_dir",
            "sort_savestates_by_content_enable",
            "sort_savestates_enable",
        ),
    ] {
        if is_on(in_content_dir) {
            continue;
        }
        let named = retroarch_dir(cfg, setting, cfg_dir).unwrap_or_else(|| cfg_dir.join(default));
        // Resolved, as detection hands these folders out.
        let Ok(root) = named.canonicalize() else {
            continue;
        };
        let roms = roms.get_or_insert_with(|| {
            let mut roms = roms_in_playlists(cfg_dir, cfg);
            roms.extend(roms_beside(&named));
            roms
        });
        let cores = subfolders(&root);
        for rom in roms.iter() {
            if is_on(by_content) {
                add(out, id, Some(&rom.folder), &root.join(&rom.folder), rom);
            } else if is_on(by_core) {
                // Which core will run it is not known until it does. One that has
                // saved anything has its folder already.
                for core in &cores {
                    if let Some(name) = core.file_name().and_then(|n| n.to_str()) {
                        add(out, id, Some(name), core, rom);
                    }
                }
            } else {
                add(out, id, None, &root, rom);
            }
        }
    }
}

fn add(out: &mut Homes, id: &str, folder: Option<&str>, dir: &Path, rom: &Rom) {
    let game = GameFiles::new(dir, &rom.name);
    let Some(def) = emulators::find(id) else {
        return;
    };
    let slug = emulators::title_slug(def, &emulators::named_title_id(folder, &game));
    out.entry(slug).or_insert_with(|| game.path());
}

/// The ROMs in RetroArch's playlists that are still on disk.
fn roms_in_playlists(cfg_dir: &Path, cfg: &str) -> HashSet<Rom> {
    #[derive(Deserialize)]
    struct Playlist {
        #[serde(default)]
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(default)]
        path: String,
    }

    let playlists = retroarch_dir(cfg, "playlist_directory", cfg_dir)
        .unwrap_or_else(|| cfg_dir.join("playlists"));
    let mut out = HashSet::new();
    // The history and the favourites are playlists too, next to the config or in
    // `builtin` depending on the version.
    for dir in [playlists.join("builtin"), playlists, cfg_dir.to_path_buf()] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().is_none_or(|ext| ext != "lpl") {
                continue;
            }
            let Some(list) = std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Playlist>(&bytes).ok())
            else {
                continue;
            };
            for item in list.items {
                // A file inside an archive: `/roms/snes/set.zip#Chrono Trigger.sfc`.
                let (file, inner) = match item.path.split_once('#') {
                    Some((file, inner)) => (file, Some(inner)),
                    None => (item.path.as_str(), None),
                };
                let file = Path::new(file);
                if !file.is_file() {
                    continue;
                }
                out.extend(rom_at(file));
                out.extend(inner.and_then(|inner| rom_at(&file.with_file_name(inner))));
            }
        }
    }
    out
}

/// The ROMs next to the saves, where EmuDeck keeps them:
/// `Emulation/roms/snes` for `Emulation/saves/retroarch/saves`.
fn roms_beside(saves: &Path) -> HashSet<Rom> {
    saves
        .ancestors()
        .skip(1)
        .take(3)
        .map(|dir| dir.join("roms"))
        .find(|roms| roms.is_dir())
        .map(|roms| subfolders(&roms).iter().flat_map(|d| roms_in(d)).collect())
        .unwrap_or_default()
}

/// The folders in `dir`, links included: ROMs are often kept on another disk.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// The ROMs of one console, loose in its folder or one folder down.
fn roms_in(dir: &Path) -> Vec<Rom> {
    let mut out = Vec::new();
    let mut seen = 0usize;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((dir, level)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return out;
            }
            let path = entry.path();
            if path.is_dir() {
                if level == 0 {
                    stack.push((path, 1));
                }
                continue;
            }
            let is_rom = path.extension().is_some_and(|ext| {
                let ext = ext.to_string_lossy().to_lowercase();
                !NOT_ROMS.contains(&ext.as_str())
            });
            if is_rom {
                out.extend(rom_at(&path));
            }
        }
    }
    out
}

fn rom_at(path: &Path) -> Option<Rom> {
    Some(Rom {
        name: path.file_stem()?.to_str()?.to_string(),
        folder: path.parent()?.file_name()?.to_str()?.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn a_retrobat_rom_names_its_save() {
        let tmp = tempfile::tempdir().unwrap();
        let (roms, saves) = (tmp.path().join("roms"), tmp.path().join("saves"));
        put(roms.join("snes/Chrono Trigger (USA).sfc"), "");
        put(roms.join("snes/images/Chrono Trigger (USA)-image.png"), "");
        put(roms.join("psx/Crash Bandicoot/Crash Bandicoot.cue"), "");
        let mut homes = Homes::new();
        retrobat_homes(&roms, &saves, &mut homes);
        let mut found: Vec<_> = homes.into_iter().collect();
        found.sort();
        assert_eq!(
            found,
            [
                (
                    "emu-retroarch-psx-crash-bandicoot".to_string(),
                    saves.join("psx/Crash Bandicoot.*")
                ),
                (
                    "emu-retroarch-snes-chrono-trigger-usa".to_string(),
                    saves.join("snes/Chrono Trigger (USA).*")
                ),
            ]
        );
    }

    /// Where a save goes is up to how that RetroArch sorts them, and one that keeps
    /// them next to the ROMs has no folder to offer.
    #[test]
    fn retroarch_homes_follow_its_sorting() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let rom = base.join("games/snes/Chrono Trigger.sfc");
        put(rom.clone(), "");
        let zipped = base.join("games/gba/set.zip");
        put(zipped.clone(), "");
        let list = serde_json::json!({ "version": "1.5", "items": [
            { "path": rom },
            { "path": format!("{}#Metroid Fusion.gba", zipped.display()) },
            { "path": base.join("games/snes/Deleted.sfc") },
        ]});
        put(base.join("playlists/all.lpl"), &list.to_string());
        fs::create_dir_all(base.join("saves/Snes9x")).unwrap();
        fs::create_dir_all(base.join("states")).unwrap();

        let homes = |cfg: &str| {
            let mut out = Homes::new();
            retroarch_homes(&base, cfg, &mut out);
            out
        };

        let flat = homes("savestates_in_content_dir = \"true\"");
        assert_eq!(
            flat.get("emu-retroarch-chrono-trigger"),
            Some(&base.join("saves/Chrono Trigger.*"))
        );
        assert!(flat.contains_key("emu-retroarch-metroid-fusion"));
        assert!(!flat.contains_key("emu-retroarch-deleted"));
        assert!(!flat.keys().any(|slug| slug.contains("states")));

        let by_content = homes("sort_savefiles_by_content_enable = \"true\"");
        assert_eq!(
            by_content.get("emu-retroarch-snes-chrono-trigger"),
            Some(&base.join("saves/snes/Chrono Trigger.*"))
        );
        assert_eq!(
            by_content.get("emu-retroarch-states-chrono-trigger"),
            Some(&base.join("states/Chrono Trigger.*"))
        );

        let by_core = homes("sort_savefiles_enable = \"true\"");
        assert_eq!(
            by_core.get("emu-retroarch-snes9x-chrono-trigger"),
            Some(&base.join("saves/Snes9x/Chrono Trigger.*"))
        );
    }

    #[test]
    fn emudeck_roms_are_found_beside_the_saves() {
        let tmp = tempfile::tempdir().unwrap();
        put(
            tmp.path().join("Emulation/roms/snes/Chrono Trigger.sfc"),
            "",
        );
        let saves = tmp.path().join("Emulation/saves/retroarch/saves");
        fs::create_dir_all(&saves).unwrap();
        assert_eq!(
            roms_beside(&saves).into_iter().collect::<Vec<_>>(),
            [Rom {
                name: "Chrono Trigger".into(),
                folder: "snes".into()
            }]
        );
    }

    #[test]
    fn only_a_retroarch_game_is_looked_up() {
        assert!(answers_for("emu-retroarch-snes-chrono-trigger"));
        assert!(answers_for("emu-retroarch-states-chrono-trigger"));
        assert!(!answers_for("emu-retroarch"));
        assert!(!answers_for("emu-pcsx2-crash"));
        assert!(!answers_for("chrono-trigger"));
    }
}
