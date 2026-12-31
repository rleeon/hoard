//! Google Play, for a phone's games: the name, the icon and the wide picture of the
//! game's own page there. Asked for by the game's package, so never another game's.
//! A game that goes by its name in the account has here the package the phone said it is.
//!
//! The name is what finds the poster in the other stores. Before it they were asked for
//! the slug, `android com studio game`, and every phone game was left with its icon.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use image::imageops::FilterType;
use serde_json::Value;

use super::{fetch, limited_reader, Fetch, STORE_TIMEOUT};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Page {
    pub(super) name: String,
    maker: Option<String>,
    /// 512 px square, whole, where the phone's own copy has the corners off.
    pub(super) icon: Option<String>,
    /// 1024x500.
    pub(super) wide: Option<String>,
}

/// The games of a phone that go by their name in the account, with the slug the phone
/// has them by (`LookField::App`). It is what tells a phone's game from a computer's:
/// their names do not. Rust, looked for here, was its companion app, Rust+.
static PHONES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

pub(super) fn learn(games: HashMap<String, String>) {
    *PHONES.lock().unwrap() = games;
}

/// `slug` as the phone that plays it has it. `None` for a computer's game.
pub(super) fn on_phone(slug: &str) -> Option<String> {
    if slug.starts_with("android-") {
        return Some(slug.to_string());
    }
    PHONES.lock().unwrap().get(slug).cloned()
}

/// Whether the file `name` of the covers folder is of a phone's game.
pub(super) fn is_of_a_phone_game(name: &str) -> bool {
    let slug = name.strip_prefix("slug-").and_then(|n| n.split('_').next());
    slug.and_then(on_phone).is_some()
}

/// The page of the phone game `slug`. [`Fetch::Missing`] for any other game's.
pub(super) async fn page(slug: &str) -> Fetch<Page> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Option<Page>>>> = LazyLock::new(Default::default);
    let Some(slug) = on_phone(slug) else {
        return Fetch::Missing;
    };
    let slug = slug.as_str();
    let rest = slug.trim_start_matches("android-");
    // The cover and the background both ask, and the page is big.
    let known = KNOWN.lock().unwrap().get(slug).cloned();
    let page = match known {
        Some(page) => page,
        None => {
            // A slug has lost the capitals and the `_` a package may have. The phone knows
            // them, and a computer asks.
            let (app, guess) = match app_here(slug).await {
                Some(app) => (app, false),
                None => (rest.replace('-', "."), true),
            };
            let mut html = ask("details", &[("id", &app)]).await;
            if let (Fetch::Missing, true) = (&html, guess) {
                html = match ask("search", &[("q", &app), ("c", "apps")]).await {
                    Fetch::Bytes(found) => match spelled(&found, rest) {
                        Some(app) => ask("details", &[("id", app)]).await,
                        None => Fetch::Missing,
                    },
                    other => other,
                };
            }
            let page = match html {
                Fetch::Bytes(html) => read(&html),
                Fetch::Missing => None,
                Fetch::Unavailable => return Fetch::Unavailable,
            };
            KNOWN.lock().unwrap().insert(slug.to_string(), page.clone());
            page
        }
    };
    page.map_or(Fetch::Missing, Fetch::Bytes)
}

/// The package of the phone game `slug`, when this is the phone it is on.
#[cfg(target_os = "android")]
pub(super) async fn app_here(slug: &str) -> Option<String> {
    let slug = slug.to_string();
    let app = tokio::task::spawn_blocking(move || hoard_agent::bridge::app_of(&slug));
    app.await.ok()?.ok()?
}

#[cfg(not(target_os = "android"))]
pub(super) async fn app_here(_: &str) -> Option<String> {
    None
}

async fn ask(what: &str, query: &[(&str, &str)]) -> Fetch<String> {
    let at = match what {
        "search" => "https://play.google.com/store/search",
        _ => "https://play.google.com/store/apps/details",
    };
    let sent = reqwest::Client::new()
        .get(at)
        .query(query)
        .query(&[("hl", "en"), ("gl", "US")])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Ok(resp) = sent else {
        return Fetch::Unavailable;
    };
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Fetch::Missing;
    }
    if !resp.status().is_success() {
        return Fetch::Unavailable;
    }
    resp.text().await.map_or(Fetch::Unavailable, Fetch::Bytes)
}

