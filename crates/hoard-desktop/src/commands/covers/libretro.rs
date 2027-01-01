//! Box art and screenshots of console games, from the pictures RetroArch's own
//! playlists use. They are filed by the game's full name in the Redump and
//! No-Intro lists ("Tekken 6 (USA) (En,...)"), so each console has a list to
//! find that name in: by the disc's serial, or by the title a save file has
//! (`emu-snes-chrono-trigger`, see `hoard_agent::filegroup`). Only linked to,
//! like everything else in the cover cache.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use hoard_core::ids::slugify;

use super::{fetch, Fetch};

const LISTS: &str = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/";
const THUMBNAILS: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";

/// The biggest list is 4 MB, and they change when a game is dumped: a month.
const LIST_TTL: Duration = Duration::from_secs(30 * 24 * 3600);

/// How long the lists stay in memory. A shelf asks for its covers together, and
/// then not again until there is a new game.
const KEPT_IN_MEMORY: Duration = Duration::from_secs(60);

/// How many names of the same game are tried before giving up on a picture.
const MAX_NAMES: usize = 6;

// ---- the consoles

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Console {
    /// Its names in a slug: the folders a front end keeps its saves in.
    dirs: &'static [&'static str],
    /// Its name in RetroArch's lists and pictures.
    name: &'static str,
    from: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    NoIntro,
    Redump,
    /// Arcade boards, saved under the name of the set (`mslug`).
    FbNeo,
}

impl Source {
    fn dir(self) -> &'static str {
        match self {
            Source::NoIntro => "no-intro",
            Source::Redump => "redump",
            Source::FbNeo => "fbneo-split",
        }
    }
}

#[cfg(test)]
impl Console {
    pub(super) fn dir(&self) -> &'static str {
        self.dirs[0]
    }
}

const fn console(dirs: &'static [&'static str], name: &'static str, from: Source) -> Console {
    Console { dirs, name, from }
}

pub(super) static PSP: Console = console(&["psp"], "Sony - PlayStation Portable", Source::Redump);
pub(super) static PS1: Console = console(&["psx"], "Sony - PlayStation", Source::Redump);
pub(super) static PS2: Console = console(&["ps2"], "Sony - PlayStation 2", Source::Redump);
pub(super) static PS3: Console = console(&["ps3"], "Sony - PlayStation 3", Source::Redump);
pub(super) static GAMECUBE: Console = console(&["gc"], "Nintendo - GameCube", Source::Redump);
pub(super) static WII: Console = console(&["wii"], "Nintendo - Wii", Source::Redump);

