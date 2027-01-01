//! Covers and wide art from SteamGridDB, with the person's own API key: the
//! account is only how they get one, every ask sends just the key. Without a
//! key nothing here is asked.
//!
//! Its art is made by its users, so a game can have dozens of covers: the one
//! taken is the best rated, still and in a poster's shape. Joke art, art that
//! flashes, and art marked adult (unless the person asked for it) stay out.

use serde_json::Value;

use super::{
    bare_name, edition_of, fetch, same_name, ArtPic, ArtStore, Fetch, PicKind, StoreGame,
    STORE_TIMEOUT,
};

const API: &str = "https://www.steamgriddb.com/api/v2";

/// Poster shapes: Steam's library capsule, GOG's cover, and the 2x capsule.
const COVER_SIZES: &str = "600x900,342x482,660x930";
/// Steam's library hero and its 2x.
const HERO_SIZES: &str = "1920x620,3840x1240";

/// How many of the games a search finds the shop asks for pictures of: two
/// asks each.
const SHOP_GAMES: usize = 4;

/// The `data` of an answer. `Err` when it could not be had for now (offline,
/// too many asks, the site down); `Ok(None)` when the answer is no, a key it
/// refuses included: asking again with the same key gets the same no.
async fn get(path: &str, key: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ()> {
    let sent = reqwest::Client::new()
        .get(format!("{API}{path}"))
        .bearer_auth(key)
        .query(query)
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Ok(resp) = sent else {
        return Err(());
    };
    let status = resp.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status == reqwest::StatusCode::REQUEST_TIMEOUT
        || status.is_server_error()
    {
        return Err(());
    }
    if !status.is_success() {
        return Ok(None);
    }
    let json: Value = resp.json().await.map_err(|_| ())?;
    Ok(json.get("data").cloned())
}

/// Whether the site takes `key`. `Err` when it could not be asked.
pub(super) async fn takes(key: &str) -> Result<bool, ()> {
    // Not something a header can carry, so not a key.
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Ok(false);
    }
    let sent = reqwest::Client::new()
        .get(format!("{API}/search/autocomplete/hoard"))
        .bearer_auth(key)
        .timeout(STORE_TIMEOUT)
        .send()
        .await
        .map_err(|_| ())?;
    accepted(sent.status())
}

fn accepted(status: reqwest::StatusCode) -> Result<bool, ()> {
    match status {
        s if s.is_success() => Ok(true),
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => Ok(false),
        _ => Err(()),
    }
}

#[derive(Debug)]
struct Found {
    id: u64,
    name: String,
    /// In seconds since 1970, and before that a negative number.
    released: Option<i64>,
}

/// Games named like `name`.
async fn search(name: &str, key: &str) -> Result<Vec<Found>, ()> {
    let path = format!("/search/autocomplete/{}", urlencode(name));
    Ok(games_of(get(&path, key, &[]).await?.as_ref()))
}

fn games_of(data: Option<&Value>) -> Vec<Found> {
    data.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let id = g.get("id")?.as_u64()?;
            let name = g.get("name")?.as_str()?.trim();
            let released = g.get("release_date").and_then(Value::as_i64);
            (!name.is_empty()).then(|| Found {
                id,
                name: name.to_string(),
                released,
            })
        })
        .collect()
}

/// A path segment: the search term goes in the path, not the query.
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Which of the games with the same name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Which {
    /// The one the site puts first, its most popular.
    First,
    /// The one that came out first. What an emulator plays is the old one: Tomb Raider
    /// on a PlayStation is not the one of 2013, nor Resident Evil 4 the one of 2023.
    Oldest,
}

/// The game called `want` (a [`bare_name`]), or failing that one whose name is
/// it plus edition words.
fn the_one(found: &[Found], want: &str, which: Which) -> Option<u64> {
    let mut named = found.iter().filter(|g| same_name(&g.name, want));
    let one = match which {
        Which::First => named.next(),
        Which::Oldest => named.min_by_key(|g| g.released.unwrap_or(i64::MAX)),
    };
    one.or_else(|| found.iter().find(|g| edition_of(&g.name, want)))
        .map(|g| g.id)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Grids,
    Heroes,
}