/// The package in a page of results that `slug` was made from.
fn spelled<'a>(results: &'a str, slug: &str) -> Option<&'a str> {
    let package = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_';
    let ids = results.split("details?id=").skip(1);
    let mut ids = ids.map(|rest| rest.split(|c| !package(c)).next().unwrap_or_default());
    ids.find(|id| hoard_core::ids::slugify(id) == slug)
}

/// The page carries what it shows as one JSON list with no names in it, only places.
fn read(html: &str) -> Option<Page> {
    let data = html.split_once("key: 'ds:5'")?.1.split_once("data:")?.1;
    let data = serde_json::Deserializer::from_str(data)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let at = |path: &str| {
        let found = data.pointer(path)?.as_str()?;
        Some(found.to_string()).filter(|s| !s.is_empty())
    };
    let picture = |path: &str, size: &str| {
        at(path)
            .filter(|url| url.starts_with("https://play-lh.googleusercontent.com/"))
            .map(|url| format!("{url}={size}"))
    };
    Some(Page {
        name: at("/1/2/0/0")?,
        maker: at("/1/2/68/0"),
        icon: picture("/1/2/95/0/3/2", "s512-rj"),
        wide: picture("/1/2/96/0/3/2", "w1024-rj"),
    })
}

// ---- the poster it has where no store has one

const POSTER: (u32, u32) = (600, 900);
const BADGE: u32 = 216;
/// From the badge's foot to the poster's: over the state the shelf writes there, and
/// inside the square a small frame crops the poster to.
const BADGE_FOOT: u32 = 170;

/// The game's wide picture cut to a poster with its icon on it, or the icon alone when
/// that is all it has. His pick, 31-12-2026: the picture is what makes it a cover, and
/// the icon is what says whose when the cut takes the title.
pub(super) async fn poster(page: &Page) -> Fetch {
    let Some(icon) = &page.icon else {
        return Fetch::Missing;
    };
    let icon = match fetch(icon).await {
        Fetch::Bytes(bytes) => bytes,
        other => return other,
    };
    let wide = match &page.wide {
        Some(url) => match fetch(url).await {
            Fetch::Bytes(bytes) => bytes,
            Fetch::Missing => return Fetch::Bytes(icon),
            Fetch::Unavailable => return Fetch::Unavailable,
        },
        None => return Fetch::Bytes(icon),
    };
    let drawn = tokio::task::spawn_blocking(move || draw(&wide, &icon).unwrap_or(icon)).await;
    drawn.map_or(Fetch::Unavailable, Fetch::Bytes)
}

fn draw(wide: &[u8], icon: &[u8]) -> Option<Vec<u8>> {
    let wide = limited_reader(wide)?.decode().ok()?;
    let icon = limited_reader(icon)?.decode().ok()?;
    let (w, h) = (wide.width(), wide.height());
    let across = h * POSTER.0 / POSTER.1;
    if across == 0 || across > w {
        return None;
    }
    let mut art = wide
        .crop_imm(quiet_cut(&wide, across), 0, across, h)
        .resize_exact(POSTER.0, POSTER.1, FilterType::CatmullRom)
        .into_rgb8();
    let icon = icon
        .resize_exact(BADGE, BADGE, FilterType::CatmullRom)
        .into_rgba8();
    let (left, top) = ((POSTER.0 - BADGE) / 2, POSTER.1 - BADGE_FOOT - BADGE);
    for (x, y, px) in art.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 - left as f32, y as f32 - top as f32);
        // Its shadow falls a little under it and is gone 44 px out.
        let near = (1.0 - off_badge(dx, dy - 10.0) / 44.0).clamp(0.0, 1.0);
        let shade = 1.0 - 0.55 * near * near;
        let mut over = [0.0; 3];
        let mut solid = 0.0;
        if x >= left && y >= top && x < left + BADGE && y < top + BADGE {
            let [r, g, b, a] = icon.get_pixel(x - left, y - top).0;
            over = [r, g, b].map(f32::from);
            solid = f32::from(a) / 255.0 * (0.5 - off_badge(dx, dy)).clamp(0.0, 1.0);
        }
        for (under, over) in px.0.iter_mut().zip(over) {
            let dark = f32::from(*under) * shade;
            *under = (dark + (over - dark) * solid).round() as u8;
        }
    }
    super::encode(&image::DynamicImage::ImageRgb8(art)).map(|(bytes, _)| bytes)
}

