//! The emulator catalogue and where its save folders live.
//!
//! An emulator reuses the host's filesystem, so the engine already knows how to
//! back one up the moment somebody points at the folder. What it cannot do on its
//! own is *find* it: there is no storefront, no `install_dir`, no manifest entry.
//! This module fills that in with a curated catalogue of native save folders and
//! typical process names, plus two probes that stretch it to where people really
//! keep things:
//!
//! 1. [`resolve_save_paths`]: the catalogue's templates expanded and filtered to
//!    what exists on this host (an ordinary install).
//! 2. [`portable_save_paths`]: the same emulator unpacked on another drive, which
//!    saves next to the executable rather than in the user folder.
//! 3. [`split_per_title`]: descending from a console's save root to EACH game's
//!    folder, when the intermediate tree carries an identifier that means nothing
//!    on the other machine.
//!
//! It lives in the agent rather than the desktop because from the drive probe
//! onwards this is detection, and detection is shared by both frontends: the "add
//! emulator" dialog and `hoard scan` ask the same thing.
//!
//! The catalogue points at native saves (memory cards, per-title folders). The
//! one exception is RetroArch's `states/`, an entry of its own: a state depends
//! on the emulator's exact version, but for RetroArch players it is half of what
//! they play with.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use hoard_core::ids::{slugify, MAX_SLUG_LEN};

use crate::gamefiles::{self, GameFiles};
use crate::manifest::Os;
use crate::pathexpand::expand_path;

/// The shape of a console's save tree, when offering the whole root is a mistake.
/// See [`split_per_title`] for the reasoning behind each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleLayout {
    /// `.../nand/user/save/<account>/<profile-uuid>/<title-id>/`, the yuzu line
    /// and its forks. The profile uuid is generated on first run, so it differs on
    /// every install.
    SwitchNand,
    /// `.../sdmc/Nintendo 3DS/<id0>/<id1>/title/<hi>/<lo>/data/`, Citra and
    /// Azahar. `id0` and `id1` derive from the emulated console's keys, so they
    /// are per-install too.
    Citra3ds,
    /// `.../Wii/title/<hi>/<lo>/data/`, Dolphin's copy of a Wii's internal memory.
    /// Nothing here is per install; the root is just the whole console (settings,
    /// Miis, tickets, the System Menu) and only a game's `data` is the player's.
    WiiNand,
    /// `.../content/<xuid>/<title-id>/00000001/`, Xenia. The xuid is the profile's
    /// and made up on each install; profile zero holds the DLC every profile shares.
    XeniaContent,
    /// `<root>/<game>.srm`: no folder per game, every game's files loose in one and
    /// named after the ROM. Each game is its files ([`crate::gamefiles`]). Unlike the
    /// shapes above, a root this one does not fit is still a save and is offered
    /// whole: a PCSX2 whose two cards every game shares.
    NamedFiles,
}

/// A catalogue entry. Kept separate from the type that goes over the wire so the
/// templates, which are cross-platform and use Ludusavi-style placeholders, live
/// here and expand into real paths at the moment of asking.
pub struct EmulatorDef {
    /// A stable id; the UI builds the game's synthetic slug as `emu-<id>`.
    pub id: &'static str,
    pub display_name: &'static str,
    /// Console or platform, shown as a subline in the picker.
    pub system: &'static str,
    /// Executable names that mark the emulator as running. The agent matches any
    /// of them (case-insensitive, exact name), so the variants for every OS and
    /// build are listed.
    pub processes: &'static [&'static str],
    /// Native save-folder templates. They are expanded with [`expand_path`] and
    /// filtered to the ones that exist; empty, or all absent, means the user picks
    /// the folder by hand, which is the norm for portable emulators that save next
    /// to the ROM.
    pub save_templates: &'static [&'static str],
    /// The per-title tree's shape, when offering the whole root breaks sync.
    pub title_layout: Option<TitleLayout>,
}

const DOLPHIN_PROCESSES: &[&str] = &["Dolphin.exe", "dolphin-emu", "dolphin-emu-qt2"];

