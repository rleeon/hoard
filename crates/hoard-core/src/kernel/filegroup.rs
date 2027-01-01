//! One game's files inside a folder it shares with others.
//!
//! RetroArch and most emulators drop every game's save loose in one folder:
//! `saves/snes/Chrono Trigger.srm` next to `Super Metroid.srm`, with the states
//! in a subfolder. A save of that kind is a folder plus a name, and this module
//! says which files carry the name.
//!
//! Others name a state after the game's id and the slot, which [`id_of_state`] reads.
//!
//! [`stem_of`] gives every file exactly one name, so two games of one folder can
//! never claim the same file, and "Mario" does not catch "Mario Kart". The game
//! itself carries the name too when it sits next to its save, and is never part of
//! it ([`is_rom`]).

/// What follows an emulator's state in a file name: the slot's thumbnail, the
/// automatic state, a copy kept aside.
const TRAILERS: &[&str] = &["png", "auto", "bak", "old"];

/// What a game comes as: a cartridge, a disc image, a console's package, or any of
/// them compressed. Computer disks (`adf`, `d64`, `fds`) are not here: those games
/// save on the disk itself. Nor are `bin` and `img`, see [`is_disc_dump`].
const ROM_EXTS: &[&str] = &[
    "nes", "unf", "unif", "sfc", "smc", "fig", "swc", "gb", "gbc", "sgb", "gba", "nds", "dsi",
    "n64", "z64", "v64", "vb", "gen", "md", "smd", "32x", "sms", "gg", "pce", "sgx", "ngp", "ngc",
    "ws", "wsc", "lnx", "a26", "a52", "a78", "j64", "iso", "chd", "cue", "gdi", "cdi", "ccd",
    "sub", "mds", "mdf", "nrg", "cso", "zso", "pbp", "m3u", "gcm", "gcz", "rvz", "wia", "wbfs",
    "wad", "wud", "wux", "rpx", "3ds", "3dsx", "cci", "cia", "cxi", "nsp", "nsz", "xci", "xcz",
    "vpk", "pkg", "xex", "zip", "7z", "rar",
];

/// Past this a `bin` or an `img` is a disc. The memory cards that go by those names
/// are 512 KB at most.
const LARGEST_CARD: u64 = 1024 * 1024;

fn is_state_ext(ext: &str) -> bool {
    let ext = ext.to_ascii_lowercase();
    ext.strip_prefix("state")
        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        || ext == "srm"
        || ext == "sav"
}

fn split_ext(name: &str) -> Option<(&str, &str)> {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())
}

