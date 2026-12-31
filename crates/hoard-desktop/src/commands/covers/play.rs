//! Google Play, for a phone's games: the name, the icon and the wide picture of the
//! game's own page there. Asked for by the game's package, so never another game's.
//! Of one played on a phone that keeps no saves there is only the name, the one the
//! phone counts its hours under: then its page is the one called that ([`the_one`]).
//!
//! The name is what finds the poster in the other stores. Before it they were asked for
//! the slug, `android com studio game`, and every phone game was left with its icon.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use hoard_core::ids::slugify;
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

/// The games to look for by their name. The window says which: nothing else knows that
/// all there is of one is the hours another device counted.
static BY_NAME: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub(super) fn look_by_name(slug: &str) {
    BY_NAME.lock().unwrap().insert(slug.to_string());
}

/// Whether the file `name` of the covers folder is of a game that may have its art from
/// here.
pub(super) fn is_of_a_phone_game(name: &str) -> bool {
    let Some(game) = name.strip_prefix("slug-") else {
        return false;
    };
    let by_name = BY_NAME.lock().unwrap();
    let mut named = by_name.iter().filter_map(|slug| game.strip_prefix(slug));
    game.starts_with("android-") || named.any(|rest| rest.starts_with('_'))
}

/// The page of the phone game `slug`. [`Fetch::Missing`] for any other game's.
pub(super) async fn page(slug: &str) -> Fetch<Page> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Option<Page>>>> = LazyLock::new(Default::default);
    let package = slug.strip_prefix("android-");
    if package.is_none() && !BY_NAME.lock().unwrap().contains(slug) {
        return Fetch::Missing;
    }
    // The cover and the background both ask, and the page is big.
    let known = KNOWN.lock().unwrap().get(slug).cloned();
    let page = match known {
        Some(page) => page,
        None => {
            let html = match package {
                Some(package) => by_package(slug, package).await,
                None => by_name(slug).await,
            };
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

async fn by_package(slug: &str, package: &str) -> Fetch<String> {
    // A slug has lost the capitals and the `_` a package may have. The phone knows
    // them, and a computer asks.
    let (app, guess) = match app_here(slug).await {
        Some(app) => (app, false),
        None => (package.replace('-', "."), true),
    };
    match ask("details", &[("id", &app)]).await {
        Fetch::Missing if guess => {}
        html => return html,
    }
    match ask("search", &[("q", &app), ("c", "apps")]).await {
        Fetch::Bytes(found) => match spelled(&found, package) {
            Some(app) => ask("details", &[("id", app)]).await,
            None => Fetch::Missing,
        },
        other => other,
    }
}

async fn by_name(slug: &str) -> Fetch<String> {
    let query = slug.replace('-', " ");
    let found = match ask("search", &[("q", &query), ("c", "apps")]).await {
        Fetch::Bytes(found) => found,
        other => return other,
    };
    let games = listed(&found);
    // The one it is surest of goes on a card, out of the list, and only its page says
    // what it is called.
    let card = ids(&found)
        .next()
        .filter(|id| !games.iter().any(|(listed, _)| listed == id));
    let card = match card {
        Some(app) => match ask("details", &[("id", app)]).await {
            Fetch::Bytes(html) => read(&html).map(|page| (html, page.name)),
            Fetch::Missing => None,
            Fetch::Unavailable => return Fetch::Unavailable,
        },
        None => None,
    };
    let titles = card.iter().map(|(_, title)| title.as_str());
    let titles: Vec<&str> = titles
        .chain(games.iter().map(|(_, t)| t.as_str()))
        .collect();
    let Some(at) = the_one(&titles, slug) else {
        return Fetch::Missing;
    };
    match card {
        Some((html, _)) if at == 0 => Fetch::Bytes(html),
        card => {
            let at = at - usize::from(card.is_some());
            ask("details", &[("id", &games[at].0)]).await
        }
    }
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

/// The packages a page of results links to, in its order.
fn ids(results: &str) -> impl Iterator<Item = &str> {
    let package = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_';
    let links = results.split("details?id=").skip(1);
    links.map(move |rest| rest.split(|c| !package(c)).next().unwrap_or_default())
}

/// The package in a page of results that `slug` was made from.
fn spelled<'a>(results: &'a str, slug: &str) -> Option<&'a str> {
    ids(results).find(|id| slugify(id) == slug)
}

/// A page carries what it shows as JSON lists with no names in them, only places.
fn data(html: &str, key: &str) -> Option<Value> {
    let data = html.split_once(key)?.1.split_once("data:")?.1;
    let mut data = serde_json::Deserializer::from_str(data).into_iter::<Value>();
    data.next()?.ok()
}

/// The package and the title of each game in a page of results: `[["com.some.game",7],
/// …, …, "Some Game", …]`, as deep as the page has them that day.
fn listed(results: &str) -> Vec<(String, String)> {
    fn gather(at: &Value, into: &mut Vec<(String, String)>) {
        let Some(list) = at.as_array() else {
            return;
        };
        let app = list
            .first()
            .filter(|app| app.get(1) == Some(&Value::from(7)));
        let app = app.and_then(|app| app.get(0)?.as_str());
        match (app, list.get(3).and_then(Value::as_str)) {
            (Some(app), Some(title)) => into.push((app.to_string(), title.to_string())),
            _ => list.iter().for_each(|within| gather(within, into)),
        }
    }
    let mut games = Vec::new();
    if let Some(data) = data(results, "key: 'ds:4'") {
        gather(&data, &mut games);
    }
    games
}

/// What a title may call the game, the whole of it first. A phone writes `Supremacy 1914`
/// under the icon of `Supremacy 1914 - World War 1`.
fn callings(title: &str) -> [&str; 2] {
    let at = [": ", " - ", " – ", " — ", " | "].map(|mark| title.find(mark));
    let mut short = &title[..at.into_iter().flatten().min().unwrap_or(title.len())];
    while let Some((rest, last)) = short.rsplit_once(' ') {
        if !PITCH.contains(&last.to_lowercase().as_str()) {
            break;
        }
        short = rest;
    }
    [title, short]
}

/// Which of `titles` is the game `slug`: the one that is called just that, or the only
/// one that is without what it says of itself. `Supremacy: World War 3` and `Supremacy:
/// Call of War 1942` are both `supremacy`, so neither is.
fn the_one(titles: &[&str], slug: &str) -> Option<usize> {
    for calling in 0..2 {
        let is = |title: &&str| slugify(callings(title)[calling]) == slug;
        let first = titles.iter().position(is);
        if first.is_some() && (calling == 0 || titles.iter().filter(|t| is(t)).count() == 1) {
            return first;
        }
    }
    None
}

fn read(html: &str) -> Option<Page> {
    let data = data(html, "key: 'ds:5'")?;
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
    fn a_name_finds_its_game_and_no_other() {
        let titles = [
            "Supremacy 1914 - World War 1",
            "Supremacy: Call of War 1942",
            "Supremacy: World War 3",
            "Kingdom Rush Tower Defense TD",
            "Brawl Stars",
            "Brawl Stars: Fan Guide",
        ];
        let one = |slug| the_one(&titles, slug).map(|at| titles[at]);
        assert_eq!(one("supremacy-1914"), Some(titles[0]));
        assert_eq!(one("kingdom-rush"), Some(titles[3]));
        assert_eq!(one("brawl-stars"), Some(titles[4]));
        assert_eq!(one("supremacy"), None);
        assert_eq!(one("brawl"), None);
    }

    #[test]
    fn a_page_of_results_says_what_each_is_called() {
        let results = r#"<a href="/store/apps/details?id=com.on.card"></a><script>
            AF_initDataCallback({key: 'ds:4', hash: '6', data:[null,[[[[["com.a.one",7],
            [null,2],null,"One: The Game",null,"Strategy"]],[[["com.b.two",7],[null,2],null,
            "Two",null,"Board"]]],["com.c.three",7]]], sideChannel: {}});</script>"#;
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        let games = [two("com.a.one", "One: The Game"), two("com.b.two", "Two")];
        assert_eq!(listed(results), games);
        assert_eq!(ids(results).next(), Some("com.on.card"));
        assert!(listed("<html></html>").is_empty());
    }

    #[test]
    fn only_a_game_known_by_its_hours_is_looked_for_by_name() {
        look_by_name("some-phone-game");
        assert!(is_of_a_phone_game("slug-some-phone-game_hero.jpg"));
        assert!(is_of_a_phone_game("slug-android-com-a-b_600x900.none"));
        assert!(!is_of_a_phone_game("slug-some-phone-game-2_hero.jpg"));
        assert!(!is_of_a_phone_game("slug-hades_hero.jpg"));
        assert!(!is_of_a_phone_game("1145360_hero.jpg"));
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
    #[ignore = "asks Google Play"]
    async fn a_name_finds_the_page_the_package_does() {
        for (slug, package) in [
            ("supremacy-1914", "android-com-bytro-supremacy1914"),
            ("cell-to-singularity", "android-com-computerlunch-evolution"),
            ("clash-royale", "android-com-supercell-clashroyale"),
        ] {
            look_by_name(slug);
            let (Fetch::Bytes(found), Fetch::Bytes(own)) = (page(slug).await, page(package).await)
            else {
                panic!("no page for {slug}");
            };
            assert_eq!(found, own);
        }
        look_by_name("no-game-is-called-this-9471");
        let none = page("no-game-is-called-this-9471").await;
        assert!(matches!(none, Fetch::Missing));
    }

    #[tokio::test]
    async fn only_a_phones_game_is_looked_for() {
        assert!(matches!(page("hades").await, Fetch::Missing));
    }
}