/// The most played first: a save with no console in its slug is looked for in the
/// first [`COMMON`] of them.
#[rustfmt::skip]
static CONSOLES: &[Console] = &[
    console(&["snes", "sfc"], "Nintendo - Super Nintendo Entertainment System", Source::NoIntro),
    console(&["gba", "gb2players"], "Nintendo - Game Boy Advance", Source::NoIntro),
    console(&["gbc"], "Nintendo - Game Boy Color", Source::NoIntro),
    console(&["gb"], "Nintendo - Game Boy", Source::NoIntro),
    console(&["n64"], "Nintendo - Nintendo 64", Source::NoIntro),
    console(&["megadrive", "genesis"], "Sega - Mega Drive - Genesis", Source::NoIntro),
    console(&["nes"], "Nintendo - Nintendo Entertainment System", Source::NoIntro),
    console(&["nds"], "Nintendo - Nintendo DS", Source::NoIntro),
    console(&["psx"], "Sony - PlayStation", Source::Redump),
    console(&["psp"], "Sony - PlayStation Portable", Source::Redump),
    console(&["fds"], "Nintendo - Family Computer Disk System", Source::NoIntro),
    console(&["satellaview"], "Nintendo - Satellaview", Source::NoIntro),
    console(&["n64dd"], "Nintendo - Nintendo 64DD", Source::NoIntro),
    console(&["virtualboy"], "Nintendo - Virtual Boy", Source::NoIntro),
    console(&["pokemini"], "Nintendo - Pokemon Mini", Source::NoIntro),
    console(&["sg1000", "sg-1000"], "Sega - SG-1000", Source::NoIntro),
    console(&["mastersystem"], "Sega - Master System - Mark III", Source::NoIntro),
    console(&["gamegear"], "Sega - Game Gear", Source::NoIntro),
    console(&["sega32x"], "Sega - 32X", Source::NoIntro),
    console(&["segacd", "megacd"], "Sega - Mega-CD - Sega CD", Source::Redump),
    console(&["saturn"], "Sega - Saturn", Source::Redump),
    console(&["dreamcast"], "Sega - Dreamcast", Source::Redump),
    console(&["pcengine", "tg16"], "NEC - PC Engine - TurboGrafx 16", Source::NoIntro),
    console(&["pcenginecd"], "NEC - PC Engine CD - TurboGrafx-CD", Source::Redump),
    console(&["supergrafx"], "NEC - PC Engine SuperGrafx", Source::NoIntro),
    console(&["pcfx"], "NEC - PC-FX", Source::Redump),
    console(&["ngp"], "SNK - Neo Geo Pocket", Source::NoIntro),
    console(&["ngpc"], "SNK - Neo Geo Pocket Color", Source::NoIntro),
    console(&["neogeocd"], "SNK - Neo Geo CD", Source::Redump),
    console(&["wswan", "wonderswan"], "Bandai - WonderSwan", Source::NoIntro),
    console(&["wswanc", "wonderswancolor"], "Bandai - WonderSwan Color", Source::NoIntro),
    console(&["lynx"], "Atari - Lynx", Source::NoIntro),
    console(&["jaguar"], "Atari - Jaguar", Source::NoIntro),
    console(&["atari2600"], "Atari - 2600", Source::NoIntro),
    console(&["atari5200"], "Atari - 5200", Source::NoIntro),
    console(&["atari7800"], "Atari - 7800", Source::NoIntro),
    console(&["atarist"], "Atari - ST", Source::NoIntro),
    console(&["colecovision"], "Coleco - ColecoVision", Source::NoIntro),
    console(&["intellivision"], "Mattel - Intellivision", Source::NoIntro),
    console(&["msx", "msx1"], "Microsoft - MSX", Source::NoIntro),
    console(&["msx2"], "Microsoft - MSX2", Source::NoIntro),
    console(&["amiga500", "amiga1200"], "Commodore - Amiga", Source::NoIntro),
    console(&["c64"], "Commodore - 64", Source::NoIntro),
    console(&["x68000"], "Sharp - X68000", Source::NoIntro),
    console(&["3do"], "The 3DO Company - 3DO", Source::Redump),
    console(&["vectrex"], "GCE - Vectrex", Source::NoIntro),
    console(&["channelf"], "Fairchild - Channel F", Source::NoIntro),
    console(&["odyssey2"], "Magnavox - Odyssey2", Source::NoIntro),
    console(&["arcade", "mame", "fbneo", "neogeo"], "FBNeo - Arcade Games", Source::FbNeo),
];

const COMMON: usize = 9;

/// The console's part of a slug and the game's, for a console known here.
fn split(rest: &str) -> Option<(&'static Console, &str)> {
    CONSOLES.iter().find_map(|console| {
        console.dirs.iter().find_map(|dir| {
            let title = rest.strip_prefix(dir)?.strip_prefix('-')?;
            (!title.is_empty()).then_some((console, title))
        })
    })
}

/// The game `slug` names and the consoles it may be from. `None` for an emulator, or
/// for what one keeps under an id of its own: those are not titles.
fn asked(slug: &str) -> Option<(&'static [Console], &str)> {
    let rest = slug.strip_prefix("emu-").filter(|r| !r.is_empty())?;
    if let Some((console, title)) = split(rest) {
        return Some((std::slice::from_ref(console), title));
    }
    let of_an_emulator = hoard_agent::emulators::CATALOG.iter().any(|def| {
        rest.strip_prefix(def.id)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('-'))
    });
    (!of_an_emulator && !hoard_agent::anyps5::is_slug(slug)).then_some((&CONSOLES[..COMMON], rest))
}

// ---- the lists

#[derive(Default)]
struct List {
    /// Serial without its dash, upper case, to the disc's name. A Nintendo one goes by
    /// the four letters an emulator knows it by: `DL-DOL-GALE-USA` is `GALE`.
    by_serial: HashMap<String, String>,
    /// [`title_key`] to every release of the game.
    by_title: HashMap<String, Vec<String>>,
}