/// The curated set. Conservative on purpose: a wrong suggested path is worse than
/// none (the user would end up backing up an empty folder), so only folders the
/// emulator uses for native saves in a default install are listed.
pub const CATALOG: &[EmulatorDef] = &[
    EmulatorDef {
        id: "pcsx2",
        display_name: "PCSX2",
        system: "PlayStation 2",
        processes: &[
            "pcsx2-qt.exe",
            "pcsx2-qtx64.exe",
            "pcsx2-qtx64-avx2.exe",
            "pcsx2.exe",
            "pcsx2",
        ],
        save_templates: &[
            "<winDocuments>/PCSX2/memcards",
            "<xdgConfig>/PCSX2/memcards",
            "<home>/.var/app/net.pcsx2.PCSX2/config/PCSX2/memcards",
        ],
        title_layout: Some(TitleLayout::NamedFiles),
    },
    EmulatorDef {
        id: "rpcs3",
        display_name: "RPCS3",
        system: "PlayStation 3",
        processes: &["rpcs3.exe", "rpcs3"],
        save_templates: &[
            "<xdgConfig>/rpcs3/dev_hdd0/home/00000001/savedata",
            "<home>/.config/rpcs3/dev_hdd0/home/00000001/savedata",
            "<home>/.var/app/net.rpcs3.RPCS3/config/rpcs3/dev_hdd0/home/00000001/savedata",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "duckstation",
        display_name: "DuckStation",
        system: "PlayStation 1",
        processes: &[
            "duckstation-qt-x64-ReleaseLTCG.exe",
            "duckstation-nogui-x64-ReleaseLTCG.exe",
            "duckstation-qt",
            "duckstation",
        ],
        // Windows moved to Local AppData; the README keeps Documents only for
        // "old installs", so it stays listed but never first: an install that
        // predates the move still has the folder, and existence filtering
        // picks whichever is real. Linux is the data dir, not config: the
        // official migration command moves the Flatpak tree *into*
        // `~/.local/share`, and the Flatpak itself has been seen under both
        // `config/` and `data/`, so both are offered and the one that exists
        // wins.
        save_templates: &[
            "<winLocalAppData>/DuckStation/memcards",
            "<winDocuments>/DuckStation/memcards",
            "<xdgData>/duckstation/memcards",
            "<home>/.var/app/org.duckstation.DuckStation/data/duckstation/memcards",
            "<home>/.var/app/org.duckstation.DuckStation/config/duckstation/memcards",
        ],
        title_layout: Some(TitleLayout::NamedFiles),
    },
    EmulatorDef {
        id: "shadps4",
        display_name: "shadPS4",
        system: "PlayStation 4",
        processes: &["shadPS4.exe", "shadps4"],
        // Saves moved from `savedata/1` into the user's own `home/<id>` folder, and
        // the emulator carries the old ones over, so the new place goes first.
        save_templates: &[
            "<winAppData>/shadPS4/home/1000/savedata",
            "<xdgData>/shadPS4/home/1000/savedata",
            "<winAppData>/shadPS4/savedata",
            "<xdgData>/shadPS4/savedata",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "vita3k",
        display_name: "Vita3K",
        system: "PlayStation Vita",
        processes: &["Vita3K.exe", "Vita3K", "vita3k"],
        save_templates: &[
            "<winAppData>/Vita3K/Vita3K/ux0/user/00/savedata",
            "<xdgConfig>/Vita3K/Vita3K/ux0/user/00/savedata",
            "<home>/.local/share/Vita3K/Vita3K/ux0/user/00/savedata",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "ppsspp",
        display_name: "PPSSPP",
        system: "PSP",
        processes: &[
            "PPSSPPWindows64.exe",
            "PPSSPPWindows.exe",
            "PPSSPPSDL",
            "ppsspp-qt",
            "ppsspp",
        ],
        save_templates: &[
            "<winDocuments>/PPSSPP/PSP/SAVEDATA",
            "<xdgConfig>/ppsspp/PSP/SAVEDATA",
            "<home>/.config/ppsspp/PSP/SAVEDATA",
            "<home>/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SAVEDATA",
        ],
        title_layout: None,
    },
    // Two entries for one emulator, on purpose. Dolphin keeps GameCube and Wii
    // saves in two folders that both exist once both consoles have been played,
    // and as a single entry the dialog offered the first one and dropped the
    // other without a word (issue #123). They also differ in shape: `GC` holds
    // memory cards, `Wii` a whole console that has to be split per game.
    EmulatorDef {
        id: "dolphin",
        display_name: "Dolphin",
        system: "GameCube",
        processes: DOLPHIN_PROCESSES,
        save_templates: &[
            "<winDocuments>/Dolphin Emulator/GC",
            "<xdgData>/dolphin-emu/GC",
            "<home>/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/GC",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "dolphin-wii",
        display_name: "Dolphin (Wii)",
        system: "Wii",
        processes: DOLPHIN_PROCESSES,
        save_templates: &[
            "<winDocuments>/Dolphin Emulator/Wii",
            "<xdgData>/dolphin-emu/Wii",
            "<home>/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Wii",
        ],
        title_layout: Some(TitleLayout::WiiNand),
    },
    EmulatorDef {
        id: "cemu",
        display_name: "Cemu",
        system: "Wii U",
        processes: &["Cemu.exe", "cemu"],
        save_templates: &[
            "<winAppData>/Cemu/mlc01/usr/save",
            "<home>/.local/share/Cemu/mlc01/usr/save",
            "<home>/.var/app/info.cemu.Cemu/data/Cemu/mlc01/usr/save",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "ryujinx",
        display_name: "Ryujinx",
        system: "Switch",
        processes: &["Ryujinx.exe", "Ryujinx.Ava.exe", "Ryujinx"],
        // `bis/user/save/<save-data-id>`: the id is assigned by the emulator
        // itself and only its internal database knows which title it belongs to,
        // so it CANNOT be split per title by looking at the folder name. The root
        // is offered, as usual.
        save_templates: &[
            "<winAppData>/Ryujinx/bis/user/save",
            "<xdgConfig>/Ryujinx/bis/user/save",
            "<home>/.local/share/Ryujinx/bis/user/save",
            "<home>/.var/app/org.ryujinx.Ryujinx/config/Ryujinx/bis/user/save",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "yuzu",
        display_name: "yuzu",
        system: "Switch",
        processes: &["yuzu.exe", "yuzu-cmd.exe", "yuzu"],
        save_templates: &[
            "<winAppData>/yuzu/nand/user/save",
            "<home>/.local/share/yuzu/nand/user/save",
            "<home>/.var/app/org.yuzu_emu.yuzu/data/yuzu/nand/user/save",
        ],
        title_layout: Some(TitleLayout::SwitchNand),
    },
    EmulatorDef {
        id: "eden",
        display_name: "Eden",
        system: "Switch",
        processes: &["eden.exe", "eden"],
        save_templates: &[
            "<winAppData>/eden/nand/user/save",
            "<home>/.local/share/eden/nand/user/save",
            "<home>/.var/app/dev.eden_emu.eden/data/eden/nand/user/save",
        ],
        title_layout: Some(TitleLayout::SwitchNand),
    },
    EmulatorDef {
        id: "suyu",
        display_name: "Suyu",
        system: "Switch",
        processes: &["suyu.exe", "suyu"],
        save_templates: &[
            "<winAppData>/suyu/nand/user/save",
            "<home>/.local/share/suyu/nand/user/save",
            "<home>/.var/app/dev.suyu_emu.suyu/data/suyu/nand/user/save",
        ],
        title_layout: Some(TitleLayout::SwitchNand),
    },
    EmulatorDef {
        id: "citron",
        display_name: "Citron",
        system: "Switch",
        processes: &["citron.exe", "citron"],
        save_templates: &[
            "<winAppData>/citron/nand/user/save",
            "<home>/.local/share/citron/nand/user/save",
            "<home>/.var/app/org.citron_emu.citron/data/citron/nand/user/save",
        ],
        title_layout: Some(TitleLayout::SwitchNand),
    },
    EmulatorDef {
        id: "sudachi",
        display_name: "Sudachi",
        system: "Switch",
        processes: &["sudachi.exe", "sudachi"],
        save_templates: &[
            "<winAppData>/sudachi/nand/user/save",
            "<home>/.local/share/sudachi/nand/user/save",
        ],
        title_layout: Some(TitleLayout::SwitchNand),
    },
    EmulatorDef {
        id: "citra",
        display_name: "Citra / Azahar",
        system: "Nintendo 3DS",
        processes: &[
            "citra-qt.exe",
            "azahar.exe",
            "lime3ds.exe",
            "citra.exe",
            "citra-qt",
            "lime3ds",
            "citra",
        ],
        save_templates: &[
            "<winAppData>/Citra/sdmc",
            "<winAppData>/Azahar/sdmc",
            "<winAppData>/Lime3DS/sdmc",
            "<xdgData>/citra-emu/sdmc",
            "<xdgData>/azahar-emu/sdmc",
            "<xdgData>/lime3ds-emu/sdmc",
            "<home>/.var/app/org.azahar_emu.Azahar/data/azahar-emu/sdmc",
        ],
        title_layout: Some(TitleLayout::Citra3ds),
    },
    EmulatorDef {
        id: "xemu",
        display_name: "xemu",
        system: "Xbox",
        processes: &["xemu.exe", "xemu"],
        save_templates: &[
            "<winAppData>/xemu/xemu/eeprom.bin",
            "<xdgData>/xemu/xemu",
            "<home>/.var/app/app.xemu.xemu/data/xemu/xemu",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "xenia",
        display_name: "Xenia",
        system: "Xbox 360",
        processes: &["xenia.exe", "xenia_canary.exe", "xenia_edge.exe"],
        save_templates: &["<winDocuments>/Xenia/content"],
        title_layout: Some(TitleLayout::XeniaContent),
    },
    EmulatorDef {
        id: "flycast",
        display_name: "Flycast",
        system: "Dreamcast",
        processes: &["flycast.exe", "flycast"],
        // No Windows template on purpose: the standalone build ships as a zip
        // with no installer and locates its own folder from the executable
        // path, so nothing ever lands in `%APPDATA%\flycast`. Offering it made
        // the dialog point at a folder that cannot exist. Windows installs are
        // found by `portable_save_paths`, which reuses the `flycast`/`data`
        // pair from the Linux template below, and that row is load-bearing for
        // Windows detection even though it never expands there.
        save_templates: &[
            "<xdgData>/flycast/data",
            "<home>/.var/app/org.flycast.Flycast/data/flycast/data",
        ],
        title_layout: None,
    },
    EmulatorDef {
        id: "retroarch",
        display_name: "RetroArch",
        system: "Multi-system",
        processes: &["retroarch.exe", "retroarch"],
        save_templates: &[
            "<winAppData>/RetroArch/saves",
            "<xdgConfig>/retroarch/saves",
            "<home>/.config/retroarch/saves",
            "<home>/.var/app/org.libretro.RetroArch/config/retroarch/saves",
            // EmuDeck: a link to the Flatpak folder above, which is where its
            // `retroarch.cfg` points the saves.
            "<home>/Emulation/saves/retroarch/saves",
        ],
        title_layout: Some(TitleLayout::NamedFiles),
    },
    // RetroArch keeps its states in a folder of their own, next to `saves/`, and
    // players want them synced as much as the saves (asked for on Discord with
    // an EmuDeck setup). A separate entry rather than more templates on the one
    // above: detection offers one folder per game, so a second folder under the
    // same id would never be tracked. A state only loads on the same core and
    // RetroArch version, which is the player's to keep in step.
    EmulatorDef {
        id: "retroarch-states",
        display_name: "RetroArch States",
        system: "Multi-system",
        processes: &["retroarch.exe", "retroarch"],
        save_templates: &[
            "<winAppData>/RetroArch/states",
            "<xdgConfig>/retroarch/states",
            "<home>/.config/retroarch/states",
            "<home>/.var/app/org.libretro.RetroArch/config/retroarch/states",
            "<home>/Emulation/saves/retroarch/states",
        ],
        title_layout: Some(TitleLayout::NamedFiles),
    },
    EmulatorDef {
        id: "mgba",
        display_name: "mGBA",
        system: "Game Boy Advance",
        // It saves next to the ROM by default, so there is no reliable template.
        processes: &["mGBA.exe", "mgba-qt", "mgba"],
        save_templates: &[],
        title_layout: None,
    },
    EmulatorDef {
        id: "melonds",
        display_name: "melonDS",
        system: "Nintendo DS",
        processes: &["melonDS.exe", "melonDS", "melonds"],
        save_templates: &[],
        title_layout: None,
    },
    EmulatorDef {
        id: "project64",
        display_name: "Project64",
        system: "Nintendo 64",
        processes: &["Project64.exe"],
        // Project64 is portable by design: the manual puts auto saves in the
        // `Save` subfolder of the program folder, and nothing is written to
        // `%APPDATA%`. The template is kept anyway because it is the only
        // source of the `Project64`/`Save` pair that `portable_save_paths`
        // reanchors onto a real install; delete it and Windows detection goes
        // to zero. What is still wrong is the fallback: with no folder found,
        // `resolve_save_paths` offers this path, which will never exist. That
        // needs the entry to be able to say "portable only", not a different
        // template.
        save_templates: &["<winAppData>/Project64/Save"],
        title_layout: None,
    },
];

/// Looks up a catalogue entry by its id.
pub fn find(id: &str) -> Option<&'static EmulatorDef> {
    CATALOG.iter().find(|d| d.id == id)
}

/// The emulator a running executable belongs to, by the exact names in
/// [`EmulatorDef::processes`], ignoring case.
pub fn by_process(name: &str) -> Option<&'static EmulatorDef> {
    let name = name.trim();
    CATALOG
        .iter()
        .find(|d| d.processes.iter().any(|p| p.eq_ignore_ascii_case(name)))
}

/// Where saves sit under an emulator's (or a launcher's) own folder when it runs
/// portable, which no template spells out: RPCS3's `dev_hdd0`, shadPS4's
/// `user/`, PrismLauncher and MultiMC instances.
const PORTABLE_SAVE_LAYOUTS: &[&str] = &[
    "dev_hdd0/home/*/savedata",
    "user/savedata",
    "instances/*/minecraft/saves",
    "instances/*/.minecraft/saves",
];

/// The save folders of any known emulator found under `dir`, for someone about
/// to track the emulator's whole folder (binaries, shader caches and all, as
/// RPCS3 and shadPS4 reached the cloud). Each template's tail is tried from
/// every depth it could start at inside `dir`, plus [`PORTABLE_SAVE_LAYOUTS`].
pub fn save_roots_below(dir: &Path) -> Vec<PathBuf> {
    let mut tails: Vec<String> = PORTABLE_SAVE_LAYOUTS
        .iter()
        .map(|t| t.to_string())
        .collect();
    for def in CATALOG {
        for tail in def.save_templates.iter().filter_map(|t| template_tail(t)) {
            let parts: Vec<&str> = tail.split('/').filter(|p| !p.is_empty()).collect();
            // Two segments at least: `saves` alone would match half the disk.
            for start in 0..parts.len().saturating_sub(1) {
                tails.push(parts[start..].join("/"));
            }
        }
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for tail in tails {
        for hit in expand_under(dir, &tail) {
            if hit != dir && !out.contains(&hit) {
                out.push(hit);
            }
        }
    }
    if let Some(retrobat) = crate::retrobat::RetroBat::holding(dir) {
        for found in retrobat.save_folders() {
            if found.path.starts_with(dir) && found.path != dir && !out.contains(&found.path) {
                out.push(found.path);
            }
        }
    }
    out.sort();
    out
}

/// `tail`'s folders under `dir`, where a `*` segment is any subfolder. Bounded
/// fan-out: this runs while the user waits on a dialog.
pub(crate) fn expand_under(dir: &Path, tail: &str) -> Vec<PathBuf> {
    let mut current = vec![dir.to_path_buf()];
    for seg in tail.split('/').filter(|s| !s.is_empty()) {
        let mut next = Vec::new();
        for base in &current {
            if seg.contains('*') {
                let Ok(read) = std::fs::read_dir(base) else {
                    continue;
                };
                for entry in read.flatten().take(64) {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if entry.path().is_dir()
                        && hoard_core::kernel::fileclass::glob_match(&seg.to_lowercase(), &name)
                    {
                        next.push(entry.path());
                    }
                }
            } else if base.join(seg).is_dir() {
                next.push(base.join(seg));
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
}

/// Save folders an emulator's own configuration names, with the emulator's id.
///
/// Only RetroArch so far: its `savefile_directory` and `savestate_directory`
/// can point anywhere, and the templates only know the defaults. EmuDeck is the common case: it points the
/// Flatpak's config at `~/Emulation/saves/retroarch/saves`. Only the folders
/// that exist come back, resolved through links.
pub fn configured_save_dirs() -> Vec<(&'static str, PathBuf)> {
    let mut out: Vec<(&'static str, PathBuf)> = Vec::new();
    for (cfg_dir, text) in retroarch_configs() {
        for (id, key) in [
            ("retroarch", "savefile_directory"),
            ("retroarch-states", "savestate_directory"),
        ] {
            let Some(dir) = retroarch_dir(&text, key, &cfg_dir) else {
                continue;
            };
            let Ok(real) = dir.canonicalize() else {
                continue;
            };
            if real.is_dir() && !out.iter().any(|(_, p)| p == &real) {
                out.push((id, real));
            }
        }
    }
    out
}

/// Every `retroarch.cfg` in its usual places, with the folder it is in.
pub(crate) fn retroarch_configs() -> Vec<(PathBuf, String)> {
    RETROARCH_CONFIGS
        .iter()
        .flat_map(|tmpl| expand_path(tmpl, Os::current()))
        .filter_map(|cfg| {
            let text = std::fs::read_to_string(&cfg).ok()?;
            Some((cfg.parent()?.to_path_buf(), text))
        })
        .collect()
}

/// Where RetroArch's config file lives on each platform: the native build, the
/// Flatpak, and the Windows and macOS installers.
const RETROARCH_CONFIGS: &[&str] = &[
    "<xdgConfig>/retroarch/retroarch.cfg",
    "<home>/.var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg",
    "<winAppData>/RetroArch/retroarch.cfg",
    "<home>/Library/Application Support/RetroArch/config/retroarch.cfg",
];

/// One setting out of a `retroarch.cfg`.
pub(crate) fn retroarch_setting<'c>(cfg: &'c str, wanted: &str) -> Option<&'c str> {
    cfg.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == wanted).then(|| value.trim().trim_matches('"'))
    })
}

/// A folder setting (`savefile_directory`, `savestate_directory`) out of a
/// `retroarch.cfg`. `default` (or nothing) means RetroArch's own folder, which
/// the templates already cover. A leading `~` is the home folder and a leading
/// `:` the application folder, which for the portable builds that use it is
/// where the config sits.
pub(crate) fn retroarch_dir(cfg: &str, wanted: &str, cfg_dir: &Path) -> Option<PathBuf> {
    let value = retroarch_setting(cfg, wanted)?;
    if value.is_empty() || value == "default" {
        return None;
    }
    if let Some(rest) = value.strip_prefix('~') {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        return Some(PathBuf::from(home).join(rest.trim_start_matches(['/', '\\'])));
    }
    if let Some(rest) = value.strip_prefix(':') {
        return Some(cfg_dir.join(rest.trim_start_matches(['/', '\\'])));
    }
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

/// Expands an entry's templates against this OS and keeps the folders that exist,
/// deduplicated and in order. If none exists but some template expands to a
/// concrete path, it returns that single best guess so the dialog has something to
/// show (the user can correct it before adding).
pub fn resolve_save_paths(def: &EmulatorDef) -> Vec<String> {
    let os = Os::current();
    let mut existing: Vec<String> = Vec::new();
    let mut first_guess: Option<String> = None;
    for tmpl in def.save_templates {
        for path in expand_path(tmpl, os) {
            let s = path.to_string_lossy().into_owned();
            if first_guess.is_none() {
                first_guess = Some(s.clone());
            }
            if path.is_dir() && !existing.contains(&s) {
                existing.push(s);
            }
        }
    }
    if existing.is_empty() {
        first_guess.into_iter().collect()
    } else {
        existing
    }
}

// ─── Instalaciones portables ────────────────────────────────────────────────

/// Folders where a portable install keeps what an installed one would put in the
/// user folder. `""` is the install's own root.
const PORTABLE_USER_DIRS: &[&str] = &["", "user"];

/// Splits a template anchored in the user folder into (the app's folder, the tail
/// below it). Returns `None` for templates with no tail, where the app's folder IS
/// the save folder and there is nothing to re-anchor, and for those that do not
/// come off a re-anchorable root (Documents, Saved Games, a wrapper root).
fn app_dir_and_tail(template: &str) -> Option<(&str, &str)> {
    // Only the "application" roots: a Documents template has no portable
    // equivalent, and `<home>` is too wide to infer anything from.
    const REANCHORABLE: &[&str] = &["<winAppData>/", "<xdgData>/", "<xdgConfig>/"];
    let rest = REANCHORABLE.iter().find_map(|p| template.strip_prefix(p))?;
    let (app_dir, tail) = rest.split_once('/')?;
    if app_dir.is_empty() || tail.is_empty() {
        return None;
    }
    Some((app_dir, tail))
}

/// Does this directory's name plausibly name an install of `app_dir`? An exact
/// match, or the name with a suffix: builds that get unpacked arrive as
/// `RetroArch-Win64` or `Azahar-2120` far more often than under the bare name.
fn looks_like_install_of(dir_name: &str, app_dir: &str) -> bool {
    let d = dir_name.to_lowercase();
    let a = app_dir.to_lowercase();
    if d == a {
        return true;
    }
    let Some(rest) = d.strip_prefix(&a) else {
        return false;
    };
    // Demand a separator after the name so "eden" does not match "edenring".
    matches!(
        rest.as_bytes().first(),
        Some(b'-' | b'_' | b' ' | b'.' | b'0'..=b'9')
    )
}

/// This emulator's save folders when it has been unpacked somewhere rather than
/// installed.
///
/// The catalogue locates each emulator by its per-user data folder
/// (`%APPDATA%\RetroArch` and friends), which is where an installer leaves it, and
/// that is on C: wherever the executable lives. Except that a great many people do
/// not install: RetroArch, the Citra line and the yuzu line all ship as a folder
/// you unpack wherever you like, and in that mode they keep their data next to the
/// executable. Somebody with their emulators in `D:\Emulators` has no
/// `%APPDATA%\RetroArch` at all, the scan looks in the one place they are not, and
/// the app looks broken for exactly the audience with the most emulators.
///
/// A portable install's internal layout is the same as the data folder's, only
/// hanging off somewhere else: either directly under the root (RetroArch's
/// `saves/`) or under a `user/` next to the executable (the Citra and yuzu lines).
/// So each template's tail is reused, and to accept a candidate both things are
/// demanded: that the folder be named after the emulator, and that the tail really
/// exist. The tail alone proves nothing, since there are plenty of game folders
/// with something called `saves` inside.
///
/// Bounded on purpose: one listing per drive plus one per collection folder, with
/// nothing walked. A full sweep of a games disk would read tens of thousands of
/// directories to find a handful of hits.
pub fn portable_save_paths(def: &EmulatorDef) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in crate::roots::portable_install_roots(Os::current()) {
        for found in portable_saves_in(&root, def) {
            if !out.contains(&found) {
                out.push(found);
            }
        }
    }
    out
}

/// [`portable_save_paths`] for the programs unpacked side by side in one folder.
pub(crate) fn portable_saves_in(root: &Path, def: &EmulatorDef) -> Vec<PathBuf> {
    let tails: Vec<(&str, &str)> = def
        .save_templates
        .iter()
        .filter_map(|t| app_dir_and_tail(t))
        .collect();
    let mut out = Vec::new();
    if tails.is_empty() {
        return out;
    }
    let mut seen = HashSet::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let dir = entry.path();
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        for (app_dir, tail) in &tails {
            if !looks_like_install_of(name, app_dir) {
                continue;
            }
            for user_dir in PORTABLE_USER_DIRS {
                let candidate = if user_dir.is_empty() {
                    dir.join(tail)
                } else {
                    dir.join(user_dir).join(tail)
                };
                if candidate.is_dir() && seen.insert(candidate.clone()) {
                    out.push(candidate);
                }
            }
        }
    }
    out
}

// ---- splitting per title

/// One game's save folder inside a console's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleSave {
    /// The title's identifier exactly as the folder names it (16 hex on Switch,
    /// `<hi>/<lo>` on 3DS). It is the only thing both installs call the same. For a
    /// game known by the name of its files, the end of its slug.
    pub title_id: String,
    pub path: PathBuf,
    /// The game's name, when the emulator's files give one away.
    pub name: Option<String>,
}

/// Is this name a Switch title id? Sixteen hexadecimal digits. Matching by shape
/// avoids offering as games the backups and working directories the emulator
/// leaves alongside.
fn is_switch_title_id(name: &str) -> bool {
    name.len() == 16 && name.chars().all(|c| c.is_ascii_hexdigit())
}

/// Does this folder hold anything? The emulator creates one for every title ever
/// launched, even when nothing was ever saved.
pub(crate) fn has_any_file(dir: &Path) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    let mut budget = 64; // suficiente para decidir; no es un recorrido completo
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            budget -= 1;
            if budget < 0 {
                return false;
            }
            match entry.file_type() {
                Ok(t) if t.is_file() => return true,
                Ok(t) if t.is_dir() => stack.push(entry.path()),
                _ => {}
            }
        }
    }
    false
}

