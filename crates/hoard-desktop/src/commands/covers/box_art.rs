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
use std::sync::{Arc, LazyLock, Mutex};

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
                Platform::Psp => libretro_box(&serial, dir).await,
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

// ---- PSP, Redump and RetroArch

const REDUMP_PSP_URL: &str = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/redump/Sony%20-%20PlayStation%20Portable.dat";
const LIBRETRO_PSP_BOXES: &str = "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_Portable/master/Named_Boxarts/";

/// The Redump list is 1.3 MB and changes when a disc is dumped: a month.
const REDUMP_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);

/// How many names of the same game are tried before giving up on a box.
const MAX_NAMES: usize = 6;

#[derive(Default)]
struct Redump {
    /// Serial without its dash, upper case, to the disc's name.
    by_serial: HashMap<String, String>,
    /// A game's name before its first parenthesis, lower case, to every
    /// disc of it: the other regions to try when this one has no box.
    by_title: HashMap<String, Vec<String>>,
}

fn parse_redump(text: &str) -> Redump {
    let mut out = Redump::default();
    let mut name: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("game (") {
            name = None;
        } else if let Some(rest) = line.strip_prefix("name \"") {
            // The first name in a block is the game's; the rom's comes later
            // on its own `rom (` line, which this never sees.
            if name.is_none() {
                let n = rest.trim_end_matches('"').to_string();
                out.by_title
                    .entry(title_of(&n))
                    .or_default()
                    .push(n.clone());
                name = Some(n);
            }
        } else if let (Some(rest), Some(n)) = (line.strip_prefix("serial \""), &name) {
            for s in rest.trim_end_matches('"').split(',') {
                let key: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                if !key.is_empty() {
                    out.by_serial
                        .entry(key.to_ascii_uppercase())
                        .or_insert_with(|| n.clone());
                }
            }
        }
    }
    out
}

fn title_of(name: &str) -> String {
    name.split(" (")
        .next()
        .unwrap_or(name)
        .trim()
        .to_lowercase()
}

/// The names to look for a box under: the disc's own, then the same game's
/// other discs, American then European first, as those are the ones most
/// often scanned. "God of War - Ghost of Sparta (Europe) (En,Pl,Ru)" has no
/// box of its own; the American one does.
fn names_for(redump: &Redump, serial: &str) -> Vec<String> {
    let Some(own) = redump.by_serial.get(serial) else {
        return Vec::new();
    };
    let rank = |n: &str| {
        if n.contains("(USA") {
            0
        } else if n.contains("(Europe") {
            1
        } else {
            2
        }
    };
    let mut others: Vec<&String> = redump
        .by_title
        .get(&title_of(own))
        .map(|all| all.iter().filter(|n| *n != own).collect())
        .unwrap_or_default();
    others.sort_by_key(|n| rank(n));
    others.dedup();
    std::iter::once(own.clone())
        .chain(others.into_iter().cloned())
        .take(MAX_NAMES)
        .collect()
}

/// A name as RetroArch files its thumbnail: these characters can't be in a
/// file name on every system, so each is an underscore.
fn thumbnail_file(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect();
    format!("{safe}.png")
}

fn thumbnail_url(file: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(LIBRETRO_PSP_BOXES).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().push(file);
    Some(url.to_string())
}

/// The repository keeps one picture per game and links the other names to
/// it; served raw, a link is a few bytes of text naming the file it points to.
fn link_target(body: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(body).ok()?.trim();
    (body.len() < 512 && text.ends_with(".png") && !text.contains('/')).then_some(text)
}

async fn libretro_box(serial: &str, dir: &Path) -> Fetch<(Vec<u8>, String)> {
    let Some(redump) = load_redump(dir).await else {
        return Fetch::Unavailable;
    };
    let mut unsure = false;
    for name in names_for(&redump, serial) {
        let mut file = thumbnail_file(&name);
        // A link, then the picture: never more than one hop in this repository.
        for _ in 0..2 {
            let Some(url) = thumbnail_url(&file) else {
                break;
            };
            match fetch(&url).await {
                Fetch::Bytes(bytes) if bytes.starts_with(b"\x89PNG") => {
                    return Fetch::Bytes((bytes, url));
                }
                Fetch::Bytes(bytes) => match link_target(&bytes) {
                    Some(target) => file = target.to_string(),
                    None => break,
                },
                Fetch::Missing => break,
                Fetch::Unavailable => {
                    unsure = true;
                    break;
                }
            }
        }
    }
    if unsure {
        Fetch::Unavailable
    } else {
        Fetch::Missing
    }
}

