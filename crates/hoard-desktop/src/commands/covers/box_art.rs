//! Box art for an emulator's title, found by the serial its save folder starts
//! with: `emu-rpcs3-blus30443demonss005` is disc BLUS30443, Demon's Souls.
//!
//! No store sells these boxes, so they come from the databases the emulators'
//! own front ends read. GameTDB has PS3 covers by serial and region. For PSP
//! the Redump list names the disc (`ULUS-10466` is "Tekken 6 (USA) (En,...)")
//! and RetroArch's thumbnails have the box under that name. Both are only
//! linked to, like everything else in the cover cache.
//!
//! Of the titles people had with no art between 15 Aug and 7 Dec 2026, this
//! finds the box for 114 of 125 under RPCS3 and 28 of 42 under PPSSPP. Most of
//! the rest are PSN downloads, which neither database keeps.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use super::libretro::{self, Console};
use super::{fetch, Fetch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Platform {
    Ps3,
    Psp,
}

/// The emulator's platform and the disc's serial, upper case, for a title that
/// names one.
fn disc_of(slug: &str) -> Option<(Platform, String)> {
    let (platform, title) = match slug.strip_prefix("emu-rpcs3-") {
        Some(title) => (Platform::Ps3, title),
        None => (Platform::Psp, slug.strip_prefix("emu-ppsspp-")?),
    };
    serial(title).map(|s| (platform, s))
}

/// The serial a save folder's name starts with: four letters and five digits.
/// What follows is the game's own (`DEMONSS005`, `MYGHOST-AMK`, a date), with
/// or without a dash.
fn serial(title: &str) -> Option<String> {
    let b = title.as_bytes();
    let found = b.len() >= 9
        && b[..4].iter().all(u8::is_ascii_alphabetic)
        && b[4..9].iter().all(u8::is_ascii_digit);
    found.then(|| title[..9].to_ascii_uppercase())
}

/// The disc `slug` is a save or a state of, in the emulators that go by its serial, and
/// the console whose list has its name.
pub(super) fn numbered(slug: &str) -> Option<(&'static Console, String)> {
    let rest = slug.strip_prefix("emu-")?;
    let sony = [
        ("ppsspp-", &libretro::PSP),
        ("rpcs3-", &libretro::PS3),
        ("pcsx2-", &libretro::PS2),
        ("duckstation-", &libretro::PS1),
    ];
    for (emulator, console) in sony {
        if let Some(title) = rest.strip_prefix(emulator) {
            // `SLUS-20312` in PCSX2, `ULUS10160` in PPSSPP.
            return serial(&title.replacen('-', "", 1)).map(|s| (console, s));
        }
    }
    let title = rest.strip_prefix("dolphin-")?;
    let title = title.strip_prefix("wii-").unwrap_or(title);
    let id = title.split('-').next()?;
    if !matches!(id.len(), 4 | 6) || id == "states" {
        return None;
    }
    // The first letter is the console's: both keep their states in one folder.
    let console = match id.as_bytes()[0] {
        b'g' | b'd' => &libretro::GAMECUBE,
        b'r' | b's' => &libretro::WII,
        _ => return None,
    };
    Some((console, id.get(..4)?.to_ascii_uppercase()))
}

/// The box for `slug`'s disc. `Missing` for a title that names no disc, or
/// one neither database has.
pub(super) async fn box_art(slug: &str, dir: &Path) -> Fetch {
    let Some((platform, serial)) = disc_of(slug) else {
        return Fetch::Missing;
    };
    // An emulator keeps one folder per save slot, and Hoard one row per
    // folder: one person had 40 rows for BCUS98111. The search runs once.
    static FOUND: LazyLock<Mutex<HashMap<String, Option<String>>>> =
        LazyLock::new(Default::default);
    let known = FOUND.lock().unwrap().get(&serial).cloned();
    let url = match known {
        Some(Some(url)) => url,
        Some(None) => return Fetch::Missing,
        None => {
            let found = match platform {
                Platform::Ps3 => gametdb_cover(&serial).await,
                Platform::Psp => libretro::of_serial(&libretro::PSP, &serial, dir).await,
            };
            match found {
                Fetch::Bytes((bytes, url)) => {
                    FOUND.lock().unwrap().insert(serial, Some(url));
                    return Fetch::Bytes(bytes);
                }
                Fetch::Missing => {
                    FOUND.lock().unwrap().insert(serial, None);
                    return Fetch::Missing;
                }
                Fetch::Unavailable => return Fetch::Unavailable,
            }
        }
    };
    fetch(&url).await
}

// ---- PS3, GameTDB

/// GameTDB's regions to try for a serial, its own first. The third letter is
/// where the disc was sold: BLUS and NPUB are American, BLES European, BLJM
/// Japanese, BCAS Asian. A European disc is filed under its language, and not
/// always English: BLES00713 is only under ES.
fn gametdb_regions(serial: &str) -> &'static [&'static str] {
    match serial.as_bytes().get(2) {
        Some(b'U') => &["US", "EN"],
        Some(b'E') => &["EN", "FR", "DE", "ES", "IT", "US"],
        Some(b'J') => &["JA", "US"],
        Some(b'K') => &["KO", "ZH", "US"],
        Some(b'A' | b'H') => &["ZH", "US", "EN"],
        _ => &["US", "EN", "JA"],
    }
}