/// One game's pictures of `kind`, best rated first, as the site sorts them.
async fn images(kind: Kind, id: u64, key: &str, adult_ok: bool) -> Result<Vec<Value>, ()> {
    let (path, sizes) = match kind {
        Kind::Grids => ("grids", COVER_SIZES),
        Kind::Heroes => ("heroes", HERO_SIZES),
    };
    let query = [
        ("dimensions", sizes),
        ("types", "static"),
        ("mimes", "image/png,image/jpeg"),
        ("nsfw", if adult_ok { "any" } else { "false" }),
        ("humor", "false"),
        ("epilepsy", "false"),
    ];
    let data = get(&format!("/{path}/game/{id}"), key, &query).await?;
    Ok(allowed(data.as_ref(), adult_ok))
}

/// The pictures that may be shown: checked here as well, because the filter
/// is the site's and the promise is ours.
fn allowed(data: Option<&Value>, adult_ok: bool) -> Vec<Value> {
    data.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|img| adult_ok || !flag(img, "nsfw"))
        .filter(|img| !flag(img, "epilepsy") && !flag(img, "humor"))
        .filter(|img| url_of(img, "url").is_some())
        .cloned()
        .collect()
}

fn flag(img: &Value, key: &str) -> bool {
    img.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn url_of(img: &Value, key: &str) -> Option<String> {
    img.get(key)?
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
}

/// The best rated picture of `kind` of the game named exactly `name`, and
/// whether it is marked adult.
async fn best(
    kind: Kind,
    name: &str,
    which: Which,
    key: &str,
    adult_ok: bool,
) -> Fetch<(Vec<u8>, bool)> {
    let want = bare_name(name);
    if want.is_empty() {
        return Fetch::Missing;
    }
    let Ok(found) = search(name, key).await else {
        return Fetch::Unavailable;
    };
    let Some(id) = the_one(&found, &want, which) else {
        return Fetch::Missing;
    };
    let Ok(pictures) = images(kind, id, key, adult_ok).await else {
        return Fetch::Unavailable;
    };
    let Some(first) = pictures.first() else {
        return Fetch::Missing;
    };
    let Some(url) = url_of(first, "url") else {
        return Fetch::Missing;
    };
    match fetch(&url).await {
        Fetch::Bytes(bytes) => Fetch::Bytes((bytes, flag(first, "nsfw"))),
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
    }
}

pub(super) async fn cover(
    name: &str,
    which: Which,
    key: &str,
    adult_ok: bool,
) -> Fetch<(Vec<u8>, bool)> {
    best(Kind::Grids, name, which, key, adult_ok).await
}

pub(super) async fn hero(
    name: &str,
    which: Which,
    key: &str,
    adult_ok: bool,
) -> Fetch<(Vec<u8>, bool)> {
    best(Kind::Heroes, name, which, key, adult_ok).await
}

/// The games SteamGridDB has for `query`, for the shop, with their covers and
/// wide art.
pub(super) async fn games(query: &str, key: &str, adult_ok: bool) -> Vec<StoreGame> {
    let Ok(found) = search(query, key).await else {
        return Vec::new();
    };
    let asks = found
        .into_iter()
        .take(SHOP_GAMES)
        .map(|Found { id, name, .. }| async move {
            let (covers, heroes) = tokio::join!(
                images(Kind::Grids, id, key, adult_ok),
                images(Kind::Heroes, id, key, adult_ok)
            );
            let pictures: Vec<ArtPic> = covers
                .unwrap_or_default()
                .iter()
                .filter_map(|img| picture(img, PicKind::Cover))
                .chain(
                    heroes
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|img| picture(img, PicKind::Hero)),
                )
                .collect();
            StoreGame {
                name,
                id: format!("steamgriddb-{id}"),
                pictures,
            }
        });
    futures::future::join_all(asks)
        .await
        .into_iter()
        .filter(|g| !g.pictures.is_empty())
        .collect()
}