fn parse(text: &str) -> List {
    let mut out = List::default();
    let mut name: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("game (") {
            name = None;
        } else if let Some(rest) = line.strip_prefix("name \"") {
            // The first name in a block is the game's; the rom's comes later
            // on its own `rom (` line.
            if name.is_none() {
                let n = rest.trim_end_matches('"').to_string();
                out.add(title_key(&n), &n);
                name = Some(n);
            }
        } else if let (Some(rest), Some(n)) = (line.strip_prefix("serial \""), &name) {
            for s in rest.trim_end_matches('"').split(',') {
                let key: String = match nintendo_code(s.trim()) {
                    Some(code) => code.to_string(),
                    None => s.chars().filter(|c| c.is_ascii_alphanumeric()).collect(),
                };
                if !key.is_empty() {
                    out.by_serial
                        .entry(key.to_ascii_uppercase())
                        .or_insert_with(|| n.clone());
                }
            }
        } else if let (Some(rest), Some(n)) = (line.strip_prefix("rom ( name "), &name) {
            // `rom ( name mslug.zip ...`: an arcade set, which is what it is saved as.
            if let Some((set, _)) = rest.split_once(".zip ") {
                out.add(title_key(set), n);
            }
        }
    }
    out
}

impl List {
    fn add(&mut self, key: String, name: &str) {
        let names = self.by_title.entry(key).or_default();
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }

    /// The names to look for a disc's picture under: its own, then the game's other
    /// releases. "God of War - Ghost of Sparta (Europe) (En,Pl,Ru)" has no box of its
    /// own; the American one does.
    fn of_serial(&self, serial: &str) -> Vec<String> {
        let Some(own) = self.by_serial.get(serial) else {
            return Vec::new();
        };
        let mut names = self.of_title(own);
        names.retain(|n| n != own);
        names.insert(0, own.clone());
        names.truncate(MAX_NAMES);
        names
    }

    /// Every release of a title, the ones most often scanned first.
    fn of_title(&self, title: &str) -> Vec<String> {
        let mut names = self
            .by_title
            .get(&title_key(title))
            .cloned()
            .unwrap_or_default();
        names.sort_by_key(|n| rank(n));
        names.truncate(MAX_NAMES);
        names
    }
}

/// The game's code in a GameCube or Wii disc's serial.
fn nintendo_code(serial: &str) -> Option<&str> {
    let rest = serial.strip_prefix("DL-").unwrap_or(serial);
    let rest = rest
        .strip_prefix("DOL-")
        .or_else(|| rest.strip_prefix("RVL-"))?;
    rest.split('-').next().filter(|code| code.len() == 4)
}

/// A name in the lists the way it is written on the box: "Legend of Zelda, The -
/// Twilight Princess (USA)" is "The Legend of Zelda: Twilight Princess".
fn as_title(name: &str) -> String {
    const ARTICLES: &[&str] = &[
        "The", "A", "An", "El", "La", "Los", "Le", "Les", "Der", "Die", "Das", "Il",
    ];
    let title = name.split(" (").next().unwrap_or(name).trim();
    let mut parts = title.split(" - ").map(|part| match part.rsplit_once(", ") {
        Some((rest, article)) if ARTICLES.contains(&article) => format!("{article} {rest}"),
        _ => part.to_string(),
    });
    let main = parts.next().unwrap_or_default();
    let rest: Vec<_> = parts.collect();
    if rest.is_empty() {
        return main;
    }
    format!("{main}: {}", rest.join(" - "))
}

/// American and worldwide releases first, then European, then the rest; and after all
/// of them what was never sold like that.
fn rank(name: &str) -> u8 {
    const ODD: &[&str] = &[
        "(Beta",
        "(Proto",
        "(Demo",
        "(Sample",
        "(Pirate",
        "(Virtual Console",
        "(Aftermarket",
        "(Unl",
        "Collection)",
    ];
    let region = if name.contains("(USA") || name.contains("(World") {
        0
    } else if name.contains("(Europe") {
        1
    } else {
        2
    };
    let odd = ODD.iter().any(|mark| name.contains(mark));
    region + if odd { 3 } else { 0 }
}