/// Descends from a console's save root to each game's folder.
///
/// Offering the whole root as a single save folder puts an identifier that is
/// generated per install inside the synced tree: the profile uuid in the yuzu
/// line, the `id0`/`id1` pair derived from console keys in Citra. The copy that
/// reaches the other machine then hangs off a profile its emulator has never seen,
/// and the emulator reports a save with no associated profile. Nothing in that
/// message points at syncing, which is why it reads as the emulator being broken
/// or misconfigured.
///
/// The title's folder is the part both installs do agree on, so that is what gets
/// offered, one per game.
///
/// The fallback is the important part. Forks and versions vary, and a layout guess
/// that misses leaves the user with no detection at all, which is worse than the
/// identifier problem. So a shape that is not recognised falls back to offering
/// the root as-is, and only a tree that fits completely gets split per title.
pub fn split_per_title(root: &Path, layout: TitleLayout) -> Vec<TitleSave> {
    match layout {
        TitleLayout::SwitchNand => split_switch_nand(root),
        TitleLayout::Citra3ds => split_citra_sdmc(root),
        TitleLayout::WiiNand => split_wii_nand(root),
        TitleLayout::XeniaContent => split_xenia_content(root),
        TitleLayout::NamedFiles => split_named_files(root),
    }
}

/// The games of a folder where they lie loose, each one its files.
///
/// RetroArch can also sort them into a folder per core or per console. Then each
/// of those is the shared folder, and its name goes into the id: the same game can
/// be in two of them. A folder in there with no file named after a game (the PSP
/// core's `PSP/SAVEDATA`) is a title of its own, whole.
fn split_named_files(root: &Path) -> Vec<TitleSave> {
    let loose = gamefiles::games_loose_in(root);
    let mut out: Vec<TitleSave> = loose
        .iter()
        .map(|name| named_title(root, None, name, &loose))
        .collect();
    let here: HashSet<String> = loose.iter().map(|n| gamefiles::game_key(n)).collect();
    for dir in read_dirs(root) {
        let Some(folder) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if gamefiles::is_save_file(folder) {
            continue;
        }
        if gamefiles::has_named_saves(&dir) {
            let names = system_titles(&dir, folder);
            // One already found above takes its files in here along.
            out.extend(
                names.into_iter().filter(|t| {
                    GameFiles::of(&t.path).is_none_or(|game| !here.contains(game.key()))
                }),
            );
        } else if has_any_file(&dir) {
            out.push(TitleSave {
                title_id: folder.to_string(),
                path: dir.clone(),
                name: None,
            });
        }
    }
    // Folders alone are what the root looks like with nothing to tell apart in it.
    if out.iter().all(|t| t.name.is_none()) {
        return Vec::new();
    }
    out
}