/// How far (`x`, `y`) is outside the badge, from its corner; less than nothing inside.
fn off_badge(x: f32, y: f32) -> f32 {
    let half = BADGE as f32 / 2.0;
    let round = BADGE as f32 * 0.22;
    let from = |v: f32| (v + 0.5 - half).abs() - half + round;
    let (x, y) = (from(x), from(y));
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round
}

/// Where to cut `across` out of a wide picture: as near the middle as leaves both edges
/// on something plain. The middle itself went through the title, or through whoever is
/// in it, in more than half of 33 of them.
fn quiet_cut(wide: &image::DynamicImage, across: u32) -> u32 {
    const W: u32 = 256;
    const H: u32 = 125;
    let small = wide.resize_exact(W, H, FilterType::Triangle).into_luma8();
    let at = |x: u32, y: u32| f32::from(small.get_pixel(x.min(W - 1), y).0[0]);
    let busy: Vec<f32> = (0..W)
        .map(|x| {
            let step = |y| {
                (at(x, y + 1) - at(x, y - 1)).abs()
                    + (at(x + 1, y) - at(x.saturating_sub(1), y)).abs()
            };
            (1..H - 1).map(step).sum()
        })
        .collect();
    let mean = (busy.iter().sum::<f32>() / W as f32).max(1.0);
    let edge = |x: usize| busy[x - 1..=x + 1].iter().sum::<f32>() / 3.0;
    let cut = (across * W / wide.width()).max(1);
    let middle = (W.saturating_sub(cut) / 2) as f32;
    let cost = |x: u32| {
        let edges = edge(x as usize) + edge((x + cut - 1) as usize);
        edges / (2.0 * mean) + 0.35 * (x as f32 - middle).abs() / middle.max(1.0)
    };
    let quiet = (2..W.saturating_sub(cut + 1)).min_by(|a, b| cost(*a).total_cmp(&cost(*b)));
    let room = wide.width() - across;
    quiet.map_or(room / 2, |x| (x * wide.width() / W).min(room))
}

// ---- the same game under another name

/// What a name on Google Play says the game is, after what it is called. Steam's do it
/// too. Not `mobile`: Call of Duty: Mobile is no Call of Duty.
const PITCH: &[&str] = &[
    "action",
    "adventure",
    "arcade",
    "battle",
    "battles",
    "defence",
    "defense",
    "edition",
    "fighting",
    "fps",
    "game",
    "games",
    "idle",
    "mmo",
    "mmorpg",
    "moba",
    "multiplayer",
    "offline",
    "online",
    "pocket",
    "puzzle",
    "pvp",
    "racing",
    "rpg",
    "shooter",
    "shooting",
    "strategy",
    "survival",
    "td",
    "tower",
];
/// What a maker's name has that another shop leaves out.
const FIRM: &[&str] = &[
    "ab",
    "co",
    "corp",
    "entertainment",
    "game",
    "games",
    "gmbh",
    "inc",
    "interactive",
    "limited",
    "llc",
    "ltd",
    "mobile",
    "sa",
    "se",
    "studio",
    "studios",
    "the",
];