/// What a title is told by, however it was written: "Legend of Zelda, The - A Link to
/// the Past (USA)" in the lists is "The Legend of Zelda - A Link to the Past" in many
/// a collection, and "Pokemon - Emerald Version" plain "Pokemon Emerald".
fn title_key(name: &str) -> String {
    let title = name.split(" (").next().unwrap_or(name);
    let slug = slugify(title);
    let words = slug.split('-').filter(|w| !matches!(*w, "the" | "version"));
    words.collect::<Vec<_>>().join("-")
}

/// A console's list, from memory, else disk (while fresh), else the network, else disk
/// however old.
async fn load(console: &'static Console, dir: &Path) -> Option<Arc<List>> {
    type Loaded = HashMap<&'static str, Arc<List>>;
    static LOADED: tokio::sync::Mutex<Option<Loaded>> = tokio::sync::Mutex::const_new(None);
    let mut slot = LOADED.lock().await;
    if let Some(list) = slot.as_ref().and_then(|all| all.get(console.name)) {
        return Some(list.clone());
    }
    let cached = dir.join(format!("list-{}.dat", slugify(console.name)));
    let fresh = tokio::fs::metadata(&cached)
        .await
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < LIST_TTL));
    let text = match fresh {
        true => tokio::fs::read_to_string(&cached).await.ok(),
        false => None,
    };
    let text = match text {
        Some(text) => text,
        None => match fetch(&list_url(console)?).await {
            Fetch::Bytes(body) => {
                let _ = tokio::fs::create_dir_all(dir).await;
                let _ = tokio::fs::write(&cached, &body).await;
                String::from_utf8_lossy(&body).into_owned()
            }
            Fetch::Missing | Fetch::Unavailable => tokio::fs::read_to_string(&cached).await.ok()?,
        },
    };
    let list = Arc::new(
        tokio::task::spawn_blocking(move || parse(&text))
            .await
            .ok()?,
    );
    if slot.is_none() {
        tokio::spawn(async {
            tokio::time::sleep(KEPT_IN_MEMORY).await;
            *LOADED.lock().await = None;
        });
    }
    slot.get_or_insert_default()
        .insert(console.name, list.clone());
    Some(list)
}

fn list_url(console: &Console) -> Option<String> {
    let mut url = reqwest::Url::parse(LISTS).ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push(console.from.dir())
        .push(&format!("{}.dat", console.name));
    Some(url.to_string())
}

// ---- the pictures

#[derive(Clone, Copy)]
pub(super) enum Picture {
    Box,
    /// The game being played.
    Screen,
}

impl Picture {
    fn dir(self) -> &'static str {
        match self {
            Picture::Box => "Named_Boxarts",
            Picture::Screen => "Named_Snaps",
        }
    }
}

/// A name as RetroArch files its picture: these characters can't be in a file name on
/// every system, so each is an underscore.
fn file_of(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect();
    format!("{safe}.png")
}

fn picture_url(console: &Console, picture: Picture, file: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(THUMBNAILS).ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push(&console.name.replace(' ', "_"))
        .push("master")
        .push(picture.dir())
        .push(file);
    Some(url.to_string())
}

/// The repository keeps one picture per game and links the other names to it; served
/// raw, a link is a few bytes of text naming the file it points to.
fn link_target(body: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(body).ok()?.trim();
    (body.len() < 512 && text.ends_with(".png") && !text.contains('/')).then_some(text)
}