/// The Redump list, from memory, else disk (while fresh), else the network,
/// else disk however old. Read only once a PSP title asks for its box.
async fn load_redump(dir: &Path) -> Option<Arc<Redump>> {
    static LOADED: tokio::sync::Mutex<Option<Arc<Redump>>> = tokio::sync::Mutex::const_new(None);
    let mut slot = LOADED.lock().await;
    if let Some(redump) = slot.as_ref() {
        return Some(redump.clone());
    }
    let cached = dir.join("redump-psp.dat");
    let fresh = tokio::fs::metadata(&cached)
        .await
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < REDUMP_TTL));
    let text = match fresh {
        true => tokio::fs::read_to_string(&cached).await.ok(),
        false => None,
    };
    let text = match text {
        Some(text) => text,
        None => match fetch(REDUMP_PSP_URL).await {
            Fetch::Bytes(body) => {
                let _ = tokio::fs::create_dir_all(dir).await;
                let _ = tokio::fs::write(&cached, &body).await;
                String::from_utf8_lossy(&body).into_owned()
            }
            Fetch::Missing | Fetch::Unavailable => tokio::fs::read_to_string(&cached).await.ok()?,
        },
    };
    let parsed = tokio::task::spawn_blocking(move || parse_redump(&text))
        .await
        .ok()?;
    let redump = Arc::new(parsed);
    *slot = Some(redump.clone());
    Some(redump)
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
    fn a_disc_is_looked_for_in_its_own_region_first() {
        assert_eq!(gametdb_regions("BLUS30443")[0], "US");
        assert_eq!(gametdb_regions("NPUB30648")[0], "US");
        assert_eq!(gametdb_regions("BLES00713")[0], "EN");
        assert!(gametdb_regions("BLES00713").contains(&"ES"));
        assert_eq!(gametdb_regions("BLJM60200")[0], "JA");
        assert_eq!(gametdb_regions("BCAS20175")[0], "ZH");
    }

    const DAT: &str = r#"clrmamepro (
	name "Sony - PlayStation Portable"
)

game (
	name "God of War - Ghost of Sparta (Europe) (En,Pl,Ru)"
	region "Europe"
	serial "UCES-01473"
	rom ( name "God of War - Ghost of Sparta (Europe) (En,Pl,Ru).iso" size 1 serial "UCES-01473" )
)
game (
	name "God of War - Ghost of Sparta (Japan)"
	serial "UCJS-10114"
)
game (
	name "God of War - Ghost of Sparta (USA) (En,Fr,Es)"
	serial "UCUS-98737, UCUS-98737GH"
)
game (
	name "God of War - Chains of Olympus (USA)"
	serial "UCUS-98705"
)
"#;

    #[test]
    fn a_disc_with_no_box_borrows_another_region_of_the_same_game() {
        let redump = parse_redump(DAT);
        assert_eq!(
            redump.by_serial.get("UCUS98737").map(String::as_str),
            Some("God of War - Ghost of Sparta (USA) (En,Fr,Es)")
        );
        assert!(redump.by_serial.contains_key("UCUS98737GH"));
        assert_eq!(
            names_for(&redump, "UCES01473"),
            [
                "God of War - Ghost of Sparta (Europe) (En,Pl,Ru)",
                "God of War - Ghost of Sparta (USA) (En,Fr,Es)",
                "God of War - Ghost of Sparta (Japan)",
            ]
        );
        assert!(names_for(&redump, "ULUS99999").is_empty());
    }

    #[test]
    fn a_thumbnail_is_addressed_as_retroarch_files_it() {
        assert_eq!(
            thumbnail_file("Ratchet & Clank - Size Matters (USA)"),
            "Ratchet _ Clank - Size Matters (USA).png"
        );
        assert_eq!(
            thumbnail_url("Tekken 6 (USA) (En,Fr).png").unwrap(),
            "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_Portable/master/Named_Boxarts/Tekken%206%20(USA)%20(En,Fr).png"
        );
        assert_eq!(
            link_target(b"Tekken 6 (USA) (En,Fr,De,Es,It,Ru).png"),
            Some("Tekken 6 (USA) (En,Fr,De,Es,It,Ru).png")
        );
        assert_eq!(link_target(b"\x89PNG\r\n"), None);
        assert_eq!(link_target(b"../elsewhere/x.png"), None);
    }
}