/// The games in the folder a console (or a core) has to itself, `saves/snes`.
pub(crate) fn system_titles(dir: &Path, system: &str) -> Vec<TitleSave> {
    let names = gamefiles::games_in(dir);
    if names.is_empty() {
        return vec![TitleSave {
            title_id: system.to_string(),
            path: dir.to_path_buf(),
            name: None,
        }];
    }
    names
        .iter()
        .map(|name| named_title(dir, Some(system), name, &names))
        .collect()
}

/// `beside` is every name in the folder: two versions of a ROM keep the tags that
/// tell them apart.
fn named_title(dir: &Path, system: Option<&str>, name: &str, beside: &[String]) -> TitleSave {
    let game = GameFiles::new(dir, name);
    let short = gamefiles::title_of(name);
    let alone = beside
        .iter()
        .filter(|other| gamefiles::title_of(other).eq_ignore_ascii_case(short))
        .count()
        == 1;
    let shown = if alone { short } else { name };
    TitleSave {
        title_id: named_title_id(system, &game),
        path: game.path(),
        name: Some(match system {
            Some(system) => format!("{shown} ({})", system_name(system)),
            None => shown.to_string(),
        }),
    }
}

/// The end of the slug of a game known by its files, in the folder of `system` or
/// loose in the emulator's own.
pub(crate) fn named_title_id(system: Option<&str>, game: &GameFiles) -> String {
    match system {
        Some(system) => format!("{}-{}", gamefiles::folder_key(system), game.key()),
        None => game.key().to_string(),
    }
}

/// The slug one of `def`'s titles is tracked under.
pub fn title_slug(def: &EmulatorDef, title_id: &str) -> String {
    let start = format!("emu-{}-", def.id);
    let title = gamefiles::shortened(&slugify(title_id), MAX_SLUG_LEN - start.len());
    format!("{start}{title}")
}

/// The saves that take the game at `path` in along with others, by slug, and the
/// folder of each: its console's kept whole (`emu-retroarch-snes`), and the whole
/// emulator (`emu-retroarch`). It is how they were all kept before each game had a
/// save of its own. Empty for a save that is a folder already.
pub fn whole_folders_of(slug: &str, path: &Path) -> Vec<(String, PathBuf)> {
    let (Some(game), Some((def, title))) = (GameFiles::of(path), of_slug(slug)) else {
        return Vec::new();
    };
    let emulator = format!("emu-{}", def.id);
    if title == game.key() {
        return vec![(emulator, game.folder)];
    }
    let mut out = Vec::new();
    if let Some(system) = game.folder.file_name().and_then(|n| n.to_str()) {
        out.push((title_slug(def, system), game.folder.clone()));
    }
    if let Some(root) = game.folder.parent() {
        out.push((emulator, root.to_path_buf()));
    }
    out
}

/// What people call the consoles whose saves have a folder each, by the name
/// EmulationStation's front ends (RetroBat, EmuDeck, RetroDECK) give it. RetroArch
/// goes by the ROM's folder, which is the same one.
const SYSTEMS: &[(&str, &str)] = &[
    ("3do", "3DO"),
    ("amiga", "Amiga"),
    ("amiga1200", "Amiga 1200"),
    ("amiga500", "Amiga 500"),
    ("amigacd32", "Amiga CD32"),
    ("amstradcpc", "Amstrad CPC"),
    ("arcade", "Arcade"),
    ("atari2600", "Atari 2600"),
    ("atari5200", "Atari 5200"),
    ("atari7800", "Atari 7800"),
    ("atarilynx", "Atari Lynx"),
    ("atarist", "Atari ST"),
    ("c64", "Commodore 64"),
    ("colecovision", "ColecoVision"),
    ("cps1", "CPS-1"),
    ("cps2", "CPS-2"),
    ("cps3", "CPS-3"),
    ("dos", "DOS"),
    ("dreamcast", "Dreamcast"),
    ("famicom", "Famicom"),
    ("fbneo", "FinalBurn Neo"),
    ("fds", "Famicom Disk System"),
    ("gamegear", "Game Gear"),
    ("gb", "Game Boy"),
    ("gba", "GBA"),
    ("gbc", "Game Boy Color"),
    ("genesis", "Genesis"),
    ("intellivision", "Intellivision"),
    ("jaguar", "Atari Jaguar"),
    ("lynx", "Atari Lynx"),
    ("mame", "MAME"),
    ("mastersystem", "Master System"),
    ("megacd", "Mega-CD"),
    ("megadrive", "Mega Drive"),
    ("msx", "MSX"),
    ("msx1", "MSX"),
    ("msx2", "MSX2"),
    ("n64", "Nintendo 64"),
    ("n64dd", "Nintendo 64DD"),
    ("naomi", "NAOMI"),
    ("nds", "Nintendo DS"),
    ("neogeo", "Neo Geo"),
    ("neogeocd", "Neo Geo CD"),
    ("nes", "NES"),
    ("ngp", "Neo Geo Pocket"),
    ("ngpc", "Neo Geo Pocket Color"),
    ("pc98", "PC-98"),
    ("pcengine", "PC Engine"),
    ("pcenginecd", "PC Engine CD"),
    ("pcfx", "PC-FX"),
    ("pokemini", "Pokémon Mini"),
    ("ps2", "PlayStation 2"),
    ("psp", "PSP"),
    ("psx", "PlayStation"),
    ("satellaview", "Satellaview"),
    ("saturn", "Saturn"),
    ("sega32x", "Sega 32X"),
    ("segacd", "Sega CD"),
    ("sfc", "Super Famicom"),
    ("sg-1000", "SG-1000"),
    ("sgb", "Super Game Boy"),
    ("snes", "SNES"),
    ("supergrafx", "SuperGrafx"),
    ("tg16", "TurboGrafx-16"),
    ("tg-cd", "TurboGrafx-CD"),
    ("vectrex", "Vectrex"),
    ("virtualboy", "Virtual Boy"),
    ("wonderswan", "WonderSwan"),
    ("wonderswancolor", "WonderSwan Color"),
    ("wswan", "WonderSwan"),
    ("wswanc", "WonderSwan Color"),
    ("x68000", "X68000"),
    ("zxspectrum", "ZX Spectrum"),
];

/// `SNES` for `snes`; a folder that is no console's (a core's) keeps its name.
pub(crate) fn system_name(folder: &str) -> &str {
    SYSTEMS
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(folder))
        .map_or(folder, |(_, name)| name)
}

/// The console at the start of a title, `snes` in `snes-chrono-trigger`, and the
/// game after it.
pub(crate) fn split_system(title: &str) -> Option<(&'static str, &str)> {
    SYSTEMS
        .iter()
        .filter_map(|(id, _)| Some((*id, title.strip_prefix(id)?.strip_prefix('-')?)))
        .filter(|(_, game)| !game.is_empty())
        .max_by_key(|(id, _)| id.len())
}

/// The emulator an `emu-<id>` or `emu-<id>-<title>` slug is of, and its title, empty
/// for a save that is the emulator's whole folder.
pub fn of_slug(slug: &str) -> Option<(&'static EmulatorDef, &str)> {
    let rest = slug.strip_prefix("emu-")?;
    CATALOG
        .iter()
        .filter_map(|def| {
            let title = rest.strip_prefix(def.id)?;
            let title = if title.is_empty() {
                title
            } else {
                title.strip_prefix('-')?
            };
            Some((def, title))
        })
        // `retroarch-states` before `retroarch`.
        .max_by_key(|(def, _)| def.id.len())
}

