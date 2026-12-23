//! Visual novels, from VNDB: its API answers without a key, and its covers
//! are the official ones, mostly 600×900. Ren'Py games and the rest of what no
//! store sells were the letter tile before it (discussion #140, Dec 2026).
//!
//! Its search ranks loosely: without `searchrank`, "Katawa Shoujo" came back
//! with planetarian first. So the name has to be the game's own, as for the
//! other stores ([`super::same_name`], or another edition of it).
//!
//! Every image carries its users' rating of how sexual and how violent it is.
//! The ones rated adult only go through when the person said they are 18 or
//! over and asked for them (`Prefs::adult_art_shown`).

use serde_json::Value;

use super::{
    bare_name, edition_of, fetch, same_name, store_json, ArtPic, ArtStore, Fetch, PicKind,
    StoreGame, OTHER_STORE_GAMES, STORE_TIMEOUT,
};

const SEARCH_URL: &str = "https://api.vndb.org/kana/vn";

const FIELDS: &str = "title,titles.title,titles.latin,\
    image.url,image.dims,image.thumbnail,image.sexual,image.violence,\
    screenshots.url,screenshots.dims,screenshots.thumbnail,screenshots.sexual,screenshots.violence";

/// The novels VNDB finds for `name`, best first. `None` when it could not be
/// asked: no verdict either way.
async fn search(name: &str, results: usize) -> Option<Value> {
    let body = serde_json::json!({
        "filters": ["search", "=", name],
        "fields": FIELDS,
        "sort": "searchrank",
        "results": results,
    });
    let sent = reqwest::Client::new()
        .post(SEARCH_URL)
        .json(&body)
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    store_json(sent).await
}

/// Each rating is the average of votes from 0 to 2, and is read as the level
/// it rounds to: suggestive or explicit, or brutal, is adult. Saya no Uta's
/// cover sits at 0.47 and is not.
fn adult(image: &Value) -> bool {
    let rated = |key: &str| image.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    rated("sexual") >= 0.5 || rated("violence") >= 1.5
}

fn dims(image: &Value) -> Option<(u32, u32)> {
    let d = image.get("dims")?.as_array()?;
    let side = |i: usize| u32::try_from(d.get(i)?.as_u64()?).ok();
    Some((side(0)?, side(1)?))
}

fn https(image: &Value, key: &str) -> Option<String> {
    image
        .get(key)?
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
}

/// Every name a novel goes by: its main title and each release's, in their
/// own script and in latin letters.
fn names_of(vn: &Value) -> impl Iterator<Item = &str> {
    let titles = vn
        .get("titles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|t| [t.get("title"), t.get("latin")])
        .flatten();
    std::iter::once(vn.get("title"))
        .flatten()
        .chain(titles)
        .filter_map(Value::as_str)
}

/// The novel called `want` (a [`bare_name`]) in a search answer, or failing
/// that one whose name is it plus edition words.
fn the_one<'a>(found: &'a Value, want: &str) -> Option<&'a Value> {
    let results = found.get("results")?.as_array()?;
    results
        .iter()
        .find(|vn| names_of(vn).any(|n| same_name(n, want)))
        .or_else(|| {
            results
                .iter()
                .find(|vn| names_of(vn).any(|n| edition_of(n, want)))
        })
}

/// What may be shown of `image`, as (url, adult): nothing when it is rated
/// adult and that is not wanted.
fn shown(image: &Value, adult_ok: bool) -> Option<(String, bool)> {
    let is_adult = adult(image);
    if is_adult && !adult_ok {
        return None;
    }
    Some((https(image, "url")?, is_adult))
}