/// The first of `names` with a picture, and where it was.
async fn first_picture(
    console: &Console,
    picture: Picture,
    names: Vec<String>,
) -> Fetch<(Vec<u8>, String)> {
    let mut unsure = false;
    for name in names {
        let mut file = file_of(&name);
        // A link, then the picture: never more than one hop in this repository.
        for _ in 0..2 {
            let Some(url) = picture_url(console, picture, &file) else {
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

/// What the game on the disc with this serial is called.
pub(super) async fn title_of_disc(
    console: &'static Console,
    serial: &str,
    dir: &Path,
) -> Fetch<String> {
    let Some(list) = load(console, dir).await else {
        return Fetch::Unavailable;
    };
    let name = list.by_serial.get(serial);
    name.map_or(Fetch::Missing, |name| Fetch::Bytes(as_title(name)))
}

/// The box of the disc with this serial.
pub(super) async fn of_serial(
    console: &'static Console,
    serial: &str,
    dir: &Path,
) -> Fetch<(Vec<u8>, String)> {
    match load(console, dir).await {
        Some(list) => first_picture(console, Picture::Box, list.of_serial(serial)).await,
        None => Fetch::Unavailable,
    }
}

/// The picture of the console game `slug` names. `Missing` too for a slug that names
/// none.
pub(super) async fn of_slug(slug: &str, picture: Picture, dir: &Path) -> Fetch {
    let Some((consoles, title)) = asked(slug) else {
        return Fetch::Missing;
    };
    for console in consoles {
        let Some(list) = load(console, dir).await else {
            return Fetch::Unavailable;
        };
        let names = list.of_title(title);
        // The first console with the game is the one: with no picture there, the same
        // name on another is a different game's.
        if !names.is_empty() {
            return match first_picture(console, picture, names).await {
                Fetch::Bytes((bytes, _)) => Fetch::Bytes(bytes),
                Fetch::Missing => Fetch::Missing,
                Fetch::Unavailable => Fetch::Unavailable,
            };
        }
    }
    Fetch::Missing
}

/// The title of a console game as words, to look it up by elsewhere.
pub(super) fn title_of(slug: &str) -> Option<&str> {
    asked(slug).map(|(_, title)| title)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let list = parse(DAT);
        assert_eq!(
            list.by_serial.get("UCUS98737").map(String::as_str),
            Some("God of War - Ghost of Sparta (USA) (En,Fr,Es)")
        );
        assert!(list.by_serial.contains_key("UCUS98737GH"));
        assert_eq!(
            list.of_serial("UCES01473"),
            [
                "God of War - Ghost of Sparta (Europe) (En,Pl,Ru)",
                "God of War - Ghost of Sparta (USA) (En,Fr,Es)",
                "God of War - Ghost of Sparta (Japan)",
            ]
        );
        assert!(list.of_serial("ULUS99999").is_empty());
    }

    #[test]
    fn a_disc_is_called_what_its_box_says() {
        for (name, title) in [
            (
                "Grand Theft Auto - Vice City Stories (USA)",
                "Grand Theft Auto: Vice City Stories",
            ),
            (
                "Legend of Zelda, The - Twilight Princess (Europe) (En,Fr)",
                "The Legend of Zelda: Twilight Princess",
            ),
            ("Tekken 6 (USA) (En,Ja)", "Tekken 6"),
            (
                "Ace Combat X - Skies, The - Two",
                "Ace Combat X: The Skies - Two",
            ),
            ("Ratchet, Clank (USA)", "Ratchet, Clank"),
        ] {
            assert_eq!(as_title(name), title);
        }
        let list = parse(
            "game (\n\tname \"Super Smash Bros. Melee (USA)\"\n\tserial \"DL-DOL-GALE-USA\"\n)\n\
             game (\n\tname \"Super Smash Bros. Brawl (USA)\"\n\tserial \"RVL-RSBE-USA-2\"\n)\n",
        );
        assert_eq!(list.by_serial["GALE"], "Super Smash Bros. Melee (USA)");
        assert_eq!(list.by_serial["RSBE"], "Super Smash Bros. Brawl (USA)");
        assert_eq!(nintendo_code("SLUS-20312"), None);
    }

    /// `cargo test -p hoard-desktop -- --ignored discs_have_a_name_and_a_box --nocapture`
    #[tokio::test]
    #[ignore = "asks the real lists and pictures"]
    async fn discs_have_a_name_and_a_box() {
        let tmp = tempfile::tempdir().unwrap();
        for slug in [
            "emu-ppsspp-ulus10160-1-03-states",
            "emu-rpcs3-blus30443demonss005",
            "emu-pcsx2-slus-20312-5b2c1f4a-states",
            "emu-duckstation-slus-00594-states",
            "emu-dolphin-gale01-states",
            "emu-dolphin-rsbe01-states",
        ] {
            let (console, serial) = super::super::box_art::numbered(slug).unwrap();
            let title = title_of_disc(console, &serial, tmp.path()).await;
            let Fetch::Bytes(title) = title else {
                panic!("{slug}: no title");
            };
            let boxed = super::super::box_art::box_art(slug, tmp.path()).await;
            assert!(matches!(boxed, Fetch::Bytes(_)), "{slug}: no box");
            eprintln!("{slug}: {title}");
        }
    }

    #[test]
    fn a_save_files_title_finds_the_game_however_it_was_written() {
        let list = parse(
            r#"
game (
	name "Legend of Zelda, The - A Link to the Past (Europe)"
	rom ( name "Legend of Zelda, The - A Link to the Past (Europe).sfc" size 1 )
)
game (
	name "Legend of Zelda, The - A Link to the Past (USA) (Virtual Console)"
)
game (
	name "Legend of Zelda, The - A Link to the Past (USA)"
)
game (
	name "Pokemon - Emerald Version (USA, Europe)"
)
game (
	name "Metal Slug - Super Vehicle-001"
	rom ( name mslug.zip size 1 crc AAAAAAAA )
)
"#,
        );
        assert_eq!(
            list.of_title("the-legend-of-zelda-a-link-to-the-past"),
            [
                "Legend of Zelda, The - A Link to the Past (USA)",
                "Legend of Zelda, The - A Link to the Past (Europe)",
                "Legend of Zelda, The - A Link to the Past (USA) (Virtual Console)",
            ]
        );
        assert_eq!(list.of_title("pokemon-emerald").len(), 1);
        assert_eq!(list.of_title("mslug"), ["Metal Slug - Super Vehicle-001"]);
        assert!(list.of_title("legend-of-zelda").is_empty());
    }

    #[test]
    fn only_a_games_title_is_looked_for() {
        let name = |slug| asked(slug).map(|(c, title)| (c[0].name, c.len(), title));
        let snes = "Nintendo - Super Nintendo Entertainment System";
        assert_eq!(
            name("emu-snes-chrono-trigger"),
            Some((snes, 1, "chrono-trigger"))
        );
        assert_eq!(
            name("emu-gbc-tetris-dx"),
            Some(("Nintendo - Game Boy Color", 1, "tetris-dx"))
        );
        // No console in it: any of the common ones.
        assert_eq!(
            name("emu-chrono-trigger"),
            Some((snes, COMMON, "chrono-trigger"))
        );
        for slug in [
            "emu-",
            "emu-pcsx2",
            "emu-retroarch-states",
            "emu-eden-0100f2c0115b6000",
            "emu-ps5-astro-bot",
            "chrono-trigger",
        ] {
            assert_eq!(name(slug), None, "{slug}");
        }
    }

    #[test]
    fn a_picture_is_addressed_as_retroarch_files_it() {
        assert_eq!(
            file_of("Ratchet & Clank - Size Matters (USA)"),
            "Ratchet _ Clank - Size Matters (USA).png"
        );
        assert_eq!(
            picture_url(&PSP, Picture::Box, "Tekken 6 (USA) (En,Fr).png").unwrap(),
            "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_Portable/master/Named_Boxarts/Tekken%206%20(USA)%20(En,Fr).png"
        );
        assert_eq!(
            list_url(&PSP).unwrap(),
            "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/redump/Sony%20-%20PlayStation%20Portable.dat"
        );
        assert_eq!(
            link_target(b"Tekken 6 (USA) (En,Fr,De,Es,It,Ru).png"),
            Some("Tekken 6 (USA) (En,Fr,De,Es,It,Ru).png")
        );
        assert_eq!(link_target(b"\x89PNG\r\n"), None);
        assert_eq!(link_target(b"../elsewhere/x.png"), None);
    }

    #[tokio::test]
    #[ignore = "asks GitHub for the lists and pictures over the network"]
    async fn console_games_have_a_box_and_a_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut without = Vec::new();
        for slug in [
            "emu-snes-chrono-trigger",
            "emu-snes-the-legend-of-zelda-a-link-to-the-past",
            "emu-gba-pokemon-emerald",
            "emu-gbc-tetris-dx",
            "emu-n64-super-mario-64",
            "emu-megadrive-sonic-the-hedgehog-2",
            "emu-nes-metroid",
            "emu-nds-new-super-mario-bros",
            "emu-psx-final-fantasy-vii",
            "emu-psx-metal-gear-solid",
            "emu-dreamcast-shenmue",
            "emu-saturn-panzer-dragoon-saga",
            "emu-arcade-mslug",
            // No console in the slug: whichever has it.
            "emu-golden-sun",
        ] {
            for picture in [Picture::Box, Picture::Screen] {
                if !matches!(of_slug(slug, picture, dir.path()).await, Fetch::Bytes(_)) {
                    without.push(format!("{slug} {}", picture.dir()));
                }
            }
        }
        assert!(without.is_empty(), "{without:?}");
    }
}