fn words(name: &str) -> Vec<String> {
    let words = name.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// `name` without its [`PITCH`], two words of it always left.
pub(super) fn without_pitch(name: &str) -> String {
    let mut words = words(name);
    while words.len() > 2 && words.last().is_some_and(|w| PITCH.contains(&w.as_str())) {
        words.pop();
    }
    words.join(" ")
}

impl Page {
    /// Whether another store's `name` may be this game: the same but for the pitch, or
    /// this name with more to its subtitle (`Cell to Singularity: Evolution` is Steam's
    /// `Cell to Singularity - Evolution Never Ends`). A number more is a sequel, and a
    /// subtitle where this one has none another game: `Plants vs. Zombies: Replanted`,
    /// `Battle for Neighborville`. Only with [`by`](Page::by) is it the game.
    pub(super) fn may_be(&self, name: &str) -> bool {
        if without_pitch(name) == without_pitch(&self.name) {
            return true;
        }
        let (own, theirs) = (words(&self.name), words(name));
        let numeral = |w: &String| {
            w.starts_with(|c: char| c.is_ascii_digit()) || w.chars().all(|c| "ivx".contains(c))
        };
        [": ", " - ", " – "].iter().any(|s| self.name.contains(s))
            && theirs.starts_with(&own)
            && !theirs[own.len()..].iter().any(numeral)
    }

    /// Whether one of `makers` made it.
    pub(super) fn by(&self, makers: &[String]) -> bool {
        let plain = |maker: &str| {
            let mut words = words(maker);
            words.retain(|w| !FIRM.contains(&w.as_str()));
            words.concat()
        };
        let own = plain(self.maker.as_deref().unwrap_or_default());
        makers.iter().map(|m| plain(m)).any(|theirs| {
            own.len().min(theirs.len()) >= 4
                && (own.starts_with(&theirs) || theirs.starts_with(&own))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_phone_says_that_a_game_is_a_phones() {
        let own = "android-com-bytro-supremacy1914";
        learn(HashMap::from([("supremacy-1914".into(), own.into())]));
        assert_eq!(on_phone("supremacy-1914").as_deref(), Some(own));
        assert_eq!(on_phone(own).as_deref(), Some(own));
        assert_eq!(on_phone("rust"), None);
        assert!(is_of_a_phone_game("slug-supremacy-1914_hero.jpg"));
        assert!(is_of_a_phone_game("slug-android-com-a-b_600x900.none"));
        assert!(!is_of_a_phone_game("slug-supremacy-1914-2_hero.jpg"));
        assert!(!is_of_a_phone_game("slug-rust_hero.jpg"));
        assert!(!is_of_a_phone_game("1145360_hero.jpg"));
    }

    fn named(name: &str, maker: &str) -> Page {
        Page {
            name: name.into(),
            maker: Some(maker.into()),
            icon: None,
            wide: None,
        }
    }

    #[test]
    fn a_name_with_its_pitch_is_the_same_game() {
        let rush = named("Kingdom Rush Tower Defense TD", "Ironhide S.A.");
        assert!(rush.may_be("Kingdom Rush  - Tower Defense"));
        assert!(!rush.may_be("Kingdom Rush Frontiers - Tower Defense"));
        assert!(rush.by(&["Ironhide Game Studio".into()]));
        let cell = named("Cell to Singularity: Evolution", "ComputerLunch");
        assert!(cell.may_be("Cell to Singularity - Evolution Never Ends"));
        assert!(cell.by(&["Computer Lunch".into()]));
    }

    #[test]
    fn another_game_of_the_series_is_not() {
        let duty = named("Call of Duty®: Mobile", "Activision Publishing, Inc.");
        assert!(!duty.may_be("Call of Duty®"));
        let plants = named("Plants vs. Zombies™", "EA");
        assert!(!plants.may_be("Plants vs. Zombies 2"));
        assert!(!plants.may_be("Plants vs. Zombies™: Replanted"));
        assert!(!named("Shadow of Death: Dark", "X").may_be("Shadow of Death: Dark II"));
        assert!(!named("Reigns", "Devolver").may_be("Reigns: Beyond"));
        let pool = named("8 Ball Pool", "Miniclip.com");
        assert!(!pool.may_be("8 Ball Pool: Play Together"));
        assert!(!pool.by(&["Red Suns Tech".into()]));
        assert!(!named("Anything", "").by(&[String::new()]));
    }

    #[test]
    fn a_package_gets_its_capitals_back() {
        let results = r#"<a href="/store/apps/details?id=com.other.game">
            <a href="/store/apps/details?id=com.and.games505.TerrariaPaid&amp;hl=en">
            <a href="/store/apps/details?id=com.ea.game.pvzfree_row">"#;
        let slug = "com-and-games505-terrariapaid";
        assert_eq!(
            spelled(results, slug),
            Some("com.and.games505.TerrariaPaid")
        );
        let slug = "com-ea-game-pvzfree-row";
        assert_eq!(spelled(results, slug), Some("com.ea.game.pvzfree_row"));
        assert_eq!(spelled(results, "com-nobody"), None);
    }

    fn png(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(at(x, y)));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_poster_is_the_picture_with_the_icon_on_it() {
        let wide = png(1024, 500, |_, _| [0, 0, 200]);
        let icon = png(512, 512, |_, _| [200, 0, 0]);
        let made = image::load_from_memory(&draw(&wide, &icon).unwrap()).unwrap();
        assert_eq!((made.width(), made.height()), POSTER);
        let made = made.into_rgb8();
        let foot = POSTER.1 - BADGE_FOOT;
        assert!(made.get_pixel(300, foot - BADGE / 2).0[0] > 180);
        assert!(made.get_pixel(300, 40).0[2] > 180);
        // Its corners are round: the picture shows there, in its shadow.
        let corner = made.get_pixel((POSTER.0 - BADGE) / 2 + 3, foot - 4).0;
        assert!(corner[2] > corner[0], "{corner:?}");
        // A small square frame takes the middle, and the icon is whole in it.
        assert!(foot < POSTER.1 - (POSTER.1 - POSTER.0) / 2);
        assert_eq!(draw(&png(100, 500, |_, _| [0; 3]), &icon), None);
    }

    #[test]
    fn the_cut_goes_round_what_is_drawn() {
        // A title from 420 to 700, which the cut from the middle (346 to 679) splits.
        let title = |x: u32, y: u32| (420..700).contains(&x) && y % 40 < 20;
        let wide = png(
            1024,
            500,
            |x, y| if title(x, y) { [255; 3] } else { [20; 3] },
        );
        let wide = image::load_from_memory(&wide).unwrap();
        let from = quiet_cut(&wide, 333);
        assert!(from <= 420 && from + 333 >= 700, "{from}");
        // Nothing to go round: the middle.
        let plain = image::load_from_memory(&png(1024, 500, |_, _| [9; 3])).unwrap();
        assert!(quiet_cut(&plain, 333).abs_diff(345) < 8);
    }

    fn listing(icon: &str, wide: &str) -> String {
        let mut game = vec![Value::Null; 97];
        game[0] = serde_json::json!(["Some Game"]);
        game[68] = serde_json::json!(["Some Maker"]);
        game[95] = serde_json::json!([[null, 2, [512, 512], [null, null, icon]]]);
        game[96] = serde_json::json!([[null, 2, [500, 1024], [null, null, wide]]]);
        let data = serde_json::json!([null, [null, null, game]]);
        format!("<script>AF_initDataCallback({{key: 'ds:5', hash: '9', data:{data}, sideChannel: {{}}}});</script>")
    }

    #[test]
    fn a_page_says_its_name_and_its_pictures() {
        let host = "https://play-lh.googleusercontent.com";
        let page = read(&listing(&format!("{host}/i"), &format!("{host}/w"))).unwrap();
        assert_eq!(page.name, "Some Game");
        assert_eq!(page.maker.as_deref(), Some("Some Maker"));
        assert_eq!(page.icon.unwrap(), format!("{host}/i=s512-rj"));
        assert_eq!(page.wide.unwrap(), format!("{host}/w=w1024-rj"));
    }

    #[test]
    fn a_picture_from_anywhere_else_is_not_asked_for() {
        let page = read(&listing(
            "https://example.com/i",
            "http://play-lh.googleusercontent.com/w",
        ));
        let page = page.unwrap();
        assert_eq!((page.icon, page.wide), (None, None));
        assert_eq!(read("<html>moved</html>"), None);
    }

    /// The places in [`read`] are Google's to move.
    #[tokio::test]
    #[ignore = "asks Google Play"]
    async fn the_page_still_reads() {
        let Fetch::Bytes(page) = page("android-com-bethsoft-falloutshelter").await else {
            panic!("no page");
        };
        assert_eq!(page.name, "Fallout Shelter");
        assert!(page.maker.is_some());
        for url in [page.icon, page.wide] {
            assert!(matches!(
                super::super::fetch(&url.unwrap()).await,
                Fetch::Bytes(_)
            ));
        }
    }

    #[tokio::test]
    #[ignore = "asks Google Play and Steam"]
    async fn a_pitched_name_is_found_on_steam() {
        for (slug, id) in [
            ("android-com-computerlunch-evolution", Some(977400)),
            (
                "android-com-ironhidegames-android-kingdomrush",
                Some(246420),
            ),
            ("android-com-miniclip-eightballpool", None),
            ("android-com-ea-game-pvzfree-row", None),
        ] {
            let Fetch::Bytes(page) = page(slug).await else {
                panic!("no page for {slug}");
            };
            assert_eq!(super::super::phone_on_steam(&page).await, Ok(id), "{slug}");
        }
    }

    #[tokio::test]
    async fn only_a_phones_game_is_looked_for() {
        assert!(matches!(page("hades").await, Fetch::Missing));
    }
}