/// The vertical cover of the novel named exactly `name`, and whether it is
/// rated adult. A wide cover is no poster: left to the stores after this one.
pub(super) async fn cover(name: &str, adult_ok: bool) -> Fetch<(Vec<u8>, bool)> {
    let want = bare_name(name);
    if want.is_empty() {
        return Fetch::Missing;
    }
    let Some(found) = search(name, OTHER_STORE_GAMES).await else {
        return Fetch::Unavailable;
    };
    let pick = the_one(&found, &want)
        .and_then(|vn| vn.get("image"))
        .filter(|image| dims(image).is_some_and(|(w, h)| h > w))
        .and_then(|image| shown(image, adult_ok));
    match pick {
        Some((url, is_adult)) => with_flag(fetch(&url).await, is_adult),
        None => Fetch::Missing,
    }
}

/// The first wide screenshot of the novel named exactly `name` that may be
/// shown, for behind its page.
pub(super) async fn screenshot(name: &str, adult_ok: bool) -> Fetch<(Vec<u8>, bool)> {
    let want = bare_name(name);
    if want.is_empty() {
        return Fetch::Missing;
    }
    let Some(found) = search(name, OTHER_STORE_GAMES).await else {
        return Fetch::Unavailable;
    };
    let pick = the_one(&found, &want).and_then(|vn| {
        vn.get("screenshots")?
            .as_array()?
            .iter()
            .filter(|shot| dims(shot).is_some_and(|(w, h)| w > h))
            .find_map(|shot| shown(shot, adult_ok))
    });
    match pick {
        Some((url, is_adult)) => with_flag(fetch(&url).await, is_adult),
        None => Fetch::Missing,
    }
}

fn with_flag(got: Fetch, adult: bool) -> Fetch<(Vec<u8>, bool)> {
    match got {
        Fetch::Bytes(bytes) => Fetch::Bytes((bytes, adult)),
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
    }
}

/// The novels VNDB has for `query`, for the shop: the cover and the
/// screenshots of each, without what is rated adult unless it is wanted.
pub(super) async fn games(query: &str, adult_ok: bool) -> Vec<StoreGame> {
    match search(query, OTHER_STORE_GAMES).await {
        Some(found) => games_in(&found, adult_ok),
        None => Vec::new(),
    }
}