/// How a state's name ends, what comes before the slot, and what the game's id looks
/// like.
type IdState = (&'static str, char, fn(&str) -> bool);

/// The emulators that name a state after the game's id and the slot. The pictures and
/// the copies kept aside go by names anything could have, so the id has to say it.
const ID_STATES: &[IdState] = &[
    (".undo.ppst", '_', is_psp_id),
    (".ppst", '_', is_psp_id),
    (".undo.jpg", '_', is_psp_id),
    (".jpg", '_', is_psp_id),
    (".name.txt", '_', is_psp_id),
    (".p2s.backup", '.', is_ps2_id),
    (".p2s", '.', is_ps2_id),
    (".sav", '_', is_ps1_id),
    (".bak", '_', is_ps1_id),
    (".cst", '.', is_3ds_id),
];

/// PPSSPP, the disc and its version: `ULUS10160_1.03`.
fn is_psp_id(id: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    id.split_once('_').is_some_and(|(disc, version)| {
        disc.len() == 9
            && disc
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && version
                .split_once('.')
                .is_some_and(|(major, minor)| digits(major) && digits(minor))
    })
}

/// PCSX2, the disc and the program's checksum: `SLUS-20312 (5B2C1F4A)`.
fn is_ps2_id(id: &str) -> bool {
    id.strip_suffix(')')
        .and_then(|id| id.rsplit_once(" ("))
        .is_some_and(|(disc, crc)| !disc.is_empty() && is_hex(crc, 8))
}

/// DuckStation, the disc (`SLUS-00594`, `HASH-` for one with no serial), or its
/// slots for whatever is running.
fn is_ps1_id(id: &str) -> bool {
    id == "savestate"
        || id.split_once('-').is_some_and(|(maker, number)| {
            (3..=4).contains(&maker.len())
                && maker.bytes().all(|b| b.is_ascii_uppercase())
                && number.len() >= 5
                && number.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

/// Citra and Azahar, the title's id.
fn is_3ds_id(id: &str) -> bool {
    is_hex(id, 16)
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The game a state is of, in the emulators that name it after the game's id:
/// `ULUS10160_1.03_0.ppst` and its picture are both `ULUS10160_1.03`. `None` for
/// any other file, what they keep to undo a load included.
pub fn id_of_state(rel_path: &str) -> Option<&str> {
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    let lower = name.to_ascii_lowercase();
    let is_slot = |s: &str| s == "resume" || !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    for (end, before_slot, is_id) in ID_STATES {
        let Some(rest) = lower.strip_suffix(end).map(|rest| &name[..rest.len()]) else {
            continue;
        };
        if let Some((id, slot)) = rest.rsplit_once(*before_slot) {
            if is_slot(slot) && is_id(id) {
                return Some(id);
            }
        }
    }
    // Dolphin has the slot in the extension: `GALE01.s01`.
    let (id, ext) = split_ext(name)?;
    let slot = ext.strip_prefix(['s', 'S'])?;
    (slot.len() == 2 && is_slot(slot) && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(id)
}

/// The name a file is filed under: its base name without the extension, and
/// without the state's own when the file is a companion of one
/// (`Game.state1.png`, `Game.state.auto.png`).
pub fn stem_of(rel_path: &str) -> &str {
    if let Some(id) = id_of_state(rel_path) {
        return id;
    }
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    let Some((mut stem, mut ext)) = split_ext(name) else {
        return name;
    };
    let whole = stem;
    while TRAILERS.contains(&ext.to_ascii_lowercase().as_str()) {
        let Some((shorter, inner)) = split_ext(stem) else {
            return whole;
        };
        (stem, ext) = (shorter, inner);
        if is_state_ext(ext) {
            return stem;
        }
    }
    whole
}

/// Whether two names are the same one. Case never tells two games apart: on
/// Windows it cannot, and a save has to mean the same on every machine.
pub fn same_stem(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether the file is the game and not something it saved.
pub fn is_rom(rel_path: &str) -> bool {
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    split_ext(name).is_some_and(|(_, ext)| ROM_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Whether a `bin` or an `img` is a disc: the same name is a Dreamcast's memory
/// card, and only the size tells them apart.
pub fn is_disc_dump(rel_path: &str, bytes: u64) -> bool {
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    bytes > LARGEST_CARD
        && split_ext(name)
            .is_some_and(|(_, ext)| ["bin", "img"].contains(&ext.to_ascii_lowercase().as_str()))
}

pub fn belongs(rel_path: &str, stem: &str) -> bool {
    same_stem(stem_of(rel_path), stem) && !is_rom(rel_path)
}

/// `rel_path` with its name changed to `to`, for a machine where the game's file
/// is called something else ("(USA)" here, "(Europe)" there).
pub fn renamed(rel_path: &str, to: &str) -> String {
    let stem = stem_of(rel_path);
    let name_at = rel_path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let rest = &rel_path[name_at + stem.len()..];
    format!("{}{to}{rest}", &rel_path[..name_at])
}

/// The one name every file of a version carries, or `None` when it holds several
/// (an app that knew nothing of names uploaded the whole folder).
pub fn only_stem<'a>(rel_paths: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut paths = rel_paths.into_iter();
    let first = stem_of(paths.next()?);
    paths.all(|p| same_stem(stem_of(p), first)).then_some(first)
}

/// The title inside a ROM's name: "Chrono Trigger (USA) [!]" is "Chrono
/// Trigger". Two machines with different dumps meet by it.
pub fn title_of(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(if c == '_' { ' ' } else { c }),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        stem.trim().to_string()
    } else {
        out
    }
}

/// What the tags of a dump are made of: where it was sold and its languages.
const REGIONS: &[&str] = &[
    "usa",
    "europe",
    "japan",
    "world",
    "asia",
    "korea",
    "china",
    "taiwan",
    "hong kong",
    "australia",
    "brazil",
    "canada",
    "france",
    "germany",
    "italy",
    "spain",
    "netherlands",
    "sweden",
    "scandinavia",
    "uk",
    "u",
    "e",
    "j",
    "ue",
    "ju",
    "jue",
    "en",
    "fr",
    "de",
    "es",
    "it",
    "ja",
    "pt",
    "nl",
    "sv",
    "ko",
    "zh",
];

/// Whether the name carries a dump's tags: `(USA)`, `(Japan, En)`, `[!]`. Any
/// other bracket is a PC game's: a character's id, a date, a slot number.
pub fn looks_like_rom(stem: &str) -> bool {
    if stem.contains("[!]") {
        return true;
    }
    stem.split('(').skip(1).any(|rest| {
        rest.split_once(')').is_some_and(|(tag, _)| {
            tag.split([',', '+'])
                .all(|t| REGIONS.contains(&t.trim().to_lowercase().as_str()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_and_its_thumbnail_go_with_the_save() {
        for p in [
            "Chrono Trigger.srm",
            "Chrono Trigger.rtc",
            "libretro.snes9x/Chrono Trigger.state",
            "states/Chrono Trigger.state1",
            "states/Chrono Trigger.state12.png",
            "states/Chrono Trigger.state.auto",
            "states/Chrono Trigger.state.auto.png",
            "Chrono Trigger.srm.bak",
            "CHRONO TRIGGER.SRM",
        ] {
            assert!(belongs(p, "Chrono Trigger"), "{p}");
        }
    }

    /// As the emulators' own sources name them (1 Jan 2027).
    #[test]
    fn a_state_named_by_id_goes_with_its_game() {
        for (file, id) in [
            ("ULUS10160_1.03_0.ppst", "ULUS10160_1.03"),
            ("ULUS10160_1.03_0.jpg", "ULUS10160_1.03"),
            ("ULUS10160_1.03_12.undo.ppst", "ULUS10160_1.03"),
            ("ULUS10160_1.03_0.undo.jpg", "ULUS10160_1.03"),
            ("ULUS10160_1.03_0.name.txt", "ULUS10160_1.03"),
            ("SLUS-20312 (5B2C1F4A).01.p2s", "SLUS-20312 (5B2C1F4A)"),
            ("SLUS-20312 (5B2C1F4A).resume.p2s", "SLUS-20312 (5B2C1F4A)"),
            (
                "SLUS-20312 (5B2C1F4A).01.p2s.backup",
                "SLUS-20312 (5B2C1F4A)",
            ),
            ("SLUS-00594_1.sav", "SLUS-00594"),
            ("SLUS-00594_resume.sav", "SLUS-00594"),
            ("SLUS-00594_1.bak", "SLUS-00594"),
            ("HASH-9F1C22D04A7B6E10_2.sav", "HASH-9F1C22D04A7B6E10"),
            ("savestate_3.sav", "savestate"),
            ("0004000000030800.01.cst", "0004000000030800"),
            ("GALE01.s01", "GALE01"),
            ("sub/GALE01.S10", "GALE01"),
        ] {
            assert_eq!(id_of_state(file), Some(id), "{file}");
            assert_eq!(stem_of(file), id, "{file}");
            assert!(belongs(file, id), "{file}");
        }
        assert_eq!(
            renamed("SLUS-00594_1.sav", "SLUS-00595"),
            "SLUS-00595_1.sav"
        );
    }

    #[test]
    fn a_name_that_only_looks_like_a_states_stays_whole() {
        for (file, stem) in [
            // What they keep to undo a load, which is no game's.
            ("load_undo.ppst", "load_undo"),
            ("lastState.sav", "lastState"),
            ("undo.dtm", "undo"),
            // A PC game's, a cartridge's and a picture.
            ("autosave_1.sav", "autosave_1"),
            ("SAVE-1_2.sav", "SAVE-1_2"),
            ("Pokemon_2.sav", "Pokemon_2"),
            ("photo_1.jpg", "photo_1"),
            ("trip_2026.12_3.jpg", "trip_2026.12_3"),
            ("Level (2).01.p2s", "Level (2).01"),
            ("slot.01.cst", "slot.01"),
            ("Mega Man.s1", "Mega Man"),
        ] {
            assert_eq!(id_of_state(file), None, "{file}");
            assert_eq!(stem_of(file), stem, "{file}");
        }
    }

    /// The case the issue names.
    #[test]
    fn a_shorter_name_never_catches_a_longer_one() {
        for p in [
            "Mario Kart.srm",
            "Mario Kart.state1",
            "Mario.Kart.srm",
            "Super Mario.srm",
            "Mario (USA).srm",
        ] {
            assert!(!belongs(p, "Mario"), "{p}");
        }
        assert!(belongs("Mario.srm", "Mario"));
    }

    /// RetroArch can save next to the game, and most emulators do so by default.
    #[test]
    fn the_game_next_to_its_save_is_not_the_save() {
        for p in [
            "Tetris.gb",
            "roms/gb/Tetris.GB",
            "Tetris.zip",
            "Tetris.cue",
            "Tetris.chd",
        ] {
            assert!(!belongs(p, "Tetris"), "{p}");
        }
        for p in ["Tetris.srm", "Tetris.sav", "Tetris.state.png", "Tetris.bin"] {
            assert!(belongs(p, "Tetris"), "{p}");
        }
        assert!(is_disc_dump("psx/Crash.bin", 600 << 20));
        assert!(!is_disc_dump("dreamcast/Crazy Taxi.A1.bin", 128 << 10));
        assert!(!is_disc_dump("psx/Crash.state", 600 << 20));
    }

    #[test]
    fn dots_in_the_title_are_the_titles() {
        assert_eq!(stem_of("Mr. Do!.srm"), "Mr. Do!");
        assert_eq!(stem_of("Dr. Mario.state1.png"), "Dr. Mario");
        assert_eq!(stem_of("Vol.2.srm"), "Vol.2");
        assert_eq!(stem_of("cover.art.png"), "cover.art");
        assert_eq!(stem_of("noext"), "noext");
        assert_eq!(stem_of(".hidden"), ".hidden");
    }

    #[test]
    fn a_version_takes_the_name_the_other_machine_uses() {
        assert_eq!(
            renamed("states/CT (USA).state1.png", "CT (Europe)"),
            "states/CT (Europe).state1.png"
        );
        assert_eq!(renamed("CT (USA).srm", "CT"), "CT.srm");
        assert_eq!(only_stem(["a/X.srm", "b/x.state1"]), Some("X"));
        assert_eq!(only_stem(["X.srm", "Y.srm"]), None);
        assert_eq!(only_stem([]), None);
    }

    #[test]
    fn a_dumps_tags_are_not_the_title() {
        assert_eq!(title_of("Chrono Trigger (USA) [!]"), "Chrono Trigger");
        assert_eq!(title_of("Super_Metroid (Japan, USA)"), "Super Metroid");
        assert_eq!(title_of("(untitled)"), "(untitled)");
        for rom in [
            "Chrono Trigger (USA)",
            "Metroid (Japan, USA) (En) (Rev 1)",
            "Zelda (E) [b1]",
            "Kirby [!]",
        ] {
            assert!(looks_like_rom(rom), "{rom}");
        }
        for pc in [
            "autosave 1 - mike (75DB535A-4F20)",
            "MAP_EP_1 (2026-10-15_22-08)",
            "AutoSave[0]",
            "Campaign (2)",
            "[Example] Island",
        ] {
            assert!(!looks_like_rom(pc), "{pc}");
        }
        assert!(!looks_like_rom("autosave_1"));
        assert!(!looks_like_rom("Chrono Trigger"));
    }
}