/// Where a list keeps an emulator's save, so that hundreds of games are one row to
/// open and not hundreds of rows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Shelf {
    /// `retroarch-snes`, `eden`.
    pub id: String,
    /// "SNES", "Eden".
    pub name: String,
    /// The game on it, without the console's name behind.
    pub title: String,
}

/// The shelf of the save `slug`, tracked or found at `path`. `None` for a game that
/// is no emulator's, and for an emulator kept as one save.
///
/// Hoard gives an emulator's games no name of their own once tracked, only the
/// slug, so the title is read off the files where they have it.
pub fn shelf_of(slug: &str, path: Option<&Path>) -> Option<Shelf> {
    let (def, title) = of_slug(slug)?;
    if title.is_empty() {
        return None;
    }
    let game = path.and_then(GameFiles::of);
    // "NES Remix" loose in RetroArch's own folder is not on the NES's shelf: the
    // files say how much of the slug is the game.
    let in_system = split_system(title).filter(|(_, rest)| {
        def.title_layout == Some(TitleLayout::NamedFiles)
            && game.as_ref().is_none_or(|g| g.key() == *rest)
    });
    let (id, name, title) = match in_system {
        Some((system, game)) => (
            format!("{}-{system}", def.id),
            // The states have a folder of their own, and a shelf too.
            match def.id {
                "retroarch-states" => format!("{} (RetroArch States)", system_name(system)),
                _ => system_name(system).to_string(),
            },
            game,
        ),
        _ => (def.id.to_string(), def.display_name.to_string(), title),
    };
    let title = match &game {
        Some(game) => gamefiles::title_of(&game.name).to_string(),
        None => crate::library::words_of(title),
    };
    Some(Shelf { id, name, title })
}

/// The title of `slug` when somebody points at `folder` for it and that may not be
/// where it goes: a game known by its files, or a console's folder. `None` when what
/// they picked is the save as it stands.
fn title_to_place<'a>(slug: &'a str, folder: &Path) -> Option<&'a str> {
    if GameFiles::of(folder).is_some() || folder.is_file() {
        return None;
    }
    let (def, title) = of_slug(slug)?;
    let by_files = def.title_layout == Some(TitleLayout::NamedFiles) && !title.is_empty();
    (by_files && !is_called(folder, def, slug)).then_some(title)
}

/// Whether `folder` kept whole would be `slug`, by its name.
fn is_called(folder: &Path, def: &EmulatorDef, slug: &str) -> bool {
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| title_slug(def, name) == slug)
}

/// Whether [`home_in`] has to find out what the game's files are called.
pub(crate) fn needs_a_name(slug: &str, folder: &Path) -> bool {
    title_to_place(slug, folder).is_some_and(|title| !is_system(title))
}

/// The path to track `slug` at when somebody points at `folder`.
///
/// For a game that is its files in a shared folder, picking the folder means "its
/// files are in here", and taking it at its word would hand that game every other
/// one's saves. `version` is the files of a version of the save, where there is one:
/// they have the name. Without them the slug has it, but only behind the name of
/// the folder the game was in on the machine that made it.
///
/// `None` when there is no telling. A name made up here matches no file, and the
/// save would sit there doing nothing.
pub fn home_in(slug: &str, folder: &Path, version: &[String]) -> Option<PathBuf> {
    let (Some(title), Some((def, _))) = (title_to_place(slug, folder), of_slug(slug)) else {
        return Some(folder.to_path_buf());
    };
    let at = |name: &str| Some(GameFiles::new(folder, name).path());
    let is_system = is_system(title);
    if let Some(name) = gamefiles::name_in_version(title, version).filter(|_| !is_system) {
        return at(&name);
    }
    // A save that is a folder, picked by the one above it.
    let below = read_dirs(folder);
    if let Some(dir) = below.into_iter().find(|dir| is_called(dir, def, slug)) {
        return Some(dir);
    }
    if is_system {
        return Some(folder.to_path_buf());
    }
    let here = gamefiles::games_in(folder);
    if let Some(name) = here.iter().find(|n| gamefiles::game_key(n) == title) {
        return at(name);
    }
    folder
        .file_name()
        .and_then(|name| {
            let own = gamefiles::folder_key(name.to_str()?);
            title.strip_prefix(own.as_str())?.strip_prefix('-')
        })
        .filter(|game| !game.is_empty())
        .or_else(|| split_system(title).map(|(_, game)| game))
        .and_then(at)
}

/// Whether `slug` is a save of something in the folder `whole` is: a game of the
/// console, a console of the emulator. RetroArch's states are another emulator here,
/// though its id starts the same.
pub(crate) fn is_part_of(slug: &str, whole: &str) -> bool {
    let (Some((def, title)), Some((whole_def, system))) = (of_slug(slug), of_slug(whole)) else {
        return false;
    };
    if def.id != whole_def.id || title.is_empty() {
        return false;
    }
    system.is_empty()
        || title
            .strip_prefix(gamefiles::folder_key(system).as_str())
            .is_some_and(|game| game.starts_with('-'))
}

fn is_system(title: &str) -> bool {
    SYSTEMS.iter().any(|(id, _)| *id == title)
}