fn games_in(found: &Value, adult_ok: bool) -> Vec<StoreGame> {
    let picture = |image: &Value, kind: PicKind| {
        let (full, _) = shown(image, adult_ok)?;
        let thumb = https(image, "thumbnail").unwrap_or_else(|| full.clone());
        let mut pic = ArtPic::new(kind, ArtStore::Vndb, thumb, full);
        if let Some((w, h)) = dims(image) {
            pic.width = Some(w);
            pic.height = Some(h);
        }
        Some(pic)
    };
    let mut games = Vec::new();
    for vn in found
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = vn.get("title").and_then(Value::as_str).unwrap_or("").trim();
        let Some(id) = vn.get("id").and_then(Value::as_str) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let mut pictures: Vec<ArtPic> = vn
            .get("image")
            .filter(|image| dims(image).is_some_and(|(w, h)| h > w))
            .and_then(|image| picture(image, PicKind::Cover))
            .into_iter()
            .collect();
        pictures.extend(
            vn.get("screenshots")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|shot| picture(shot, PicKind::Shot)),
        );
        if !pictures.is_empty() {
            games.push(StoreGame {
                name: name.to_string(),
                id: format!("vndb-{id}"),
                pictures,
            });
        }
    }
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> Value {
        serde_json::json!({ "results": [
            { "id": "v34", "title": "planetarian ~Chiisana Hoshi no Yume~",
              "titles": [{ "title": "planetarian", "latin": null }],
              "image": { "url": "https://t.vndb.org/cv/96/75896.jpg", "dims": [600, 900],
                         "thumbnail": "https://t.vndb.org/cv.t/96/75896.jpg", "sexual": 0, "violence": 0 },
              "screenshots": [] },
            { "id": "v2", "title": "Saya no Uta",
              "titles": [{ "title": "沙耶の唄", "latin": "Saya no Uta" }],
              "image": { "url": "https://t.vndb.org/cv/1.jpg", "dims": [660, 936], "sexual": 0.47, "violence": 0 },
              "screenshots": [
                { "url": "https://t.vndb.org/sf/1.jpg", "dims": [800, 600], "sexual": 2, "violence": 0 },
                { "url": "https://t.vndb.org/sf/2.jpg", "dims": [800, 600], "sexual": 0, "violence": 2 },
                { "url": "https://t.vndb.org/sf/3.jpg", "dims": [800, 600], "sexual": 0.08, "violence": 1 }
              ] },
            { "id": "v9", "title": "Saya no Uta - Derangement",
              "image": { "url": "https://t.vndb.org/cv/9.jpg", "dims": [249, 400], "sexual": 0.71, "violence": 0 },
              "screenshots": [] }
        ]})
    }

    #[test]
    fn only_the_games_own_name_picks_it() {
        let found = answer();
        // Search ranked planetarian first for "Katawa Shoujo": it is not taken.
        assert!(the_one(&found, &bare_name("Katawa Shoujo")).is_none());
        let saya = the_one(&found, &bare_name("Saya no Uta")).unwrap();
        assert_eq!(saya["id"], "v2");
        // Any release's title counts, in latin letters or its own script.
        assert_eq!(
            the_one(&found, &bare_name("planetarian")).unwrap()["id"],
            "v34"
        );
        assert_eq!(the_one(&found, &bare_name("沙耶の唄")).unwrap()["id"], "v2");
    }

    #[test]
    fn adult_images_stay_out_unless_asked_for() {
        let found = answer();
        let saya = the_one(&found, &bare_name("Saya no Uta")).unwrap();
        // 0.47 rounds to safe.
        assert_eq!(shown(&saya["image"], false).map(|s| s.1), Some(false));
        let shots: Vec<_> = saya["screenshots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| shown(s, false).is_some())
            .collect();
        assert_eq!(shots, [false, false, true]);
        let derangement = &found["results"][2]["image"];
        assert!(shown(derangement, false).is_none());
        assert_eq!(shown(derangement, true).map(|s| s.1), Some(true));
    }

    /// VNDB itself. `cargo test -p hoard-desktop -- --ignored vndb_answers`.
    #[tokio::test]
    #[ignore = "asks VNDB over the network"]
    async fn vndb_answers_for_visual_novels_only() {
        let size = |f: &Fetch<(Vec<u8>, bool)>| match f {
            Fetch::Bytes((b, _)) => b.len(),
            Fetch::Missing => 0,
            Fetch::Unavailable => usize::MAX,
        };
        for name in ["Doki Doki Literature Club", "Katawa Shoujo"] {
            let got = size(&cover(name, false).await);
            assert!((10_000..usize::MAX).contains(&got), "{name}: {got}");
            let got = size(&screenshot(name, false).await);
            assert!(
                (10_000..usize::MAX).contains(&got),
                "{name} screenshot: {got}"
            );
        }
        assert_eq!(size(&cover("win64", false).await), 0);
    }

    #[test]
    fn the_shop_gets_what_may_be_shown() {
        let games = games_in(&answer(), false);
        let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
        // Derangement's only picture is adult: the game is left out.
        assert_eq!(
            names,
            ["planetarian ~Chiisana Hoshi no Yume~", "Saya no Uta"]
        );
        assert_eq!(games[1].pictures.len(), 2);
        assert_eq!(games[1].pictures[0].kind, PicKind::Cover);
        assert_eq!(games[1].pictures[1].full, "https://t.vndb.org/sf/3.jpg");
        assert_eq!(
            games[0].pictures[0].thumb,
            "https://t.vndb.org/cv.t/96/75896.jpg"
        );
        assert_eq!(games[0].pictures[0].height, Some(900));
        assert_eq!(games_in(&answer(), true).len(), 3);
    }
}