fn picture(img: &Value, kind: PicKind) -> Option<ArtPic> {
    let full = url_of(img, "url")?;
    let thumb = url_of(img, "thumb").unwrap_or_else(|| full.clone());
    let mut pic = ArtPic::new(kind, ArtStore::SteamGridDb, thumb, full);
    let side = |k: &str| img.get(k)?.as_u64().and_then(|v| u32::try_from(v).ok());
    pic.width = side("width");
    pic.height = side("height");
    Some(pic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_has_to_be_the_games_own() {
        let found = games_of(Some(&serde_json::json!([
            { "id": 1, "name": "Celeste 64: Fragments of the Mountain", "verified": true },
            { "id": 2, "name": "Celeste", "verified": true },
            { "id": 3, "name": "Celeste Classic", "verified": true },
        ])));
        let named = |name| the_one(&found, &bare_name(name), Which::First);
        assert_eq!(named("Celeste"), Some(2));
        assert_eq!(named("Celeste 2"), None);
        assert_eq!(named("celeste-classic"), Some(3));
    }

    #[test]
    fn an_emulator_plays_the_oldest_game_of_that_name() {
        let found = games_of(Some(&serde_json::json!([
            { "id": 1, "name": "Tomb Raider", "release_date": 1362441600 },
            { "id": 2, "name": "Tomb Raider" },
            { "id": 3, "name": "Tomb Raider", "release_date": 846374400 },
            { "id": 4, "name": "Tomb Raider: Anniversary", "release_date": -1 },
        ])));
        let which = |which| the_one(&found, &bare_name("Tomb Raider"), which);
        assert_eq!(which(Which::First), Some(1));
        assert_eq!(which(Which::Oldest), Some(3));
        // With no dates at all, the site's first.
        let undated = games_of(Some(&serde_json::json!([
            { "id": 7, "name": "Doom" }, { "id": 8, "name": "Doom" },
        ])));
        assert_eq!(the_one(&undated, "doom", Which::Oldest), Some(7));
    }

    #[test]
    fn adult_joke_and_flashing_art_stay_out() {
        let data = serde_json::json!([
            { "url": "https://cdn2.steamgriddb.com/grid/a.png", "nsfw": true, "humor": false, "epilepsy": false },
            { "url": "https://cdn2.steamgriddb.com/grid/b.png", "nsfw": false, "humor": true, "epilepsy": false },
            { "url": "https://cdn2.steamgriddb.com/grid/c.png", "nsfw": false, "humor": false, "epilepsy": true },
            { "url": "https://cdn2.steamgriddb.com/grid/d.png", "nsfw": false, "humor": false, "epilepsy": false,
              "thumb": "https://cdn2.steamgriddb.com/thumb/d.jpg", "width": 600, "height": 900 },
            { "url": "http://example.com/e.png", "nsfw": false }
        ]);
        let urls = |adult_ok| {
            allowed(Some(&data), adult_ok)
                .iter()
                .filter_map(|i| url_of(i, "url"))
                .collect::<Vec<_>>()
        };
        assert_eq!(urls(false), ["https://cdn2.steamgriddb.com/grid/d.png"]);
        assert_eq!(urls(true).len(), 2);
        let pic = picture(&data[3], PicKind::Cover).unwrap();
        assert_eq!(pic.thumb, "https://cdn2.steamgriddb.com/thumb/d.jpg");
        assert_eq!((pic.width, pic.height), (Some(600), Some(900)));
        assert_eq!(pic.store, ArtStore::SteamGridDb);
    }

    #[test]
    fn only_a_refusal_makes_a_key_bad() {
        use reqwest::StatusCode;
        assert_eq!(accepted(StatusCode::OK), Ok(true));
        assert_eq!(accepted(StatusCode::UNAUTHORIZED), Ok(false));
        assert_eq!(accepted(StatusCode::TOO_MANY_REQUESTS), Err(()));
        assert_eq!(accepted(StatusCode::BAD_GATEWAY), Err(()));
    }

    #[test]
    fn the_search_term_is_a_path_segment() {
        assert_eq!(
            urlencode("Baldur's Gate / 3"),
            "Baldur%27s%20Gate%20%2F%203"
        );
        assert_eq!(urlencode("沙"), "%E6%B2%99");
    }
}