/// `<root>/<account>/<profile-uuid>/<title-id>/`. Two opaque levels and then the
/// title; trees with only one intermediate level are also accepted, which is how
/// some builds end up.
fn split_switch_nand(root: &Path) -> Vec<TitleSave> {
    let mut out = Vec::new();
    for level1 in read_dirs(root) {
        for level2 in read_dirs(&level1) {
            let Some(name) = level2.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if is_switch_title_id(name) && has_any_file(&level2) {
                out.push(TitleSave {
                    title_id: name.to_string(),
                    path: level2.clone(),
                    name: None,
                });
                continue;
            }
            // One level further down: <account>/<profile>/<title-id>.
            for level3 in read_dirs(&level2) {
                let Some(name) = level3.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if is_switch_title_id(name) && has_any_file(&level3) {
                    out.push(TitleSave {
                        title_id: name.to_string(),
                        path: level3,
                        name: None,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.title_id.cmp(&b.title_id));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// `<sdmc>/Nintendo 3DS/<id0>/<id1>/title/<hi>/<lo>/data/`. The save lives in
/// `data`; that folder is offered and the title is named `<hi><lo>`.
fn split_citra_sdmc(root: &Path) -> Vec<TitleSave> {
    let mut out = Vec::new();
    let base = if root.join("Nintendo 3DS").is_dir() {
        root.join("Nintendo 3DS")
    } else {
        root.to_path_buf()
    };
    for id0 in read_dirs(&base) {
        for id1 in read_dirs(&id0) {
            let titles = id1.join("title");
            if !titles.is_dir() {
                continue;
            }
            for hi in read_dirs(&titles) {
                for lo in read_dirs(&hi) {
                    let data = lo.join("data");
                    if !data.is_dir() || !has_any_file(&data) {
                        continue;
                    }
                    let hi_name = hi.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    let lo_name = lo.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    out.push(TitleSave {
                        title_id: format!("{hi_name}{lo_name}"),
                        path: data,
                        name: None,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.title_id.cmp(&b.title_id));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// The title types under a Wii's `title/` that are games: discs, downloads
/// (WiiWare, Virtual Console) and the channels some discs install. The rest
/// belong to the console: the System Menu and IOS (`00000001`), its built-in
/// channels (`00010002`), and types that never hold a save.
const WII_GAME_TITLE_TYPES: &[&str] = &["00010000", "00010001", "00010004"];

/// `<Wii>/title/<hi>/<lo>/data/`, named `<hi><lo>`, the 16-digit id the console
/// itself gives the title.
fn split_wii_nand(root: &Path) -> Vec<TitleSave> {
    let mut out = Vec::new();
    for hi in WII_GAME_TITLE_TYPES {
        for lo in read_dirs(&root.join("title").join(hi)) {
            let data = lo.join("data");
            if !data.is_dir() || !has_any_file(&data) {
                continue;
            }
            let Some(lo_name) = lo.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            out.push(TitleSave {
                title_id: format!("{hi}{lo_name}"),
                path: data,
                name: None,
            });
        }
    }
    out.sort_by(|a, b| a.title_id.cmp(&b.title_id));
    out
}

/// `<content>/<xuid>/<title-id>/`, for the titles that hold a save (content type
/// `00000001`). The whole title folder and not only that one: the save's name and
/// picture are kept beside it, in `Headers`.
fn split_xenia_content(root: &Path) -> Vec<TitleSave> {
    let is_hex =
        |name: &str, len: usize| name.len() == len && name.bytes().all(|b| b.is_ascii_hexdigit());
    let mut out = Vec::new();
    for profile in read_dirs(root) {
        let xuid = profile.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !is_hex(xuid, 16) || xuid.bytes().all(|b| b == b'0') {
            continue;
        }
        for title in read_dirs(&profile) {
            let Some(id) = title.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if is_hex(id, 8) && has_any_file(&title.join("00000001")) {
                out.push(TitleSave {
                    title_id: id.to_string(),
                    path: title.clone(),
                    name: None,
                });
            }
        }
    }
    out.sort_by(|a, b| a.title_id.cmp(&b.title_id));
    out
}

/// Does an entry for ANOTHER system run on one of this entry's executables?
///
/// Then seeing the process running does not say which of the two is being
/// played, and a save added whole has to be marked as sharing it (see
/// [`crate::state::SaveState::shared_processes`]), or a Wii session counts as
/// playing the GameCube cards too. RetroArch's saves and states are left out on
/// purpose: they are the same games, so whichever is running, both are in play.
pub fn shares_executable(def: &EmulatorDef) -> bool {
    CATALOG.iter().any(|other| {
        other.id != def.id
            && other.system != def.system
            && other
                .processes
                .iter()
                .any(|p| def.processes.iter().any(|q| q.eq_ignore_ascii_case(p)))
    })
}

// ---- an emulator's root, as detection sees it

/// The emulator whose save root this path **is**, if any.
///
/// The catalog can't answer this by comparing expanded paths: the roots that
/// reach detection are the ones the templates missed. rpcs3 on macOS lives
/// under `~/Library/Application Support`, and under RetroDECK it lives inside
/// `~/retrodeck`; neither is `<xdgConfig>`, and both are still rpcs3.
///
/// So the match is on the **tail** of the template, which is the part that
/// belongs to the emulator instead of to the host: `rpcs3/dev_hdd0/home/
/// <profile>/savedata` identifies rpcs3 wherever the tree was rooted. A
/// numeric template segment matches any numeric segment of the same width,
/// because those are per-install: `00000001` is only the *first* rpcs3
/// profile, and the account of someone on their second is `00000002`.
pub fn save_root_at(path: &Path) -> Option<&'static EmulatorDef> {
    CATALOG.iter().find(|def| {
        def.save_templates
            .iter()
            .filter_map(|t| template_tail(t))
            .any(|tail| path_ends_with_tail(path, tail))
    })
}

/// The emulator root above `path`, along with the title folder it was entered
/// through.
///
/// The sweep does not always land on the root: it descends to where the files are,
/// so what it brings back is `.../savedata/BLUS30443` or something deeper still.
/// Without this, that folder is attributed on its own and comes back named after
/// the emulator's tree rather than after the emulator.
///
/// `None` when `path` hangs off no known root, or when it IS the root, which is
/// what [`save_root_at`] is for; returning both through the same place would make
/// the caller break the tie.
pub fn save_root_above(path: &Path) -> Option<(&'static EmulatorDef, PathBuf)> {
    let mut title = path;
    while let Some(parent) = title.parent() {
        if let Some(def) = save_root_at(parent) {
            return Some((def, title.to_path_buf()));
        }
        title = parent;
    }
    None
}

/// The part of a template below its root placeholder.
fn template_tail(template: &str) -> Option<&str> {
    let (_, tail) = template.strip_prefix('<')?.split_once(">/")?;
    Some(tail).filter(|t| !t.is_empty())
}

/// Does `path` end in this template tail? Compared by component and
/// case-insensitively (macOS and Windows do not distinguish case, and the
/// templates are written in each emulator project's own casing).
fn path_ends_with_tail(path: &Path, tail: &str) -> bool {
    let want: Vec<&str> = tail.split('/').filter(|s| !s.is_empty()).collect();
    let have: Vec<&str> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    if want.is_empty() || have.len() < want.len() {
        return false;
    }
    have[have.len() - want.len()..]
        .iter()
        .zip(&want)
        .all(|(h, w)| segment_matches(h, w))
}

/// One template segment against a real one. Account and profile identifiers are
/// compared by SHAPE rather than by value: see [`save_root_at`].
fn segment_matches(have: &str, want: &str) -> bool {
    if want.chars().all(|c| c.is_ascii_digit()) {
        return have.len() == want.len() && have.chars().all(|c| c.is_ascii_digit());
    }
    have.eq_ignore_ascii_case(want)
}

/// The per-title folders inside `def`'s save root.
///
/// Empty means "this root cannot be split", and that is a legitimate answer: a
/// freshly created root has no titles in it yet. The caller decides what to do
/// with that, but what it may NOT do is offer the whole root as though it were a
/// save; see [`split_per_title`].
pub fn titles_in(def: &EmulatorDef, root: &Path) -> Vec<TitleSave> {
    if let Some(layout) = def.title_layout {
        let titles = split_per_title(root, layout);
        if layout != TitleLayout::NamedFiles || !titles.is_empty() {
            return titles;
        }
    }
    // With no known layout, the generic shape: one folder per title and nothing
    // loose at the root. `has_direct_file` is the line that separates a container
    // from a real save: PCSX2 leaves its two cards loose in `memcards/`, so that
    // folder IS the save and there is nothing to split.
    if has_direct_file(root) {
        return Vec::new();
    }
    let mut out: Vec<TitleSave> = Vec::new();
    for dir in read_dirs(root) {
        if !has_any_file(&dir) {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        out.push(TitleSave {
            title_id: name.to_string(),
            path: dir.clone(),
            name: None,
        });
    }
    out.sort_by(|a, b| a.title_id.cmp(&b.title_id));
    out
}

/// Whether a root nothing could be split out of is a save itself, to be offered
/// whole. Never with a known layout, where a loose file is the console's own (the
/// `sd.raw` older Dolphin builds keep in the Wii NAND).
pub(crate) fn kept_whole(def: &EmulatorDef) -> bool {
    matches!(def.title_layout, None | Some(TitleLayout::NamedFiles))
}

/// `true` if the root holds files of **its own**, without descending. Tells the
/// flat save (RetroArch) apart from the per-title container (rpcs3).
pub fn has_direct_file(dir: &Path) -> bool {
    let Ok(read) = std::fs::read_dir(dir) else {
        return false;
    };
    read.flatten()
        .any(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
}

/// Immediate subdirectories of `dir`, sorted. Empty when it cannot be read: an
/// error here only means "nothing to offer underneath".
pub(crate) fn read_dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_executable_names_its_emulator() {
        assert_eq!(by_process("EDEN.EXE").map(|d| d.id), Some("eden"));
        assert_eq!(by_process("eden").map(|d| d.id), Some("eden"));
        assert!(by_process("edenring.exe").is_none());
    }
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn xenia_is_split_by_title_and_leaves_the_shared_content_out() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("Xenia/content");
        let put = |rel: &str| {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        };
        put("E03000004A2B8C11/4D5307E6/00000001/save0/data");
        put("E03000004A2B8C11/4D5307E6/Headers/00000001/save0.header");
        put("E03000004A2B8C11/FFFE07D1/00010000/E03000004A2B8C11/Account");
        put("0000000000000000/4D5307E6/00000002/dlc/default.xex");
        let def = save_root_at(&root).expect("Xenia's root");
        assert_eq!(def.id, "xenia");
        assert_eq!(
            titles_in(def, &root),
            vec![TitleSave {
                title_id: "4D5307E6".into(),
                path: root.join("E03000004A2B8C11/4D5307E6"),
                name: None,
            }]
        );
    }

    #[test]
    fn save_roots_below_finds_saves_inside_a_whole_emulator_folder() {
        let tmp = tempdir().unwrap();
        let rpcs3 = tmp.path().join("rpcs3");
        fs::create_dir_all(rpcs3.join("dev_hdd0/home/00000001/savedata/BLUS30443")).unwrap();
        fs::create_dir_all(rpcs3.join("cache/BCUS98125")).unwrap();
        let prism = tmp.path().join("PrismLauncher");
        fs::create_dir_all(prism.join("instances/Minecraft 2/minecraft/saves/New World")).unwrap();
        assert_eq!(
            save_roots_below(&rpcs3),
            vec![rpcs3.join("dev_hdd0/home/00000001/savedata")]
        );
        assert_eq!(
            save_roots_below(&prism),
            vec![prism.join("instances/Minecraft 2/minecraft/saves")]
        );
        assert!(save_roots_below(&tmp.path().join("nothing")).is_empty());
    }

    #[test]
    fn retroarch_dir_reads_the_configured_folders() {
        let retroarch_save_dir =
            |cfg: &str, dir: &Path| retroarch_dir(cfg, "savefile_directory", dir);
        let cfg_dir = Path::new("/opt/RetroArch");
        // An absolute path on the OS running the test: `/home/...` is not one
        // on Windows, where the configured folders carry a drive.
        let root = if cfg!(windows) {
            "C:/Emulation"
        } else {
            "/home/deck/Emulation"
        };
        // What EmuDeck writes into the Flatpak's config.
        let emudeck = format!(
            "video_driver = \"vulkan\"\nsavefile_directory = \"{root}/saves/retroarch/saves\"\n"
        );
        let emudeck = emudeck.as_str();
        assert_eq!(
            retroarch_save_dir(emudeck, cfg_dir),
            Some(PathBuf::from(format!("{root}/saves/retroarch/saves")))
        );
        assert_eq!(
            retroarch_save_dir("savefile_directory = \"default\"", cfg_dir),
            None
        );
        assert_eq!(
            retroarch_save_dir("savestate_directory = \"/x\"", cfg_dir),
            None
        );
        assert_eq!(
            retroarch_dir(
                emudeck
                    .replace("savefile", "savestate")
                    .replace("/saves\"", "/states\"")
                    .as_str(),
                "savestate_directory",
                cfg_dir
            ),
            Some(PathBuf::from(format!("{root}/saves/retroarch/states")))
        );
        assert_eq!(
            retroarch_save_dir("savefile_directory = \":/saves\"", cfg_dir),
            Some(PathBuf::from("/opt/RetroArch/saves"))
        );
        assert_eq!(
            retroarch_save_dir("savefile_directory = \"relative\"", cfg_dir),
            None
        );
    }

    #[test]
    fn emudeck_link_is_recognised_as_retroarch_saves() {
        let def = save_root_at(Path::new("/home/deck/Emulation/saves/retroarch/saves"));
        assert_eq!(def.map(|d| d.id), Some("retroarch"));
        // The states next to it are their own entry, so both get tracked.
        let states = save_root_at(Path::new("/home/deck/Emulation/saves/retroarch/states"));
        assert_eq!(states.map(|d| d.id), Some("retroarch-states"));
    }

    /// The roots production tracked as if they were a save, each with the
    /// emulator that should have claimed them. The paths are the ones actually
    /// seen: rpcs3 on macOS and inside RetroDECK (neither is what the template
    /// expands to), RetroArch, Ryujinx, Dolphin and Yuzu.
    #[test]
    fn an_emulator_save_root_is_recognised_wherever_it_was_installed() {
        let cases: &[(&str, Option<&str>)] = &[
            // rpcs3, the one behind the 224 lines of "nothing to back up". The
            // slug coming out of here was `dev-hdd0`.
            (
                "/Users/u/Library/Application Support/rpcs3/dev_hdd0/home/00000001/savedata",
                Some("rpcs3"),
            ),
            // The same tree inside RetroDECK.
            (
                "/home/u/retrodeck/saves/ps3/rpcs3/dev_hdd0/home/00000001/savedata",
                Some("rpcs3"),
            ),
            // And with a profile that is NOT the first one: the id is per
            // install, so it is the shape that gets compared, not the value.
            (
                "/home/u/.config/rpcs3/dev_hdd0/home/00000002/savedata",
                Some("rpcs3"),
            ),
            (
                "/home/u/.var/app/org.libretro.RetroArch/config/retroarch/saves",
                Some("retroarch"),
            ),
            ("/home/u/.config/retroarch/saves", Some("retroarch")),
            (
                "/home/u/.local/share/Ryujinx/bis/user/save",
                Some("ryujinx"),
            ),
            ("/home/u/.local/share/dolphin-emu/GC", Some("dolphin")),
            ("/home/u/.local/share/dolphin-emu/Wii", Some("dolphin-wii")),
            (
                "/mnt/c/Users/u/Documents/Dolphin Emulator/Wii",
                Some("dolphin-wii"),
            ),
            ("/home/u/.local/share/yuzu/nand/user/save", Some("yuzu")),
            ("/home/u/.local/share/Cemu/mlc01/usr/save", Some("cemu")),
            // And what no emulator may claim: the folder of ONE title inside
            // the root, and any ordinary game save.
            (
                "/home/u/.config/rpcs3/dev_hdd0/home/00000001/savedata/BLUS30443",
                None,
            ),
            (
                "/home/u/.local/share/Steam/steamapps/common/Stellaris",
                None,
            ),
            ("/home/u/Documents/My Games/Skyrim/Saves", None),
        ];
        for (raw, expected) in cases {
            let got = save_root_at(Path::new(raw)).map(|d| d.id);
            assert_eq!(got, *expected, "{raw}");
        }
    }

    /// And from inside, the root is reached upwards, which is how the walk really
    /// finds it: it descends to where the files are, it does not stop at the root.
    #[test]
    fn a_folder_inside_a_save_root_finds_the_root_above_it() {
        let deep = Path::new("/home/u/.config/rpcs3/dev_hdd0/home/00000001/savedata/BLUS30443/sub");
        let (def, title) = save_root_above(deep).expect("hangs off the rpcs3 root");
        assert_eq!(def.id, "rpcs3");
        // The TITLE folder, not the leaf the walk landed on.
        assert_eq!(
            title,
            Path::new("/home/u/.config/rpcs3/dev_hdd0/home/00000001/savedata/BLUS30443")
        );

        // The root does not hang off itself: `save_root_at` answers that one.
        let root = Path::new("/home/u/.config/rpcs3/dev_hdd0/home/00000001/savedata");
        assert!(save_root_above(root).is_none());
    }

    /// Splitting the root: one row per title when there are titles, and **nothing**
    /// when the root is empty, which is the case behind the 224 lines: rpcs3
    /// installed and the first profile's `savedata` never used.
    #[test]
    fn a_container_root_splits_per_title_and_an_empty_one_offers_nothing() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("savedata");
        fs::create_dir_all(&root).unwrap();
        let rpcs3 = find("rpcs3").unwrap();

        // Empty: no title to offer, and the root does NOT count as a save.
        assert!(titles_in(rpcs3, &root).is_empty());
        assert!(!has_direct_file(&root));

        // With two titles inside, one row each.
        for title in ["BLUS30443-AUTOSAVE", "NPUB30493-SAVEDATA01"] {
            let d = root.join(title);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("PARAM.SFO"), b"x").unwrap();
        }
        // And an empty folder, which is not a title: nothing to back up.
        fs::create_dir_all(root.join("EMPTY00000")).unwrap();

        let titles = titles_in(rpcs3, &root);
        assert_eq!(
            titles
                .iter()
                .map(|t| t.title_id.as_str())
                .collect::<Vec<_>>(),
            ["BLUS30443-AUTOSAVE", "NPUB30493-SAVEDATA01"]
        );
    }

    fn put(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    /// The other half: a root whose loose files are named after no game is NOT a
    /// container. PCSX2 leaves its two cards in `memcards/`, every game's saves in
    /// both, so that folder IS the save and splitting it would destroy it.
    #[test]
    fn a_flat_save_root_is_not_a_container() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("memcards");
        put(root.join("Mcd001.ps2"));
        put(root.join("Mcd002.ps2"));
        let pcsx2 = find("pcsx2").unwrap();

        assert!(has_direct_file(&root));
        assert!(
            titles_in(pcsx2, &root).is_empty(),
            "no titles to split: the saves are the files"
        );
    }

    /// Loose files, folders per console and a core that keeps a tree of its own,
    /// all in one RetroArch.
    #[test]
    fn files_named_after_a_game_are_one_title_each() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("saves");
        for file in [
            "Chrono Trigger (USA).srm",
            "Chrono Trigger (Japan).srm",
            "Dr. Mario.srm",
            "gba/Metroid Fusion.srm",
            // The states of a game whose save is loose in the root.
            "Snes9x/Dr. Mario.state",
            "PPSSPP/PSP/SAVEDATA/ULUS10041/DATA.BIN",
        ] {
            put(root.join(file));
        }
        let titles: Vec<_> = titles_in(find("retroarch").unwrap(), &root)
            .into_iter()
            .map(|t| {
                let rel = t
                    .path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                (t.title_id, t.name, rel)
            })
            .collect();
        let title = |id: &str, name: Option<&str>, rel: &str| {
            (id.to_string(), name.map(str::to_string), rel.to_string())
        };
        assert_eq!(
            titles,
            [
                // Two versions of one game keep what tells them apart.
                title(
                    "chrono-trigger-japan",
                    Some("Chrono Trigger (Japan)"),
                    "Chrono Trigger (Japan).*"
                ),
                title(
                    "chrono-trigger-usa",
                    Some("Chrono Trigger (USA)"),
                    "Chrono Trigger (USA).*"
                ),
                title("dr-mario", Some("Dr. Mario"), "Dr. Mario.*"),
                title("PPSSPP", None, "PPSSPP"),
                title(
                    "gba-metroid-fusion",
                    Some("Metroid Fusion (GBA)"),
                    "gba/Metroid Fusion.*"
                ),
            ]
        );
    }

    #[test]
    fn a_slug_says_which_shelf_a_game_is_on() {
        let shelf = |slug: &str, path: Option<&str>| {
            shelf_of(slug, path.map(Path::new)).map(|s| (s.id, s.name, s.title))
        };
        let row = |a: &str, b: &str, c: &str| Some((a.into(), b.into(), c.into()));
        let snes = "emu-retroarch-snes-chrono-trigger-usa";
        assert_eq!(
            shelf(snes, Some("/saves/snes/Chrono Trigger (USA).*")),
            row("retroarch-snes", "SNES", "Chrono Trigger")
        );
        // Only in the cloud, there is no file to take the name from.
        assert_eq!(
            shelf(snes, None),
            row("retroarch-snes", "SNES", "Chrono Trigger Usa")
        );
        assert_eq!(
            shelf("emu-retroarch-nes-remix", Some("/saves/NES Remix.*")),
            row("retroarch", "RetroArch", "NES Remix")
        );
        assert_eq!(
            shelf("emu-rpcs3-blus30443", Some("/savedata/BLUS30443")),
            row("rpcs3", "RPCS3", "Blus30443")
        );
        // An emulator kept whole, and a game that is no emulator's.
        assert_eq!(shelf("emu-retroarch", None), None);
        assert_eq!(shelf("chrono-trigger", None), None);
    }

    /// Picking the console's folder for one of its games must not hand that game
    /// the folder.
    #[test]
    fn a_picked_folder_becomes_the_games_files_in_it() {
        let tmp = tempdir().unwrap();
        let snes = tmp.path().join("snes");
        fs::create_dir_all(&snes).unwrap();
        let home = |slug: &str, folder: &Path| home_in(slug, folder, &[]).unwrap();
        let chrono = snes.join("chrono-trigger.*");
        assert_eq!(home("emu-retroarch-snes-chrono-trigger", &snes), chrono);
        // Already the game's files, or another machine's name for the folder.
        assert_eq!(home("emu-retroarch-snes-chrono-trigger", &chrono), chrono);
        let other = tmp.path().join("Super Nintendo");
        assert_eq!(
            home("emu-retroarch-snes-chrono-trigger", &other),
            other.join("chrono-trigger.*")
        );
        // Whole folders stay whole.
        for slug in ["emu-retroarch-snes", "emu-retroarch", "chrono-trigger"] {
            assert_eq!(home(slug, &snes), snes, "{slug}");
        }
        // Picked by the folder above, it is still the folder, or that game's files.
        assert_eq!(home("emu-retroarch-snes", tmp.path()), snes);
        assert_eq!(home("emu-retroarch-snes", &other), other);
        let ff7 = tmp.path().join("Final Fantasy VII");
        fs::create_dir_all(&ff7).unwrap();
        let slug = "emu-retroarch-final-fantasy-vii";
        assert_eq!(home(slug, tmp.path()), ff7);
        assert_eq!(
            home_in(slug, tmp.path(), &["Final Fantasy VII.srm".to_string()]),
            Some(tmp.path().join("Final Fantasy VII.*"))
        );
        let title = tmp.path().join("BLUS30443");
        assert_eq!(home("emu-rpcs3-blus30443", &title), title);
    }

    /// The slug does not say where the core's name ends and the game's begins. The
    /// files of a version do, and without them a guess is worse than asking.
    #[test]
    fn a_games_name_is_read_off_its_files_and_not_guessed() {
        let tmp = tempdir().unwrap();
        let saves = tmp.path().join("saves");
        fs::create_dir_all(&saves).unwrap();
        let version = ["Chrono Trigger (USA).srm".to_string()];
        let snes9x = "emu-retroarch-snes9x-chrono-trigger-usa";
        assert_eq!(
            home_in(snes9x, &saves, &version),
            Some(saves.join("Chrono Trigger (USA).*"))
        );
        assert_eq!(home_in(snes9x, &saves, &[]), None);
        let own = tmp.path().join("Snes9x");
        assert_eq!(
            home_in(snes9x, &own, &[]),
            Some(own.join("chrono-trigger-usa.*"))
        );
        // Loose in RetroArch's folder, and "nes" is not its console.
        let remix = "emu-retroarch-nes-remix";
        assert_eq!(
            home_in(remix, &saves, &["states/NES Remix.state".to_string()]),
            Some(saves.join("NES Remix.*"))
        );
        fs::write(saves.join("NES Remix.srm"), b"x").unwrap();
        assert_eq!(home_in(remix, &saves, &[]), Some(saves.join("NES Remix.*")));
    }

    /// A playlist's name for the console and a No-Intro name for the game are more
    /// than a slug holds, and one that does not fit cannot be tracked at all.
    #[test]
    fn every_games_slug_fits() {
        let folder = "Nintendo - Super Nintendo Entertainment System";
        let link = "Legend of Zelda, The - A Link to the Past (USA)";
        for name in [link.to_string(), format!("{link} {link}")] {
            let game = GameFiles::new(&Path::new("/saves").join(folder), &name);
            for def in CATALOG {
                let title = named_title_id(Some(folder), &game);
                let slug = title_slug(def, &title);
                assert!(slug.ends_with(game.key()), "{slug}");
                assert!(hoard_core::ids::GameSlug::parse(&slug).is_ok(), "{slug}");
            }
        }
        let def = find("retroarch").unwrap();
        assert_eq!(
            title_slug(def, "MAME 2003-Plus"),
            "emu-retroarch-mame-2003-plus"
        );
    }

    #[test]
    fn a_game_knows_the_folders_that_would_take_it_in() {
        let of = |slug: &str, path: &str| whole_folders_of(slug, Path::new(path));
        let row = |slug: &str, folder: &str| (slug.to_string(), PathBuf::from(folder));
        assert_eq!(
            of("emu-retroarch-snes-mario", "/saves/snes/Mario.*"),
            [
                row("emu-retroarch-snes", "/saves/snes"),
                row("emu-retroarch", "/saves")
            ]
        );
        assert_eq!(
            of("emu-retroarch-nes-remix", "/saves/NES Remix.*"),
            [row("emu-retroarch", "/saves")]
        );
        assert!(of("emu-retroarch-snes", "/saves/snes").is_empty());
        assert!(of("celeste", "/saves/Celeste").is_empty());

        for (slug, whole, part) in [
            ("emu-retroarch-snes-mario", "emu-retroarch-snes", true),
            ("emu-retroarch-snes-mario", "emu-retroarch", true),
            ("emu-retroarch-snes", "emu-retroarch", true),
            ("emu-retroarch-snes", "emu-retroarch-snes", false),
            ("emu-retroarch-snes9x-mario", "emu-retroarch-snes", false),
            ("emu-retroarch-states", "emu-retroarch", false),
            ("emu-retroarch-states-mario", "emu-retroarch", false),
        ] {
            assert_eq!(is_part_of(slug, whole), part, "{slug} in {whole}");
        }
    }

    #[test]
    fn every_catalog_id_is_unique() {
        let mut seen = HashSet::new();
        for def in CATALOG {
            assert!(seen.insert(def.id), "id duplicado: {}", def.id);
        }
    }

    #[test]
    fn install_names_match_with_a_suffix_but_not_a_longer_word() {
        assert!(looks_like_install_of("RetroArch", "RetroArch"));
        assert!(looks_like_install_of("retroarch-win64", "RetroArch"));
        assert!(looks_like_install_of("Azahar-2120", "Azahar"));
        assert!(looks_like_install_of("eden 0.1", "eden"));
        // El caso que obliga al separador: "edenring" no es una build de Eden.
        assert!(!looks_like_install_of("edenring", "eden"));
        assert!(!looks_like_install_of("Elden Ring", "eden"));
    }

    #[test]
    fn only_app_rooted_templates_have_a_portable_equivalent() {
        assert_eq!(
            app_dir_and_tail("<winAppData>/RetroArch/saves"),
            Some(("RetroArch", "saves"))
        );
        assert_eq!(
            app_dir_and_tail("<xdgData>/citra-emu/sdmc"),
            Some(("citra-emu", "sdmc"))
        );
        // Sin cola: la carpeta de la app ES la de saves.
        assert_eq!(app_dir_and_tail("<winAppData>/RetroArch"), None);
        // Documentos y Saved Games no se reanclan.
        assert_eq!(app_dir_and_tail("<winDocuments>/PCSX2/memcards"), None);
        assert_eq!(app_dir_and_tail("<home>/.config/retroarch/saves"), None);
    }

    #[test]
    fn portable_only_emulators_keep_a_reanchorable_template() {
        // Flycast and Project64 write next to their executable on Windows, so
        // neither has a correct `%APPDATA%` path to offer. Detection there
        // runs entirely through `portable_save_paths`, which needs some
        // template with an app-rooted shape to borrow the folder name and
        // tail from. Drop the last one and Windows detection silently goes to
        // zero, which is why these two rows cannot be trimmed to nothing.
        for id in ["flycast", "project64"] {
            let def = find(id).unwrap();
            assert!(
                def.save_templates
                    .iter()
                    .any(|t| app_dir_and_tail(t).is_some()),
                "{id} lost the template that feeds portable detection"
            );
        }
    }

    #[test]
    fn a_switch_nand_tree_splits_into_one_entry_per_title() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let profile = root.join("0000000000000000/78b4e1c9a0f24d3b8e5f6a7c9d0e1f2a");
        for title in ["0100152000022000", "01007ef00011e000"] {
            let t = profile.join(title);
            fs::create_dir_all(&t).unwrap();
            fs::write(t.join("save.dat"), b"x").unwrap();
        }
        // Empty: the emulator creates one per launched title, it is not a save.
        fs::create_dir_all(profile.join("0100abcd00099000")).unwrap();
        // Neither a working folder nor a backup: the shape is not a title id.
        fs::create_dir_all(profile.join("backup")).unwrap();

        let found = split_per_title(root, TitleLayout::SwitchNand);
        let ids: Vec<&str> = found.iter().map(|t| t.title_id.as_str()).collect();
        assert_eq!(ids, vec!["0100152000022000", "01007ef00011e000"]);
    }

    #[test]
    fn an_unrecognised_shape_yields_nothing_so_the_caller_keeps_the_root() {
        // La forma que obliga al fallback: save/0000/save.bin, un solo nivel.
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("0000")).unwrap();
        fs::write(root.join("0000/save.bin"), b"x").unwrap();

        assert!(split_per_title(root, TitleLayout::SwitchNand).is_empty());
    }

    #[test]
    fn a_citra_sdmc_tree_splits_at_the_data_folder() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let data = root
            .join("Nintendo 3DS")
            .join("00000000000000000000000000000000")
            .join("11111111111111111111111111111111")
            .join("title/00040000/00055d00/data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("00000001.sav"), b"x").unwrap();

        let found = split_per_title(root, TitleLayout::Citra3ds);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title_id, "0004000000055d00");
        assert_eq!(found[0].path, data);
    }

    /// Dolphin's `Wii` folder is a whole console's internal memory: `shared2`,
    /// `sys`, `ticket` and `title` side by side, and only `title/<hi>/<lo>/data`
    /// holds a game's save. Split the generic way it came out as four "games"
    /// named after the console's own folders (issue #123).
    #[test]
    fn a_wii_nand_offers_each_games_data_folder_and_nothing_else() {
        let dir = tempdir().unwrap();
        let wii = dir.path().join("dolphin-emu/Wii");
        let file = |rel: &str| {
            let p = wii.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"x").unwrap();
        };
        // A disc game and a downloaded one, each with a save.
        file("title/00010000/52534245/data/RSBE.dat");
        file("title/00010001/57414145/data/save.bin");
        // Launched once, never saved; and the System Menu's own data.
        fs::create_dir_all(wii.join("title/00010000/534d4e45/data")).unwrap();
        file("title/00000001/00000002/data/cdb.vff");
        file("shared2/sys/SYSCONF");
        file("sys/uid.sys");
        file("ticket/00010000/52534245.tik");

        let def = save_root_at(&wii).expect("a Dolphin root");
        let found: Vec<(String, PathBuf)> = titles_in(def, &wii)
            .into_iter()
            .map(|t| (t.title_id, t.path))
            .collect();
        assert_eq!(
            found,
            vec![
                (
                    "0001000052534245".to_string(),
                    wii.join("title/00010000/52534245/data")
                ),
                (
                    "0001000157414145".to_string(),
                    wii.join("title/00010001/57414145/data")
                ),
            ]
        );
    }

    #[test]
    fn only_two_consoles_on_one_executable_share_it() {
        let shares = |id: &str| shares_executable(find(id).unwrap());
        assert!(shares("dolphin"));
        assert!(shares("dolphin-wii"));
        assert!(!shares("retroarch"));
        assert!(!shares("retroarch-states"));
        assert!(!shares("pcsx2"));
        // The whole catalogue: a new pair should be a decision, not an accident.
        let sharing: Vec<&str> = CATALOG
            .iter()
            .filter(|d| shares_executable(d))
            .map(|d| d.id)
            .collect();
        assert_eq!(sharing, ["dolphin", "dolphin-wii"]);
    }

    #[test]
    fn an_empty_title_folder_is_not_offered() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let t = root.join("0000000000000000/78b4e1c9a0f24d3b8e5f6a7c9d0e1f2a/0100152000022000");
        fs::create_dir_all(&t).unwrap();

        assert!(split_per_title(root, TitleLayout::SwitchNand).is_empty());
    }
}