/// The box from GameTDB, the large scan (928x1080) where there is one, else
/// the 350 px one: six of the 31 boxes found for real titles had only that.
async fn gametdb_cover(serial: &str) -> Fetch<(Vec<u8>, String)> {
    let mut unsure = false;
    for region in gametdb_regions(serial) {
        for size in ["coverHQ", "coverM"] {
            let url = format!("https://art.gametdb.com/ps3/{size}/{region}/{serial}.jpg");
            match fetch(&url).await {
                Fetch::Bytes(bytes) => return Fetch::Bytes((bytes, url)),
                Fetch::Missing => {}
                Fetch::Unavailable => unsure = true,
            }
        }
    }
    if unsure {
        Fetch::Unavailable
    } else {
        Fetch::Missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_serial_is_read_off_the_front_of_the_save_folder() {
        let cases = [
            (
                "emu-rpcs3-blus30443demonss005",
                Some((Platform::Ps3, "BLUS30443")),
            ),
            (
                "emu-rpcs3-bcus98111-260212183001",
                Some((Platform::Ps3, "BCUS98111")),
            ),
            (
                "emu-rpcs3-bles0144620261003234146-04",
                Some((Platform::Ps3, "BLES01446")),
            ),
            (
                "emu-ppsspp-ulus10466myghost-amk",
                Some((Platform::Psp, "ULUS10466")),
            ),
            (
                "emu-ppsspp-npug80325data00",
                Some((Platform::Psp, "NPUG80325")),
            ),
            // Its save states, which a game may have with no save at all.
            (
                "emu-ppsspp-ulus10160-1-03-states",
                Some((Platform::Psp, "ULUS10160")),
            ),
            (
                "emu-rpcs3-blus30443-states",
                Some((Platform::Ps3, "BLUS30443")),
            ),
            // Not a disc: a folder PPSSPP keeps beside the saves, a Switch
            // title, an emulator with no serials.
            ("emu-ppsspp-stversions", None),
            ("emu-eden-0100f2c0115b6000", None),
            ("emu-rpcs3", None),
            ("emu-dolphin-title", None),
        ];
        for (slug, want) in cases {
            let got = disc_of(slug);
            let want = want.map(|(p, s)| (p, s.to_string()));
            assert_eq!(got, want, "{slug}");
        }
    }

    #[test]
    fn an_emulators_game_says_which_disc_it_is_and_in_which_list() {
        let cases = [
            ("emu-ppsspp-ulus10160-1-03-states", "psp", "ULUS10160"),
            ("emu-rpcs3-blus30443demonss005", "ps3", "BLUS30443"),
            ("emu-pcsx2-slus-20312-5b2c1f4a-states", "ps2", "SLUS20312"),
            ("emu-duckstation-slus-00594-states", "psx", "SLUS00594"),
            ("emu-dolphin-gale01-states", "gc", "GALE"),
            ("emu-dolphin-rsbe01-states", "wii", "RSBE"),
            ("emu-dolphin-wii-rsbe", "wii", "RSBE"),
        ];
        for (slug, dir, serial) in cases {
            let (console, got) = numbered(slug).expect(slug);
            assert_eq!((console.dir(), got.as_str()), (dir, serial), "{slug}");
        }
        for slug in [
            "emu-ppsspp",
            "emu-ppsspp-states",
            "emu-dolphin-states",
            "emu-dolphin",
            "emu-citra-0004000000033500-states",
            "emu-psp-tekken-6",
            "hades",
        ] {
            assert!(numbered(slug).is_none(), "{slug}");
        }
    }

    #[test]
    fn a_disc_is_looked_for_in_its_own_region_first() {
        assert_eq!(gametdb_regions("BLUS30443")[0], "US");
        assert_eq!(gametdb_regions("NPUB30648")[0], "US");
        assert_eq!(gametdb_regions("BLES00713")[0], "EN");
        assert!(gametdb_regions("BLES00713").contains(&"ES"));
        assert_eq!(gametdb_regions("BLJM60200")[0], "JA");
        assert_eq!(gametdb_regions("BCAS20175")[0], "ZH");
    }
}
