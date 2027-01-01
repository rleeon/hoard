//! Game cover-art cache.
//!
//! The UI shows each game's cover in the Library, the Dashboard grid and the
//! Map. Fetching it from a CDN on every paint adds network latency and breaks
//! offline, so we cache the bytes on disk under the app cache dir and serve
//! them from there. First sight of a given game downloads once; every
//! subsequent call (this session or a later launch) reads the local file. The
//! frontend receives the raw bytes as an `ArrayBuffer` (via
//! `tauri::ipc::Response`) and wraps them in an object URL: no base64 bloat,
//! no canvas-tainting cross-origin draws.
//!
//! **Covers are keyed by a [`CoverKey`], not by a Steam app id.** They used to
//! be a bare `u32`, which quietly meant "if it isn't on Steam it has no cover
//! and you can't even give it one": the pencil in `Cover.svelte` only appears
//! for a resolved id. That's 2,316 games in the Ludusavi catalog (10% of it),
//! Minecraft Java among them, plus every emulator. The key is now a string:
//! the app id for a Steam game, `slug-<game-slug>` for everything else. Cache
//! filenames for Steam games are unchanged, so no existing cache is orphaned.
//!
//! **Vertical art first.** A game cover is 2:3 by convention (that's what
//! Steam, GOG and the Epic launcher all show), and that's the shape the UI
//! frames. Steam publishes exactly that as `library_600x900_2x.jpg`; the old
//! `header.jpg` is a 460×215 landscape capsule, and framing it as a poster
//! center-crops ~70% of the art away. So we ask for the portrait first and
//! only fall back to the header when a game truly has no vertical art. Where
//! that portrait *lives* is the fiddly part: for newer store items the URL
//! is unguessable and has to be read out of the store's asset manifest; see
//! [`fetch_portrait`].
//!
//! Games with no Steam presence get their art from [`index_lookup`]: a small
//! `slug -> URL` index we host, pointing at each game's art on its own
//! publisher's CDN (Microsoft Store, GOG and so on). We host the *index*, never
//! the images: an index is a few KB of text we're free to publish, while a folder
//! of box art is redistributing somebody else's copyrighted work.
//!
//! A missing game, a 404, or being offline surfaces as an `Err`, which the
//! JS side catches and falls back to the initial-letter placeholder.
//!
//! Users can override any game's cover with a custom image stored locally.
//! Custom covers are saved as `{key}_custom.{ext}`, out of the cache
//! ([`own_dir`]), and take priority over any downloaded art; a custom
//! background, behind the game's page, as `{key}_custom_hero.{ext}`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use hoard_agent::looks::is_shop_picture;
use hoard_agent::names;
use hoard_core::ipc::LookPick;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

use steamgriddb::Which;

mod box_art;
mod libretro;
mod play;
mod steamgriddb;
mod vndb;
mod worn;

pub(crate) use worn::wear_looks;

const CUSTOM_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tiff", "tif"];

/// Which game a cover belongs to.
///
/// `Steam(id)` keeps the historic filenames (`{id}.jpg`, `{id}_600x900.jpg`),
/// so every cover cached by an older build is still a hit after this change.
/// `Slug(s)` is everything Steam doesn't know about (Minecraft Java, GOG
/// classics, emulators) and is where the hosted index comes in.
#[derive(Clone)]
enum CoverKey {
    Steam(u32),
    Slug(String),
}

impl CoverKey {
    /// The key the window addresses the game's art by (`coverKey` in `covers.ts`).
    fn raw(&self) -> String {
        match self {
            CoverKey::Steam(id) => id.to_string(),
            CoverKey::Slug(slug) => format!("slug-{slug}"),
        }
    }

    /// Parse the key the frontend sent. All-digits is a Steam app id; anything
    /// else is a slug, with the `slug-` prefix stripped. The prefix is what
    /// keeps the two apart: the catalog really does contain games slugged `2`
    /// and `3`, which would otherwise read as app ids.
    fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        if let Ok(id) = raw.parse::<u32>() {
            return Some(CoverKey::Steam(id));
        }
        let slug = raw.strip_prefix("slug-").unwrap_or(raw);
        if slug.is_empty() {
            return None;
        }
        Some(CoverKey::Slug(slug.to_string()))
    }

    /// Filename stem for this game's files in the cache dir. Sanitised because
    /// the slug reaches us from the frontend and ends up in a path: anything
    /// that isn't `[a-z0-9-_]` becomes `_`, so no key can walk out of the
    /// covers directory or collide with a Steam id.
    fn stem(&self) -> String {
        match self {
            CoverKey::Steam(id) => id.to_string(),
            CoverKey::Slug(slug) => {
                let safe: String = slug
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!("slug-{safe}")
            }
        }
    }
}

/// Every filename stem a game's files may be under, newest naming first.
///
/// The second entry is the bare Steam app id, which is what *all* covers were
/// filed under before keys existed. Without it this change would silently
/// orphan every cached cover on every machine, including the custom ones people
/// picked by hand, which is the kind of loss that reads as a bug.
async fn stems_for(app: &AppHandle, cover: &CoverKey) -> Vec<String> {
    let mut stems = vec![cover.stem()];
    if let CoverKey::Slug(slug) = cover {
        if let Some(id) = catalog_app_id(app, slug).await {
            stems.push(id.to_string());
        }
    }
    stems
}

/// The catalogue's Steam app id for a slug, asked of the service (see
/// [`crate::commands::catalog::game_facts`]).
async fn catalog_app_id(app: &AppHandle, slug: &str) -> Option<u32> {
    catalog_facts(app, slug).await.0
}

/// The name to look `slug` up by in the stores: the catalogue's, which keeps
/// the letters a slug loses (`viva-pi-ata` is Viva Piñata), else the slug's
/// words ([`search_name`]).
async fn store_name(app: &AppHandle, slug: &str) -> String {
    match catalog_facts(app, slug).await.1 {
        Some(name) if !name.trim().is_empty() => name,
        _ => search_name(slug),
    }
}

/// The catalogue's app id and name for a slug. Remembered for the session: a
/// shelf paint asks for dozens of covers, each with the same question.
async fn catalog_facts(app: &AppHandle, slug: &str) -> (Option<u32>, Option<String>) {
    type Known = HashMap<String, (Option<u32>, Option<String>)>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Default::default);
    if let Some(known) = KNOWN.lock().unwrap().get(slug) {
        return known.clone();
    }
    let state = app.state::<crate::state::AppState>();
    let facts = crate::commands::catalog::game_facts(&state, slug).await;
    let known = (facts.steam_app_id.map(|v| v as u32), facts.display_name);
    KNOWN
        .lock()
        .unwrap()
        .insert(slug.to_string(), known.clone());
    known
}

/// Which of a game's pictures a person picked one of their own for.
#[derive(Clone, Copy)]
enum Own {
    Cover,
    /// The wide art behind the page. Its name cannot be a cover's: those all
    /// end in `_custom`, whatever the slug.
    Background,
}

impl Own {
    fn from_flag(background: Option<bool>) -> Self {
        match background {
            Some(true) => Own::Background,
            _ => Own::Cover,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Own::Cover => "_custom",
            Own::Background => "_custom_hero",
        }
    }
}

/// Find a custom picture for the given game, returning its path if it
/// exists. Checks multiple image extensions since the user can pick any format.
fn find_custom(dir: &std::path::Path, stems: &[String], own: Own) -> Option<PathBuf> {
    for stem in stems {
        for ext in CUSTOM_EXTENSIONS {
            let path = dir.join(format!("{stem}{}.{ext}", own.suffix()));
            if path.exists() {
                return Some(path);
            }
        }
    }
    None
}

/// Returns the bytes of a game's cover image, reading from the on-disk cache.
/// Priority: the user's custom cover (`{key}_custom.*`), then the vertical
/// 2:3 art (`{key}_600x900.jpg`), then, for Steam games only, the landscape
/// capsule (`{key}.jpg`). Each tier downloads and persists on first miss.
///
/// `size` is the longer side of the frame the art will fill, in device pixels.
/// Most frames are list icons of 32 to 74 px, and the webview keeps every image
/// decoded at its own resolution, not the frame's: a 600×900 cover costs 2.2 MB
/// of memory whether it is drawn as a poster or as a 36 px square. With a size,
/// the answer is a copy scaled to the first of [`SIZES`] that covers the frame.
///
/// `icon` asks for the phone's own icon of the game, which needs no store: what the
/// frame shows while they cannot be asked.
#[tauri::command]
pub async fn cover_bytes(
    app: tauri::AppHandle,
    key: String,
    size: Option<u32>,
    icon: Option<bool>,
) -> Result<Response, String> {
    let cover = CoverKey::parse(&key).ok_or_else(|| format!("cover: bad key {key:?}"))?;
    if icon == Some(true) {
        let icon = app_icon(&cover).await.map(Response::new);
        return icon.ok_or_else(|| format!("cover: no icon for {key:?}"));
    }
    let dir = covers_dir(&app)?;

    let bytes = source_bytes(&app, &cover, &dir).await?;
    let Some(side) = size.and_then(thumb_side) else {
        return Ok(Response::new(bytes));
    };
    serve(dir, cover.stem(), Variant::Sized(side), bytes)
        .await?
        .map(Response::new)
        .ok_or_else(|| format!("cover: unreadable art for {key:?}"))
}

/// `bytes` made into `variant`: the copy on disk when this art was made into
/// it before, otherwise made now, a few at a time (see [`THUMB_SLOTS`]).
async fn serve(
    dir: PathBuf,
    stem: String,
    variant: Variant,
    bytes: Vec<u8>,
) -> Result<Option<Vec<u8>>, String> {
    let cached =
        tokio::task::spawn_blocking(move || match cached_copy(&dir, &stem, variant, &bytes) {
            Some(hit) => Ok(hit),
            None => Err((dir, stem, bytes)),
        })
        .await
        .map_err(|e| e.to_string())?;
    match cached {
        Ok(hit) => Ok(Some(hit)),
        Err((dir, stem, bytes)) => {
            let _slot = THUMB_SLOTS.acquire().await.map_err(|e| e.to_string())?;
            tokio::task::spawn_blocking(move || copy_of(&dir, &stem, variant, bytes))
                .await
                .map_err(|e| e.to_string())
        }
    }
}

/// How many covers are scaled at once. A shelf asks for every cover on it in the
/// same instant, each miss decodes a 600x900 image, and the blocking pool grows
/// to hundreds of threads: the first paint of a 1000-game library (23-11-2026)
/// had nothing keeping it off every core at once. Half the cores leaves the
/// window and the game room; a copy already on disk never waits here.
static THUMB_SLOTS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    tokio::sync::Semaphore::new((cores / 2).max(1))
});

/// The art as stored, in the order [`cover_bytes`] describes.
async fn source_bytes(
    app: &AppHandle,
    cover: &CoverKey,
    dir: &std::path::Path,
) -> Result<Vec<u8>, String> {
    let stems = stems_for(app, cover).await;
    let stem = stems[0].clone();

    // Fast path 1: user has set a custom cover for this game.
    if let Some(custom) = tokio::task::spawn_blocking({
        let dir = own_dir(app).await?;
        let stems = stems.clone();
        move || find_custom(&dir, &stems, Own::Cover)
    })
    .await
    .map_err(|e| e.to_string())?
    {
        if let Ok(bytes) = tokio::fs::read(&custom).await {
            if !bytes.is_empty() {
                return Ok(bytes);
            }
        }
    }

    // Fast path 2: the 2:3 portrait, the shape the UI actually frames. Tried
    // under the legacy app-id name too, so an existing cache survives the move
    // to keys instead of every user re-downloading their whole shelf.
    let portrait = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.jpg"));
    let marker = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.none"));
    let own = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.own"));
    for s in &stems {
        let stored = dir.join(format!("{s}{PORTRAIT_SUFFIX}.jpg"));
        if let Ok(bytes) = tokio::fs::read(&stored).await {
            if !bytes.is_empty() {
                if let CoverKey::Slug(slug) = cover {
                    if let Some(title) = title_art_over_logo(slug, dir, &own).await {
                        keep_portrait(dir, &portrait, &marker, &title).await;
                        let _ = tokio::fs::write(&own, b"").await;
                        return Ok(title);
                    }
                }
                if !is_current(&stored).await {
                    ask_again(app, cover, dir, &stems, stored);
                }
                return Ok(bytes);
            }
        }
    }

    let drawn = dir.join(format!("{stem}{PLAY_SUFFIX}.jpg"));
    if let Ok(poster) = tokio::fs::read(&drawn).await {
        if !poster.is_empty() {
            if !marker_still_stands(&marker).await {
                let (app, cover, dir) = (app.clone(), cover.clone(), dir.to_path_buf());
                let held = poster.clone();
                once_behind(
                    &app.clone(),
                    &cover.clone(),
                    Own::Cover,
                    drawn.clone(),
                    async move {
                        let found = look_up(&app, &cover, &dir, &stems, true).await;
                        gives_way(&drawn, &portrait, &marker, &held, found).await
                    },
                );
            }
            return Ok(poster);
        }
    }

    match look_up(app, cover, dir, &stems, false).await {
        Ok(bytes) => Ok(bytes),
        // Not the icon: the window would keep it as the cover, and ask no more.
        Err(e) if e.contains("unreachable") => Err(e),
        Err(e) => app_icon(cover).await.ok_or(e),
    }
}

/// Cache-name suffix for the poster drawn from a phone game's page ([`play::poster`]).
/// It is as good as the "no art" verdict beside it, and not one of the portraits, which
/// are never asked for again: once that is gone a real one is looked for behind it, and
/// with none it is drawn anew, from a picture the makers change with every season.
const PLAY_SUFFIX: &str = "_play";

/// Whether the look taken behind the poster `drawn` ended in another picture than `held`,
/// the one on screen. Header art takes its place too, and for that the poster has to go:
/// it is read first. With no answer (offline, a store saying "too many") it stays and no
/// verdict is written, so the next ask looks again.
async fn gives_way(
    drawn: &Path,
    portrait: &Path,
    marker: &Path,
    held: &[u8],
    found: Result<Vec<u8>, String>,
) -> bool {
    if tokio::fs::try_exists(portrait).await.unwrap_or(false) {
        return true;
    }
    let Ok(found) = found else {
        return false;
    };
    if !marker_still_stands(marker).await {
        return false;
    }
    if tokio::fs::read(drawn).await.is_ok_and(|now| now != found) {
        let _ = tokio::fs::remove_file(drawn).await;
    }
    found != held
}

/// On Android, a game with no art anywhere still has its icon (`MainActivity.kt` keeps
/// them beside the list of games). Never stored: art found later takes its place.
async fn app_icon(cover: &CoverKey) -> Option<Vec<u8>> {
    let CoverKey::Slug(slug) = cover else {
        return None;
    };
    let icons = Path::new(&std::env::var_os("HOARD_PHONE_GAMES")?).with_file_name("icons");
    let app = play::app_here(slug).await?;
    tokio::fs::read(icons.join(format!("{app}.png"))).await.ok()
}

/// What the games in `slugs` are called, for the ones this device found no name of its
/// own for. The account says which are a phone's ([`play::on_phone`]): those go by their
/// page on Google Play and an emulator's by the list its disc is in, both kept for the
/// service to read ([`names::looked_up`]), and a computer's by the catalogue.
#[tauri::command]
pub async fn phone_game_names(
    app: AppHandle,
    slugs: Vec<String>,
) -> Result<BTreeMap<String, String>, String> {
    let dir = covers_dir(&app)?;
    let before = names::looked_up();
    let mut names = before.clone();
    let heard = worn::looks(&app).await.is_some();
    let mut computers = BTreeMap::new();
    let mut unnamed = Vec::new();
    for slug in slugs {
        if let Some((console, serial)) = box_art::numbered(&slug) {
            if names.contains_key(&slug) {
                continue;
            }
            if let Fetch::Bytes(title) = libretro::title_of_disc(console, &serial, &dir).await {
                names.insert(slug, title);
            }
        } else if play::on_phone(&slug).is_none() {
            // It was taken for a phone's.
            if heard && names.remove(&slug).is_some() {
                find_again(&app, &dir, &slug);
            }
            if let Some(name) = catalog_facts(&app, &slug).await.1 {
                computers.insert(slug, name);
            }
        } else if !names.contains_key(&slug) {
            unnamed.push(slug);
        }
    }
    for slug in unnamed {
        let Fetch::Bytes(page) = play::page(&slug).await else {
            continue;
        };
        names.insert(slug.clone(), page.name);
        if !slug.starts_with("android-") {
            find_again(&app, &dir, &slug);
        }
    }
    if names != before {
        if let Err(e) = names::keep_looked_up(&names) {
            tracing::warn!(error = %format!("{e:#}"), "couldn't keep the names found online");
        }
    }
    names.extend(computers);
    Ok(names)
}

/// Forgets the art found for `slug`, or that there was none, and has it looked for again:
/// it is not the game it was taken for.
fn find_again(app: &AppHandle, dir: &Path, slug: &str) {
    let cover = CoverKey::Slug(slug.to_string());
    let stem = cover.stem();
    for suffix in [PORTRAIT_SUFFIX, PLAY_SUFFIX, HERO_SUFFIX] {
        for ext in ["jpg", "gen", "own", "none", ADULT_STAMP] {
            let _ = std::fs::remove_file(dir.join(format!("{stem}{suffix}.{ext}")));
        }
    }
    worn::announce(app, &cover, Own::Cover);
    worn::announce(app, &cover, Own::Background);
}

/// Bumped to have pictures on disk asked for once more, in the
/// background ([`ask_again`]). 1 on 08-12-2026: a portrait is never asked for
/// again once stored, and older builds stored guesses that are wrong, from a
/// name search that took any game starting the same (a folder called `demo`
/// had Demon Slayer's box) and Steam's own poster cut from the header (Rune
/// Classic's). Each one written since carries its stamp
/// (`{stem}_600x900.gen`), see [`keep_portrait`].
///
/// 2 on 25-12-2026: an emulator's logo gave way to a cover in the index.
///
/// 3 on a phone alone, 31-12-2026: its games' icons had been stored as portraits.
///
/// 4 for the emulators alone, 01-01-2027, and for their wide art with it: see
/// [`is_emulated`].
const GENERATION: u32 = 4;

/// The oldest [`GENERATION`] the picture at `path` may be of.
fn oldest_wanted(path: &Path) -> u32 {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match (is_emulated(name), name.contains(HERO_SUFFIX)) {
        (true, _) => 4,
        (false, true) => 0,
        (false, false) if cfg!(target_os = "android") => 3,
        (false, false) => 2,
    }
}

/// Whether the file `name` of the covers folder is of an emulator's game or the emulator
/// itself ([`emulator_app`]). Before the fourth [`GENERATION`] a disc's cover was its
/// emulator's logo and its background a screen of the game, and the app had its shop's banner.
fn is_emulated(name: &str) -> bool {
    let slug = name.strip_prefix("slug-").and_then(|n| n.split('_').next());
    slug.is_some_and(|slug| slug.starts_with("emu-") || emulator_app(slug).is_some())
}

/// Whether the picture at `path` is none that [`GENERATION`] has asked for again.
async fn is_current(path: &Path) -> bool {
    let stamp = tokio::fs::read_to_string(path.with_extension("gen")).await;
    let of = stamp.ok().and_then(|g| g.trim().parse::<u32>().ok());
    of.unwrap_or(0) >= oldest_wanted(path)
}

async fn stamp_current(path: &Path) {
    let _ = tokio::fs::write(path.with_extension("gen"), GENERATION.to_string()).await;
}

/// What our list calls the emulator that `slug` is: a phone's app, or one the catalogue
/// has among the games.
fn emulator_app(slug: &str) -> Option<String> {
    use hoard_agent::emulators::{listed_as_a_game, phone_app};
    let app = play::on_phone(slug).and_then(|app| phone_app(&app));
    let def = app.or_else(|| listed_as_a_game(slug))?;
    Some(format!("emu-{}", def.id))
}

/// The portraits being asked for again now, so the sizes a shelf asks for at
/// once start one lookup between them.
static ASKING_AGAIN: LazyLock<Mutex<std::collections::HashSet<PathBuf>>> =
    LazyLock::new(Default::default);

/// Look the game up again behind the portrait `stored`, which stays on screen
/// meanwhile: nobody waits on the network for a cover they already have. A
/// portrait found replaces it; a verdict that there is none anywhere now
/// means `stored` was a guess, and it goes; no answer (offline, a store
/// saying "too many") leaves it for the next launch.
fn ask_again(app: &AppHandle, cover: &CoverKey, dir: &Path, stems: &[String], stored: PathBuf) {
    let (app, cover, dir, stems) = (
        app.clone(),
        cover.clone(),
        dir.to_path_buf(),
        stems.to_vec(),
    );
    once_behind(
        &app.clone(),
        &cover.clone(),
        Own::Cover,
        stored.clone(),
        async move {
            let marker = dir.join(format!("{}{PORTRAIT_SUFFIX}.none", stems[0]));
            let fresh = dir.join(format!("{}{PORTRAIT_SUFFIX}.jpg", stems[0]));
            // A verdict from before is not this one.
            let _ = tokio::fs::remove_file(&marker).await;
            let _ = look_up(&app, &cover, &dir, &stems, true).await;
            let found = is_current(&fresh).await;
            let none = !found && tokio::fs::try_exists(&marker).await.unwrap_or(false);
            if (found && fresh != stored) || none {
                let _ = tokio::fs::remove_file(&stored).await;
                let _ = tokio::fs::remove_file(stored.with_extension("gen")).await;
            }
            found || none
        },
    );
}

/// Runs `work` on the picture `stored` in the background, unless it is running already.
/// When it says there is another, the frames that draw the game load it again.
fn once_behind(
    app: &AppHandle,
    cover: &CoverKey,
    own: Own,
    stored: PathBuf,
    work: impl std::future::Future<Output = bool> + Send + 'static,
) {
    let first = ASKING_AGAIN.lock().map(|mut a| a.insert(stored.clone()));
    if !first.unwrap_or(false) {
        return;
    }
    let (app, cover) = (app.clone(), cover.clone());
    tauri::async_runtime::spawn(async move {
        if with_every_source(stored.clone(), work).await {
            worn::announce(&app, &cover, own);
        }
        if let Ok(mut asking) = ASKING_AGAIN.lock() {
            asking.remove(&stored);
        }
    });
}

/// How many times the verdicts were forgotten ([`retry_missing_art`]).
static FORGOTTEN: AtomicU32 = AtomicU32::new(0);

/// Runs `search` for the picture at `path`. One under way when the verdicts were
/// forgotten never asked the source that was added, so what it concluded goes too.
async fn with_every_source<T>(path: PathBuf, search: impl std::future::Future<Output = T>) -> T {
    let before = FORGOTTEN.load(Ordering::SeqCst);
    let found = search.await;
    if FORGOTTEN.load(Ordering::SeqCst) != before {
        for verdict in ["none", "gen"].map(|ext| path.with_extension(ext)) {
            if is_verdict(&verdict) {
                let _ = tokio::fs::remove_file(verdict).await;
            }
        }
    }
    found
}

/// [`look_everywhere`], with no verdict kept from before a source was added.
async fn look_up(
    app: &AppHandle,
    cover: &CoverKey,
    dir: &Path,
    stems: &[String],
    again: bool,
) -> Result<Vec<u8>, String> {
    let portrait = dir.join(format!("{}{PORTRAIT_SUFFIX}.jpg", stems[0]));
    with_every_source(portrait, look_everywhere(app, cover, dir, stems, again)).await
}

/// Where a game's art comes from when none is stored, in the order
/// [`cover_bytes`] describes. `again` is [`ask_again`]'s lookup: then a "no
/// art" verdict from before does not stand in the way.
async fn look_everywhere(
    app: &AppHandle,
    cover: &CoverKey,
    dir: &Path,
    stems: &[String],
    again: bool,
) -> Result<Vec<u8>, String> {
    let stem = &stems[0];
    let portrait = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.jpg"));
    let marker = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.none"));
    let own = dir.join(format!("{stem}{PORTRAIT_SUFFIX}.own"));
    let known_artless = !again && marker_still_stands(&marker).await;

    // Which game is this, in Steam's terms? Sources most trustworthy first,
    // and the order is the whole point:
    //
    //   1. the app id detection already resolved on this machine;
    //   2. the Ludusavi catalog's exact slug -> app id mapping;
    //   3. our own curated index, for games Steam doesn't have at all;
    //   4. a store result named exactly like the game: Steam's, else the
    //      Microsoft Store's, GOG's, VNDB's or SteamGridDB's art for it
    //      ([`other_store_cover`]);
    //   5. Steam's fuzzy store search on the de-slugified name.
    //
    // (5) is last because it is a guess and it guesses confidently: searching
    // "minecraft" returns Minecraft *Dungeons*, so a fuzzy hit that outranked
    // the curated index would put the wrong box art on the shelf.
    let slug = match &cover {
        CoverKey::Steam(_) => None,
        CoverKey::Slug(slug) => Some(slug.clone()),
    };
    let app_id = match &cover {
        CoverKey::Steam(id) => Some(*id),
        CoverKey::Slug(slug) => catalog_app_id(app, slug).await,
    };

    // Tier 3: a game with no Steam app id of its own. The hosted index is the
    // only automatic source, and it only ever points at 2:3 art, so there is no
    // landscape fallback to be had. Asked even when the game is known to have
    // no art: the index is ours, a line added to it is the fix for exactly
    // that, and it is in memory or on disk.
    if app_id.is_none() {
        let slug = slug.clone().unwrap_or_default();
        // An emulator's title gets its own box before its emulator's logo.
        // The list still comes first: a line in it is how a wrong box gets
        // fixed.
        if !known_artless && slug.starts_with("emu-") && !index_names_title(&slug, dir).await {
            match emulated_cover(&slug, dir).await {
                Fetch::Bytes((bytes, adult)) => {
                    keep_portrait(dir, &portrait, &marker, &bytes).await;
                    stamp_adult(&portrait, adult).await;
                    let _ = tokio::fs::write(&own, b"").await;
                    return Ok(bytes);
                }
                Fetch::Missing => {}
                // Not the logo meanwhile: kept, it would never be asked again.
                Fetch::Unavailable => return Err(format!("cover {slug}: box art unreachable")),
            }
        }
        let listed = match (index_cover(&slug, dir).await, emulator_app(&slug)) {
            (Fetch::Missing, Some(emulator)) => index_cover(&emulator, dir).await,
            (listed, _) => listed,
        };
        match listed {
            Fetch::Bytes(bytes) => {
                keep_portrait(dir, &portrait, &marker, &bytes).await;
                // An emulator's title shown with its emulator's logo has art,
                // but not its own: still a line to add to the list. With its
                // own, stamped so, or it would be taken for the logo.
                if slug.starts_with("emu-") {
                    if index_names_title(&slug, dir).await {
                        let _ = tokio::fs::write(&own, b"").await;
                    } else {
                        hoard_agent::telemetry::no_cover(&slug, "emulator-logo");
                    }
                }
                return Ok(bytes);
            }
            // Index in hand, game not in it: fall through to the stores.
            Fetch::Missing => {}
            // No index, but a verdict already: it stands (no asking again
            // and again while offline).
            Fetch::Unavailable if known_artless => {}
            Fetch::Unavailable => return Err(format!("cover {slug}: index unreachable")),
        }
    }

    // Tiers 4 and 5: nothing knows this game by id, so find it by its name.
    let app_id = match app_id {
        Some(id) => id,
        None => {
            let slug = slug.clone().unwrap_or_default();
            if known_artless {
                return Err(format!("cover {slug}: no art anywhere"));
            }
            if slug.starts_with("emu-") {
                mark_artless(dir, &marker).await;
                hoard_agent::telemetry::no_cover(&slug, "emulator");
                return Err(format!("cover {slug}: no art for this title"));
            }
            // A console is a picture in our list or nothing: it is no game.
            if slug.starts_with(CONSOLE) {
                mark_artless(dir, &marker).await;
                return Err(format!("cover {slug}: console not in the index"));
            }
            let phone = match play::page(&slug).await {
                Fetch::Bytes(page) => Some(page),
                Fetch::Missing => None,
                Fetch::Unavailable => return Err(format!("cover {slug}: store unreachable")),
            };
            let name = match &phone {
                Some(page) => page.name.clone(),
                None => store_name(app, &slug).await,
            };
            let names = std::iter::once(name.clone()).chain(shorter_name(&name));
            let mut nearest = None;
            let mut exact = None;
            for (tried, name) in names.enumerate() {
                // Offline, or turned away (the store limits how fast it is
                // asked, and a shelf asks for many covers at once): no
                // verdict, so no marker, and the next ask tries again.
                let Ok(found) = steam_store_search(&name).await else {
                    return Err(format!("cover {slug}: store unreachable"));
                };
                // A near name only from the full one: "tomb raider", the
                // shorter name of Tomb Raider (2013), is the start of other
                // games' names too.
                if tried == 0 {
                    nearest = nearest_in(&found, &name);
                }
                if let Some(id) = exact_in(&found, &name) {
                    exact = Some(id);
                    break;
                }
                match other_store_cover(&name, &art_prefs()).await {
                    Fetch::Bytes((bytes, adult)) => {
                        keep_portrait(dir, &portrait, &marker, &bytes).await;
                        stamp_adult(&portrait, adult).await;
                        return Ok(bytes);
                    }
                    Fetch::Unavailable => {
                        return Err(format!("cover {slug}: store unreachable"));
                    }
                    Fetch::Missing => {}
                }
            }
            let mut found = exact.or(nearest);
            if let (None, Some(page)) = (found, &phone) {
                let Ok(same) = phone_on_steam(page).await else {
                    return Err(format!("cover {slug}: store unreachable"));
                };
                found = same;
            }
            match found {
                Some(id) => id,
                None => {
                    if let Some(page) = &phone {
                        match play::poster(page).await {
                            Fetch::Bytes(bytes) => {
                                mark_artless(dir, &marker).await;
                                let drawn = dir.join(format!("{stem}{PLAY_SUFFIX}.jpg"));
                                let _ = tokio::fs::write(&drawn, &bytes).await;
                                hoard_agent::telemetry::no_cover(&slug, "icon");
                                return Ok(bytes);
                            }
                            Fetch::Unavailable => {
                                return Err(format!("cover {slug}: store unreachable"));
                            }
                            Fetch::Missing => {}
                        }
                    }
                    mark_artless(dir, &marker).await;
                    // The one row that turns into work: this slug is what
                    // goes in `covers.json`. Reported here and not at the top
                    // of the function because only here do we know every
                    // source came back empty, and it rides the marker, so a
                    // game already known to be artless is not re-reported
                    // for 30 days.
                    hoard_agent::telemetry::no_cover(&slug, "none");
                    return Err(format!("cover {slug}: no art anywhere"));
                }
            }
        }
    };

    let landscape = dir.join(format!("{stem}.jpg"));

    // No portrait on disk. Unless we already learned this game has none, ask
    // the CDN for it. The marker matters: without it, every game that only
    // ships a header would re-ask Steam on each launch, forever.
    if !known_artless {
        match fetch_portrait(app_id).await {
            Fetch::Bytes(bytes) => {
                keep_portrait(dir, &portrait, &marker, &bytes).await;
                // A landscape capsule cached by an older build is now dead
                // weight; the portrait supersedes it.
                let _ = tokio::fs::remove_file(&landscape).await;
                return Ok(bytes);
            }
            // Steam answered "no such asset" (Rune Classic only ever had a
            // header). The same game in the other stores, under its Steam
            // name; only when none has it, remember that, stamped with the
            // strategy that concluded it, and fall through to the header.
            Fetch::Missing => {
                if let Some(bytes) = listed_portrait(cover, dir).await {
                    keep_portrait(dir, &portrait, &marker, &bytes).await;
                    let _ = tokio::fs::remove_file(&landscape).await;
                    return Ok(bytes);
                }
                let name = match (appdetails_name(app_id).await, slug.as_deref()) {
                    (Some(name), _) => Some(name),
                    (None, Some(slug)) => Some(store_name(app, slug).await),
                    (None, None) => None,
                };
                let elsewhere = match name {
                    Some(name) => other_store_cover(&name, &art_prefs()).await,
                    None => Fetch::Missing,
                };
                match elsewhere {
                    Fetch::Bytes((bytes, adult)) => {
                        keep_portrait(dir, &portrait, &marker, &bytes).await;
                        stamp_adult(&portrait, adult).await;
                        let _ = tokio::fs::remove_file(&landscape).await;
                        return Ok(bytes);
                    }
                    Fetch::Missing => {
                        mark_artless(dir, &marker).await;
                        // A header in a poster's frame: the cover we show
                        // is the wrong shape, and the index can fix it.
                        report_no_cover(cover, "landscape");
                    }
                    // Asked again next time, the header meanwhile.
                    Fetch::Unavailable => {}
                }
            }
            // Offline or a transient error: don't write the marker, or one
            // flaky launch would pin this game to landscape art for good.
            Fetch::Unavailable => {}
        }
    } else if let Some(bytes) = listed_portrait(cover, dir).await {
        // Known to have only its header, but the list is ours to change: a
        // game added to it shows the same day, not when the verdict expires.
        keep_portrait(dir, &portrait, &marker, &bytes).await;
        let _ = tokio::fs::remove_file(&landscape).await;
        return Ok(bytes);
    }

    // Fast path 3: landscape capsule already on disk.
    for s in stems {
        if let Ok(bytes) = tokio::fs::read(dir.join(format!("{s}.jpg"))).await {
            if !bytes.is_empty() {
                return Ok(bytes);
            }
        }
    }

    // Miss. Try the legacy capsule path first: it's present for the vast majority
    // of (older) apps and served straight from the CDN.
    let legacy = format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg");
    let bytes = match fetch_image(&legacy).await {
        Some(b) => b,
        // Newer / unreleased games (e.g. Europa Universalis V) only publish
        // assets under a hashed `store_item_assets` path, where the legacy URL
        // 404s. Ask Steam's appdetails API for the real header image and fetch
        // that instead.
        None => {
            let url = match appdetails_header_url(app_id).await {
                Some(url) => url,
                None => {
                    // An id Steam keeps no art under at all gets the index's,
                    // if it has any. The catalogue's id for the GTA trilogy,
                    // 817628, is one: every asset 404s and the store answers
                    // for it with an empty item, which left 12 people on the
                    // letter tile with nothing the index could do about it.
                    if let CoverKey::Slug(slug) = cover {
                        match index_cover(slug, dir).await {
                            Fetch::Bytes(bytes) => {
                                keep_portrait(dir, &portrait, &marker, &bytes).await;
                                return Ok(bytes);
                            }
                            Fetch::Missing => {}
                            Fetch::Unavailable => {
                                return Err(format!("cover {slug}: index unreachable"))
                            }
                        }
                    }
                    // On Steam and still nothing to show: neither the vertical
                    // capsule nor the header. Rare enough to be worth telling
                    // apart from the games that simply aren't on Steam.
                    report_no_cover(cover, "steam");
                    return Err(format!("steam cover {app_id}: no header image"));
                }
            };
            match fetch_image(&url).await {
                Some(bytes) => bytes,
                // A dead URL from a live manifest is a fetch failure, not
                // "this game has no art", so don't file it as one: asked
                // again next time.
                None => return Err(format!("steam cover {app_id}: header unreachable")),
            }
        }
    };

    // Best-effort write: a failed cache write just means we re-fetch next time.
    let _ = tokio::fs::create_dir_all(&dir).await;
    let _ = tokio::fs::write(&landscape, &bytes).await;
    Ok(bytes)
}

// ---- a console's games

/// The key of a console's own picture is this and its name in a slug
/// (`console:snes`): no game's slug has a colon.
const CONSOLE: &str = "console:";

/// What the console game `slug` is called, to look it up elsewhere: by the number of its
/// disc, or as its save file is.
async fn console_title(slug: &str, dir: &Path) -> Fetch<String> {
    if let Some((console, serial)) = box_art::numbered(slug) {
        return libretro::title_of_disc(console, &serial, dir).await;
    }
    let title = libretro::title_of(slug).map(search_name);
    title.map_or(Fetch::Missing, Fetch::Bytes)
}

/// The cover of a game saved by an emulator, for a slug that says which game it is:
/// a console game's by its disc or its title, a converted PS5 game's by its name. What an
/// emulator keeps under any other number is only ever in the index.
async fn emulated_cover(slug: &str, dir: &Path) -> Fetch<(Vec<u8>, bool)> {
    let prefs = art_prefs();
    if hoard_agent::anyps5::is_slug(slug) {
        let game = converted_game(slug).await;
        let name = ps5_name(slug, game.as_ref());
        let found = match steam_store_exact(&name).await {
            Ok(Some(id)) => plain(fetch_portrait(id).await),
            Ok(None) => Fetch::Missing,
            Err(()) => Fetch::Unavailable,
        };
        let found = match found {
            Fetch::Missing => other_store_cover(&name, &prefs).await,
            found => found,
        };
        // Its square icon, from the game itself, when nobody has a poster.
        return match (found, game) {
            (Fetch::Missing, Some(game)) => match tokio::fs::read(game.icon()).await {
                Ok(icon) if !icon.is_empty() => Fetch::Bytes((icon, false)),
                _ => Fetch::Missing,
            },
            (found, _) => found,
        };
    }
    let boxed = match box_art::box_art(slug, dir).await {
        Fetch::Missing => libretro::of_slug(slug, libretro::Picture::Box, dir).await,
        found => found,
    };
    match plain(boxed) {
        Fetch::Missing => {}
        found => return found,
    }
    // A hack or a translation is in no list of what was sold, but people draw it a
    // cover. The stores are not asked: they would have today's game of that name.
    let Some(key) = prefs.steamgriddb_key.as_deref() else {
        return Fetch::Missing;
    };
    match console_title(slug, dir).await {
        Fetch::Bytes(title) => steamgriddb::cover(&title, Which::Oldest, key, prefs.adult).await,
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
    }
}

/// The wide art of a game saved by an emulator, and where it came from, for the slugs
/// [`emulated_cover`] knows. A screen of the game is the last thing it gets, and only one
/// that goes by its title.
async fn emulated_hero(slug: &str, dir: &Path) -> Fetch<(Vec<u8>, &'static str, bool)> {
    let prefs = art_prefs();
    if let Some(key) = prefs.steamgriddb_key.as_deref() {
        let title = match console_title(slug, dir).await {
            Fetch::Bytes(title) => title,
            Fetch::Missing => return Fetch::Missing,
            Fetch::Unavailable => return Fetch::Unavailable,
        };
        match steamgriddb::hero(&title, Which::Oldest, key, prefs.adult).await {
            Fetch::Bytes((bytes, adult)) => return Fetch::Bytes((bytes, "steamgriddb", adult)),
            Fetch::Missing => {}
            Fetch::Unavailable => return Fetch::Unavailable,
        }
    }
    match libretro::of_slug(slug, libretro::Picture::Screen, dir).await {
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
        Fetch::Bytes(bytes) => {
            let made = tokio::task::spawn_blocking(move || console_screen(&bytes)).await;
            let screen = made.ok().flatten();
            screen.map_or(Fetch::Missing, |s| Fetch::Bytes((s, "libretro", false)))
        }
    }
}

/// As wide for its height as a console's screen is cut to: a window's shape or about,
/// so the page has nothing to fill at its sides.
const SCREEN_ASPECT: f32 = 1.6;
/// How wide a console's screen is blown up to, at least.
const SCREEN_WIDTH: u32 = 1024;

/// A console's screen as wide art. They are 160 to 640 pixels across and nearly
/// square: blown up by whole pixels, which stay sharp when the window stretches it,
/// and cut to a window's shape, a little more off the bottom than off the top.
fn console_screen(bytes: &[u8]) -> Option<Vec<u8>> {
    let art = limited_reader(bytes)?.decode().ok()?;
    let (w, h) = (art.width(), art.height());
    let keep = h.min((w as f32 / SCREEN_ASPECT).round().max(1.0) as u32);
    let art = art.crop_imm(0, (h - keep) * 3 / 10, w, keep);
    let times = SCREEN_WIDTH.div_ceil(w.max(1)).clamp(1, 8);
    let nearest = image::imageops::FilterType::Nearest;
    Some(encode(&art.resize_exact(w * times, keep * times, nearest))?.0)
}

/// The PS5 game `slug` names, if it is on this machine: it brings its own art.
async fn converted_game(slug: &str) -> Option<hoard_agent::anyps5::Game> {
    let slug = slug.to_string();
    tokio::task::spawn_blocking(move || hoard_agent::anyps5::find(&slug))
        .await
        .ok()?
}

/// The name to look a PS5 game up by: its own, else its slug's words.
fn ps5_name(slug: &str, game: Option<&hoard_agent::anyps5::Game>) -> String {
    match game {
        Some(game) => game.title.clone(),
        None => search_name(slug.trim_start_matches("emu-ps5-")),
    }
}

/// The picture a PS5 game shows behind itself on the console, no larger than it is
/// ever drawn: they come at 3840x2160.
async fn ps5_background(game: &hoard_agent::anyps5::Game) -> Option<Vec<u8>> {
    let bytes = tokio::fs::read(game.background()).await.ok()?;
    tokio::task::spawn_blocking(move || {
        let art = limited_reader(&bytes)?.decode().ok()?;
        Some(encode(&no_wider_than(art, STAGE_MAX_WIDTH)?)?.0)
    })
    .await
    .ok()?
}

// ---- scaled copies

/// The frame sizes a scaled copy is kept at, in device pixels of the frame's
/// longer side. A 36 px list icon on a 1x screen lands on 96; the dashboard's
/// posters (220 to 720 px wide) mostly ask for more than 768 and get the art
/// as stored, which at 600×900 is about what they draw anyway.
const SIZES: [u32; 4] = [96, 192, 384, 768];

const THUMB_QUALITY: u8 = 85;

/// Past this a custom cover is not worth decoding just to shrink it: an 8K
/// square is 256 MB of pixels. It is served as stored, as it always was.
const MAX_DECODE_SIDE: u32 = 8192;
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;

/// The step a request for `size` px lands on, or `None` past the largest one,
/// where only the original will do.
fn thumb_side(size: u32) -> Option<u32> {
    if size == 0 {
        return None;
    }
    SIZES.iter().copied().find(|&s| s >= size)
}

/// What a copy of the art is made for.
#[derive(Clone, Copy)]
enum Variant {
    /// A frame whose longer side is this many px.
    Sized(u32),
    /// The wide art behind the whole app (see [`make_stage`]).
    Stage,
    /// The cover in its place, for a game with no wide art (see
    /// [`make_cover_stage`]).
    CoverStage,
    /// The icon in its place, for a game with nothing else (see [`make_icon_stage`]).
    IconStage,
}

impl Variant {
    fn tag(self) -> String {
        match self {
            Variant::Sized(side) => format!("s{side}"),
            // The number goes up when the default look does (see
            // [`StageTune`]), so no copy made for the old look is served.
            Variant::Stage => "stage3".to_owned(),
            Variant::CoverStage => "cstage2".to_owned(),
            Variant::IconStage => "istage".to_owned(),
        }
    }

    fn make(self, bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
        match self {
            Variant::Sized(side) => make_thumb(bytes, side),
            Variant::Stage => make_stage(bytes, &StageTune::default()),
            Variant::CoverStage => make_cover_stage(bytes, &StageTune::default()),
            Variant::IconStage => make_icon_stage(bytes),
        }
    }

    /// The tags earlier pipelines gave this copy, see [`OLD_STAGE_TAGS`].
    fn old_tags(self) -> &'static [&'static str] {
        match self {
            Variant::Stage => OLD_STAGE_TAGS,
            Variant::CoverStage => OLD_COVER_STAGE_TAGS,
            // An icon was blurred like any cover until 01-01-2027.
            Variant::IconStage => &["cstage2"],
            // The wash there was behind a cover of another shape until 01-01-2027.
            Variant::Sized(_) => &["bd"],
        }
    }
}

/// `bytes` made into `variant`, read from disk when this exact art was made
/// into it before. The file name carries a fingerprint of the source, so a new
/// custom cover or a better download can never have an old copy served in its
/// place, and there is nothing to invalidate by hand.
///
/// A sized copy falls back to `bytes` untouched when they are already about
/// that small or can't be decoded: the frame shows what it always showed, only
/// heavier. The ones for behind the page are `None` then.
fn copy_of(dir: &Path, stem: &str, variant: Variant, bytes: Vec<u8>) -> Option<Vec<u8>> {
    if let Some(cached) = cached_copy(dir, stem, variant, &bytes) {
        return Some(cached);
    }
    let prefix = format!("{stem}_{}_", variant.tag());
    let name = format!("{prefix}{:016x}", fingerprint(&bytes));
    let Some((made, ext)) = variant.make(&bytes) else {
        return matches!(variant, Variant::Sized(_)).then_some(bytes);
    };
    drop_stale_copies(dir, &prefix);
    for tag in variant.old_tags() {
        drop_stale_copies(dir, &format!("{stem}_{tag}_"));
    }
    // Best effort, like every other write in here: a copy that didn't land is
    // made again next time.
    let _ = hoard_agent::atomic_write::write_atomic(&dir.join(format!("{name}.{ext}")), &made);
    Some(made)
}

/// The copy [`copy_of`] made of these exact `bytes`, if it is on disk.
fn cached_copy(dir: &Path, stem: &str, variant: Variant, bytes: &[u8]) -> Option<Vec<u8>> {
    let name = format!("{stem}_{}_{:016x}", variant.tag(), fingerprint(bytes));
    ["jpg", "png"].into_iter().find_map(|ext| {
        std::fs::read(dir.join(format!("{name}.{ext}")))
            .ok()
            .filter(|cached| !cached.is_empty())
    })
}

/// Delete this game's copies at this size, scaled from art it no longer has.
fn drop_stale_copies(dir: &Path, prefix: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(rest) = name.to_str().and_then(|n| n.strip_prefix(prefix)) else {
            continue;
        };
        // Exactly `<16 hex>.<ext>`: the prefix alone also matches a game whose
        // slug happens to end in `_s96`.
        let rest = rest.as_bytes();
        if rest.len() == 20 && rest[16] == b'.' && rest[..16].iter().all(u8::is_ascii_hexdigit) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Decode, scale and re-encode. `None` means "serve the source": already small
/// enough for the frame, too big to be worth decoding, or not an image we read.
fn make_thumb(bytes: &[u8], side: u32) -> Option<(Vec<u8>, &'static str)> {
    // The header alone says whether there is anything to gain.
    let (w, h) = limited_reader(bytes)?.into_dimensions().ok()?;
    let (tw, th) = thumb_dims(w, h, side)?;
    let small = limited_reader(bytes)?.decode().ok()?.resize_exact(
        tw,
        th,
        image::imageops::FilterType::CatmullRom,
    );
    encode(&small)
}

// ---- the wide art

/// Cache-name suffix for the wide art as downloaded.
const HERO_SUFFIX: &str = "_hero";

/// The widest the art is kept. Steam's is 1920 across and 620 tall, and the
/// window is taller than that, so it is always stretched: never shrunk below
/// its own size, where the stretch would show more.
const STAGE_MAX_WIDTH: u32 = 1920;

/// Where across the art the soft left gives way to the sharp right, as
/// fractions of its width, when the panel softens the two sides apart (see
/// [`StageTune`]). The art is about 3:1 and the window about 1.6:1, so the
/// window shows the middle half of it, and the covers end 30 to 45 % of the way
/// across the art on any usual window shape.
const STAGE_SPLIT: (f32, f32) = (0.30, 0.45);

/// Tags of copies made by earlier pipelines, cleared as a new copy is made:
/// the sharp ones sized to the page, a blur even all across, then (`stage`)
/// the art softened and its highlights rolled off, then (`stage2`) the same
/// with the black bands of a screenshot still in it ([`without_bands`]).
const OLD_STAGE_TAGS: &[&str] = &["h960", "h1440", "h1920", "st", "stage", "stage2"];
/// The same for the cover's stand-in, toned like the softened art.
const OLD_COVER_STAGE_TAGS: &[&str] = &["cstage"];

/// The cover's wide stand-in: how soft, as the blur's sigma in px of a picture
/// 1000 px tall, and how much colour it gets back. A cover is a poster, title
/// and all, so it is blurred until only its colours are left.
const COVER_STAGE_BLUR: f32 = 60.0;
const COVER_STAGE_SATURATION: f32 = 1.2;
/// How wide the cover's stand-in is made: blurred that much, more is waste,
/// and the warm-up makes one for every game with no wide art.
const COVER_STAGE_WIDTH: u32 = 480;

/// The icon's wide stand-in. As wide for its height as Steam's wide art, or the window
/// would show it whole over a blurred copy of itself (`HERO_SHAPED` in `stageShape.ts`).
/// As tall as a phone on its side is, 1220 px on the one it was drawn for.
const ICON_STAGE: (u32, u32) = (3200, 1200);
const ICON_TILE: u32 = 250;
const ICON_GAP: u32 = 94;
const ICON_CORNER: f32 = 56.0;
/// In degrees, clockwise.
const ICON_TILT: f32 = 12.0;
/// How bright the icons are, and the icon's own colour between them.
const ICON_LIGHT: f32 = 0.6;
const ICON_GROUND: f32 = 0.18;

/// Everything [`make_stage`] and [`make_cover_stage`] do to a picture, as
/// numbers. The debug panel sends others to [`hero_bytes_tuned`] to try them
/// live.
///
/// By default the wide art goes behind the page as it comes: sharp, at its own
/// brightness. The text stays readable through the veils the page lays over it
/// (`.cx-stage::after` in `console.css`), dark where the text is and gone
/// where it is not. Softening the picture and bringing its highlights down did
/// the same job by hiding the picture, and was chosen against on 08-12-2026;
/// each step is still here for the panel to turn on.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StageTune {
    /// How soft the art is under the covers on the left and behind the page
    /// on the right, as the blur's sigma in px of a picture 1000 px tall, so
    /// it is the same on any screen. The two meet across `split_*`.
    blur_left: f32,
    blur_right: f32,
    split_from: f32,
    split_to: f32,
    /// Where the highlights start giving way, and the most they reach, both
    /// in linear light (see [`roll_off`]). A knee at 1 leaves them alone.
    knee: f32,
    ceiling: f32,
    /// The brightest the art may be on average, in linear light: a picture
    /// bright all over (a white menu screen) is brought down whole. At 1 it
    /// never is.
    mean_max: f32,
    saturation: f32,
    exposure: f32,
    cover_blur: f32,
    cover_saturation: f32,
}

impl Default for StageTune {
    fn default() -> Self {
        StageTune {
            blur_left: 0.0,
            blur_right: 0.0,
            split_from: STAGE_SPLIT.0,
            split_to: STAGE_SPLIT.1,
            knee: 1.0,
            ceiling: 1.0,
            mean_max: 1.0,
            saturation: 1.0,
            exposure: 1.0,
            cover_blur: COVER_STAGE_BLUR,
            cover_saturation: COVER_STAGE_SATURATION,
        }
    }
}

/// The wide art behind the whole app (see [`make_stage`]); for a game with
/// none anywhere, its cover in its place (see [`make_cover_stage`]) or the icon
/// that is all it has (see [`make_icon_stage`]). Where the wide art comes from,
/// see [`wide_source`].
///
/// A game with neither is an `Err`, and the page stays plain.
#[tauri::command]
pub async fn hero_bytes(
    app: tauri::AppHandle,
    key: String,
    app_id: Option<u32>,
) -> Result<Response, String> {
    hero_for(&app, &key, app_id).await.map(Response::new)
}

/// [`hero_bytes`] made with `tune` instead of the defaults, and kept nowhere:
/// the debug panel's live preview of the background settings.
#[tauri::command]
pub async fn hero_bytes_tuned(
    app: tauri::AppHandle,
    key: String,
    app_id: Option<u32>,
    tune: StageTune,
) -> Result<Response, String> {
    let (art, variant) = wide_source(&app, &key, app_id).await?;
    tokio::task::spawn_blocking(move || match variant {
        Variant::Stage => make_stage(&art, &tune),
        Variant::CoverStage => make_cover_stage(&art, &tune),
        as_ever => as_ever.make(&art),
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|(bytes, _)| Response::new(bytes))
    .ok_or_else(|| format!("hero {key}: unreadable"))
}

/// One game for [`hero_warm`]: its cover key and the app id detection found.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroAsk {
    key: String,
    app_id: Option<u32>,
}

/// The latest [`hero_warm`] call: an older one stops at its next game.
static HERO_WARM_RUN: AtomicU64 = AtomicU64::new(0);

/// Makes the wide art of `keys` ahead of time, in their order, so a game's
/// page finds it on disk instead of downloading and scaling it the moment it
/// is chosen. One game at a time with a breath between them: this runs while
/// someone is using the window, and the page they are on asks through
/// [`hero_bytes`] without waiting for it. A newer call replaces an older one.
#[tauri::command]
pub async fn hero_warm(app: tauri::AppHandle, games: Vec<HeroAsk>) {
    let run = HERO_WARM_RUN.fetch_add(1, Ordering::SeqCst) + 1;
    for game in games {
        if HERO_WARM_RUN.load(Ordering::SeqCst) != run {
            return;
        }
        let _ = hero_for(&app, &game.key, game.app_id).await;
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
}

async fn hero_for(
    app: &tauri::AppHandle,
    key: &str,
    detected: Option<u32>,
) -> Result<Vec<u8>, String> {
    let cover = CoverKey::parse(key).ok_or_else(|| format!("hero: bad key {key:?}"))?;
    let dir = covers_dir(app)?;
    let wide = dir.join(format!("{}{HERO_SUFFIX}.jpg", cover.stem()));
    let (art, variant) = with_every_source(wide, wide_source(app, key, detected)).await?;
    serve(dir, cover.stem(), variant, art)
        .await?
        .ok_or_else(|| format!("hero {key}: unreadable"))
}

/// Where the pictures a person picked are. They were with the downloaded ones until
/// 31-12-2026, in a cache folder: Android empties those when it runs short of room, and so
/// do the cleaners people run on a computer. The ones there move here, once.
async fn own_dir(app: &AppHandle) -> Result<PathBuf, String> {
    static MOVED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
    let own = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let own = own.join("art");
    let cache = covers_dir(app)?;
    let to = own.clone();
    let moved = MOVED.get_or_init(|| async {
        let _ = tokio::task::spawn_blocking(move || move_own(&cache, &to)).await;
    });
    moved.await;
    Ok(own)
}

/// One that cannot be moved stays where it is, for the next start: no reason to go
/// without the rest of the covers.
fn move_own(cache: &Path, own: &Path) {
    let _ = std::fs::create_dir_all(own);
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    for from in entries.flatten().map(|e| e.path()) {
        let stem = from
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let picked = [Own::Cover, Own::Background];
        if !picked.iter().any(|own| stem.ends_with(own.suffix())) {
            continue;
        }
        let to = own.join(from.file_name().unwrap_or_default());
        if to.exists() || std::fs::rename(&from, &to).is_ok() {
            continue;
        }
        // The two folders can be on two disks.
        let copied = std::fs::read(&from)
            .is_ok_and(|bytes| hoard_agent::atomic_write::write_atomic(&to, &bytes).is_ok());
        if copied {
            let _ = std::fs::remove_file(&from);
        }
    }
}

fn covers_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("covers"))
}

/// The picture behind a game's page, as found, and what is made of it: wide art, or the
/// game's cover or its icon standing in.
///
/// A picture the person picked for it comes first (`{stem}_custom_hero.*`,
/// see [`set_custom_cover`]). Then the wide art is looked for in this order,
/// and kept once found:
///
///   1. our index's `heroes`, for an emulator and for a game a store has under
///      another name (Minecraft's is the Microsoft Store's), and for a console
///      game its screen (see [`emulated_hero`]);
///   2. Steam, by the app id detection found, the catalog's, or a store result
///      named exactly like the game: its library hero (1920x620), else a
///      screenshot of the game (Rune Classic has no hero);
///   3. a phone game's wide picture on Google Play ([`play`]), softer than its
///      screenshots there but with no buttons drawn over it;
///   4. the Microsoft Store's hero art, by exact name.
///
/// No looser than exact names: a wrong cover is a small picture in a grid, a
/// wrong hero is half the window ("minecraft" finds Minecraft Dungeons). With
/// none anywhere (a marker remembers it, like a cover's), the cover stands in.
async fn wide_source(
    app: &tauri::AppHandle,
    key: &str,
    detected: Option<u32>,
) -> Result<(Vec<u8>, Variant), String> {
    let cover = CoverKey::parse(key).ok_or_else(|| format!("hero: bad key {key:?}"))?;
    let dir = covers_dir(app)?;
    // One the person picked comes before anything found.
    let custom = tokio::task::spawn_blocking({
        let dir = own_dir(app).await?;
        let stems = stems_for(app, &cover).await;
        move || find_custom(&dir, &stems, Own::Background)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(bytes) = match custom {
        Some(path) => tokio::fs::read(path).await.ok().filter(|b| !b.is_empty()),
        None => None,
    } {
        return Ok((bytes, Variant::Stage));
    }
    let stem = cover.stem();
    let source = dir.join(format!("{stem}{HERO_SUFFIX}.jpg"));
    if let Ok(bytes) = tokio::fs::read(&source).await {
        if !bytes.is_empty() {
            // Behind the one on screen. With nothing found the one there is does for another
            // season, and with no answer it is asked again.
            if out_of_season(&source).await || !is_current(&source).await {
                let (app, held) = (app.clone(), bytes.clone());
                let changed = (app.clone(), cover.clone());
                once_behind(
                    &changed.0,
                    &changed.1,
                    Own::Background,
                    source.clone(),
                    async move {
                        match find_wide_art(&app, &cover, &dir, detected).await {
                            Fetch::Bytes((bytes, _, adult)) => {
                                keep_hero(&source, &bytes, adult).await;
                                bytes != held
                            }
                            Fetch::Missing => {
                                let _ = tokio::fs::write(&source, &held).await;
                                stamp_current(&source).await;
                                false
                            }
                            Fetch::Unavailable => false,
                        }
                    },
                );
            }
            return Ok((bytes, Variant::Stage));
        }
    }
    let marker = dir.join(format!("{stem}{HERO_SUFFIX}.none"));
    // Reported with a fresh verdict only, as a cover's is: it rides the
    // marker, so a game is not reported again on every start.
    let mut fresh = false;
    let report = match &cover {
        CoverKey::Slug(slug) => slug.clone(),
        CoverKey::Steam(id) => format!("steam-{id}"),
    };
    if marker_still_stands(&marker).await {
        // Our index is asked even so: a line added to it is the fix for a
        // game with no wide art, and it is in memory or on disk.
        if let (CoverKey::Slug(slug), Some(index)) = (&cover, load_index(&dir).await) {
            if let Some(url) = listed_hero(&index, slug) {
                if let Fetch::Bytes(bytes) = fetch(&url).await {
                    keep_hero(&source, &bytes, false).await;
                    let _ = tokio::fs::remove_file(&marker).await;
                    return Ok((bytes, Variant::Stage));
                }
            }
        }
    } else {
        match find_wide_art(app, &cover, &dir, detected).await {
            Fetch::Bytes((bytes, found, adult)) => {
                let _ = tokio::fs::create_dir_all(&dir).await;
                keep_hero(&source, &bytes, adult).await;
                let _ = tokio::fs::remove_file(&marker).await;
                if found == "screenshot" {
                    hoard_agent::telemetry::no_hero(&report, found);
                }
                return Ok((bytes, Variant::Stage));
            }
            Fetch::Missing => {
                mark_artless(&dir, &marker).await;
                fresh = true;
            }
            Fetch::Unavailable => return Err(format!("hero {key}: unreachable")),
        }
    }
    // No wide art anywhere: the cover, if there is one.
    match source_bytes(app, &cover, &dir).await {
        Ok(bytes) => {
            if fresh {
                hoard_agent::telemetry::no_hero(&report, "cover");
            }
            let icon = app_icon(&cover).await.is_some_and(|icon| icon == bytes);
            let variant = if icon {
                Variant::IconStage
            } else {
                Variant::CoverStage
            };
            Ok((bytes, variant))
        }
        Err(e) if e.contains("unreachable") => Err(format!("hero {key}: unreachable")),
        Err(_) => {
            if fresh {
                hoard_agent::telemetry::no_hero(&report, "none");
            }
            Err(format!("hero {key}: none"))
        }
    }
}

async fn keep_hero(source: &Path, bytes: &[u8], adult: bool) {
    let _ = tokio::fs::write(source, bytes).await;
    stamp_current(source).await;
    stamp_adult(source, adult).await;
}

/// Whether a phone game's stored wide art is due another look, see [`SEASON`].
async fn out_of_season(source: &Path) -> bool {
    let stored = tokio::fs::metadata(source).await.and_then(|m| m.modified());
    ttl_of(source) == SEASON && stored.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > SEASON))
}

/// [`wide_source`]'s search, without the cache: the art, which source it came
/// from and whether it is marked adult, `Missing` only when every source
/// answered without it.
async fn find_wide_art(
    app: &tauri::AppHandle,
    cover: &CoverKey,
    dir: &std::path::Path,
    detected: Option<u32>,
) -> Fetch<(Vec<u8>, &'static str, bool)> {
    let slug = match cover {
        CoverKey::Steam(_) => None,
        CoverKey::Slug(slug) => Some(slug.as_str()),
    };
    if let Some(slug) = slug {
        if let Some(index) = load_index(dir).await {
            if let Some(url) = listed_hero(&index, slug) {
                match fetch(&url).await {
                    Fetch::Bytes(bytes) => return Fetch::Bytes((bytes, "index", false)),
                    // A dead link in our list is ours to fix, not a verdict.
                    Fetch::Missing | Fetch::Unavailable => return Fetch::Unavailable,
                }
            }
        }
    }
    // A PS5 game is one the stores may have, by the name it carries.
    let mut ps5 = None;
    if let Some(slug) = slug.filter(|s| hoard_agent::anyps5::is_slug(s)) {
        let game = converted_game(slug).await;
        if let Some(game) = &game {
            if let Some(bytes) = ps5_background(game).await {
                return Fetch::Bytes((bytes, "game", false));
            }
        }
        ps5 = Some(ps5_name(slug, game.as_ref()));
    }
    let phone = match play::page(slug.unwrap_or_default()).await {
        Fetch::Bytes(page) => Some(page),
        Fetch::Missing => None,
        Fetch::Unavailable => return Fetch::Unavailable,
    };
    // The name it goes by, where its slug is no name.
    let named = ps5.clone().or(phone.as_ref().map(|page| page.name.clone()));
    // Any other emulator's title goes by our list and the console's own pictures.
    // One that is only a serial or a number has its cover stand in, or its
    // emulator's wide art when the emulator's is all the cover it has.
    if let Some(slug) = slug.filter(|s| s.starts_with("emu-") && ps5.is_none()) {
        match emulated_hero(slug, dir).await {
            Fetch::Missing => {}
            found => return found,
        }
        let _ = source_bytes(app, cover, dir).await;
        let own = dir.join(format!("{}{PORTRAIT_SUFFIX}.own", cover.stem()));
        let index = load_index(dir).await;
        return match index.and_then(|i| emulator_hero_url_in(&i, slug)) {
            Some(url) if !tokio::fs::try_exists(&own).await.unwrap_or(true) => {
                match fetch(&url).await {
                    Fetch::Bytes(bytes) => Fetch::Bytes((bytes, "index", false)),
                    Fetch::Missing | Fetch::Unavailable => Fetch::Unavailable,
                }
            }
            _ => Fetch::Missing,
        };
    }
    let known = match (cover, detected) {
        (CoverKey::Steam(id), _) => Some(*id),
        (CoverKey::Slug(_), Some(id)) => Some(id),
        (CoverKey::Slug(slug), None) => catalog_app_id(app, slug).await,
    };
    let app_id = match (known, slug) {
        (Some(id), _) => Some(id),
        (None, Some(slug)) => {
            let name = match &named {
                Some(name) => name.clone(),
                None => store_name(app, slug).await,
            };
            let found = match (steam_store_exact(&name).await, &phone) {
                (Ok(None), Some(page)) => phone_on_steam(page).await,
                (found, _) => found,
            };
            match found {
                Ok(found) => found,
                Err(()) => return Fetch::Unavailable,
            }
        }
        (None, None) => None,
    };
    if let Some(app_id) = app_id {
        match fetch_hero(app_id).await {
            Fetch::Bytes(bytes) => return Fetch::Bytes((bytes, "steam", false)),
            Fetch::Unavailable => return Fetch::Unavailable,
            Fetch::Missing => {}
        }
    }
    if let Some(url) = phone.and_then(|page| page.wide) {
        match fetch(&url).await {
            Fetch::Bytes(bytes) => return Fetch::Bytes((bytes, "play", false)),
            Fetch::Unavailable => return Fetch::Unavailable,
            Fetch::Missing => {}
        }
    }
    if let Some(app_id) = app_id {
        match steam_screenshot(app_id).await {
            Fetch::Bytes(bytes) => return Fetch::Bytes((bytes, "screenshot", false)),
            Fetch::Unavailable => return Fetch::Unavailable,
            Fetch::Missing => {}
        }
    }
    let name = match (app_id, slug) {
        _ if named.is_some() => named,
        (Some(id), _) => match (appdetails_name(id).await, slug) {
            (Some(name), _) => Some(name),
            (None, Some(slug)) => Some(store_name(app, slug).await),
            (None, None) => None,
        },
        (None, Some(slug)) => Some(store_name(app, slug).await),
        (None, None) => None,
    };
    let Some(name) = name else {
        return Fetch::Missing;
    };
    let prefs = art_prefs();
    let mut unanswered = false;
    for source in 0..3 {
        let (got, from) = match source {
            0 => (
                plain(ms_store_image(&name, "SuperHeroArt", "w=1920&q=90").await),
                "microsoft",
            ),
            1 => match prefs.steamgriddb_key.as_deref() {
                Some(key) => (
                    steamgriddb::hero(&name, Which::First, key, prefs.adult).await,
                    "steamgriddb",
                ),
                None => continue,
            },
            // A visual novel's screenshot: what is on screen when it is
            // played, the closest it has to wide art.
            _ => (vndb::screenshot(&name, prefs.adult).await, "vndb"),
        };
        match got {
            Fetch::Bytes((bytes, adult)) => return Fetch::Bytes((bytes, from, adult)),
            Fetch::Unavailable => unanswered = true,
            Fetch::Missing => {}
        }
    }
    if unanswered {
        Fetch::Unavailable
    } else {
        Fetch::Missing
    }
}

/// The first of a Steam game's screenshots, full size (1920x1080): a picture of
/// the game itself, for one whose store page has no library hero.
async fn steam_screenshot(app_id: u32) -> Fetch {
    let id = app_id.to_string();
    let resp = reqwest::Client::new()
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[("appids", id.as_str()), ("filters", "screenshots")])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(json) = store_json(resp).await else {
        return Fetch::Unavailable;
    };
    match screenshot_url(&json, &id) {
        Some(url) => fetch(&url).await,
        None => Fetch::Missing,
    }
}

/// The first full-size screenshot in an app details answer for `id`.
fn screenshot_url(json: &serde_json::Value, id: &str) -> Option<String> {
    json.get(id)?
        .get("data")?
        .get("screenshots")?
        .get(0)?
        .get("path_full")?
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
}

/// `slug`'s wide art in a parsed index, from its `heroes` (an index that
/// predates them has none).
fn hero_url_in(index: &serde_json::Value, slug: &str) -> Option<String> {
    index.get("heroes")?.get(slug)?.as_str().map(str::to_string)
}

/// [`hero_url_in`], and for an [`emulator_app`] the emulator's.
fn listed_hero(index: &serde_json::Value, slug: &str) -> Option<String> {
    hero_url_in(index, slug).or_else(|| hero_url_in(index, &emulator_app(slug)?))
}

/// The wide art the index has for the emulator of the title `slug`, dropping segments
/// off its end as [`url_in`] does.
fn emulator_hero_url_in(index: &serde_json::Value, slug: &str) -> Option<String> {
    let mut key = slug;
    loop {
        if let Some(found) = hero_url_in(index, key) {
            return Some(found);
        }
        let rest = key.strip_prefix("emu-")?;
        key = &key[.."emu-".len() + rest.rfind('-')?];
    }
}

/// Steam's wide art for `app_id`: the guessable path first, then wherever the
/// store's manifest says it lives (see [`library_capsule_urls`]).
async fn fetch_hero(app_id: u32) -> Fetch {
    let flat =
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_hero.jpg");
    match fetch(&flat).await {
        Fetch::Missing => {}
        found_or_offline => return found_or_offline,
    }
    first_of(library_capsule_urls(app_id, HERO_ASSETS).await).await
}

/// The wide art at most [`STAGE_MAX_WIDTH`] across, then softened, its
/// highlights rolled off and a picture still too bright on average brought
/// down whole, as far as `tune` asks (by default none of the three, see
/// [`StageTune`]). Done once per game, here: the webview then draws a plain
/// picture, with no filter to run again on every repaint
/// (WebKitGTK paints on the CPU on some machines, and a live blur over the
/// whole window would be most of a frame).
fn make_stage(bytes: &[u8], tune: &StageTune) -> Option<(Vec<u8>, &'static str)> {
    let art = without_bands(limited_reader(bytes)?.decode().ok()?);
    let art = no_wider_than(art, STAGE_MAX_WIDTH)?;
    let per_px = art.height() as f32 / 1000.0;
    let mut rgb = blurred(&art, tune.blur_right * per_px);
    if tune.blur_left != tune.blur_right {
        let soft = blurred(&art, tune.blur_left * per_px);
        let width = rgb.width() as f32;
        let (from, to) = (
            tune.split_from * width,
            tune.split_to.max(tune.split_from + 0.001) * width,
        );
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            let t = ((x as f32 - from) / (to - from)).clamp(0.0, 1.0);
            if t < 1.0 {
                let left = soft.get_pixel(x, y).0;
                for (c, l) in px.0.iter_mut().zip(left) {
                    *c = (f32::from(l) + (f32::from(*c) - f32::from(l)) * t).round() as u8;
                }
            }
        }
    }
    tone(&mut rgb, tune, tune.saturation);
    encode(&image::DynamicImage::ImageRgb8(rgb))
}

/// The luma at or under which a pixel can be part of a black band.
const BAND_LUMA: u8 = 18;

/// `art` without the black bands a picture can carry inside itself: a
/// screenshot of a game at a cinema shape inside a 16:9 frame (letterbox,
/// above and below), or a narrow one inside a wide frame (pillarbox, at the
/// sides). Fitted to the window, the bands stayed across it as black stripes
/// (Horizon Forbidden West's, picked in the shop, 14-12-2026).
///
/// A band is every line from an edge inwards that is near black all the way
/// across, a speck or two of noise allowed (1 pixel in 200). A dark sky with
/// any star or cloud in it is not one. Taken off only while at least half of
/// the picture is left, so a picture dark all over stays whole; two lines
/// more go with each band, the soft edge where the picture starts.
fn without_bands(art: image::DynamicImage) -> image::DynamicImage {
    let luma = art.to_luma8();
    let (w, h) = luma.dimensions();
    if w < 16 || h < 16 {
        return art;
    }
    let dark = |bright: usize, of: u32| bright * 200 <= of as usize;
    let row = |y: u32| {
        dark(
            (0..w)
                .filter(|&x| luma.get_pixel(x, y).0[0] > BAND_LUMA)
                .count(),
            w,
        )
    };
    let col = |x: u32| {
        dark(
            (0..h)
                .filter(|&y| luma.get_pixel(x, y).0[0] > BAND_LUMA)
                .count(),
            h,
        )
    };
    let band = |n: u32| if n == 0 { 0 } else { n + 2 };
    let top = band((0..h).take_while(|&y| row(y)).count() as u32);
    let bottom = band((0..h).rev().take_while(|&y| row(y)).count() as u32);
    let left = band((0..w).take_while(|&x| col(x)).count() as u32);
    let right = band((0..w).rev().take_while(|&x| col(x)).count() as u32);
    let (top, bottom) = if top + bottom <= h / 2 {
        (top, bottom)
    } else {
        (0, 0)
    };
    let (left, right) = if left + right <= w / 2 {
        (left, right)
    } else {
        (0, 0)
    };
    if top + bottom + left + right == 0 {
        return art;
    }
    art.crop_imm(left, top, w - left - right, h - top - bottom)
}

/// A game's cover standing in for the wide art it does not have: the middle of
/// the poster at the window's shape, blurred down to its colours
/// ([`COVER_STAGE_BLUR`]) and given some of them back, then toned like the
/// wide art. The way the console shows a game with no wide art.
fn make_cover_stage(bytes: &[u8], tune: &StageTune) -> Option<(Vec<u8>, &'static str)> {
    let art = limited_reader(bytes)?.decode().ok()?;
    let (w, h) = (art.width(), art.height());
    // 16:9 out of the middle of a 2:3 poster.
    let band = (u64::from(w) * 9 / 16).min(u64::from(h)) as u32;
    let art = art.crop_imm(0, (h - band) / 2, w, band.max(1));
    let height = (u64::from(art.height()) * u64::from(COVER_STAGE_WIDTH)
        / u64::from(art.width().max(1)))
    .max(1);
    let art = art.resize_exact(
        COVER_STAGE_WIDTH,
        u32::try_from(height).ok()?,
        image::imageops::FilterType::Triangle,
    );
    // A box blur run three times, the same at any sigma: a Gaussian this wide
    // costs a few hundred taps a pixel, for a softness nobody can tell apart.
    let sigma = tune.cover_blur * art.height() as f32 / 1000.0;
    let mut rgb = if sigma < 0.05 {
        art.to_rgb8()
    } else {
        art.fast_blur(sigma).into_rgb8()
    };
    tone(&mut rgb, tune, tune.cover_saturation);
    encode(&image::DynamicImage::ImageRgb8(rgb))
}

/// A game's icon standing in for the wide art of a game that has nothing else: in rows,
/// askew, over its own colour. One icon over the whole window shows its pixels, and its
/// sides cut off or pulled apart; repeated it is drawn smaller than it is.
fn make_icon_stage(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let icon = limited_reader(bytes)?.decode().ok()?;
    let icon = icon
        .resize_exact(
            ICON_TILE,
            ICON_TILE,
            image::imageops::FilterType::CatmullRom,
        )
        .into_rgba8();
    let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
    for px in icon.pixels() {
        let [r, g, b, a] = px.0.map(f32::from);
        for (total, c) in sum.iter_mut().zip([r, g, b]) {
            *total += c * a;
        }
        weight += a;
    }
    let ground = sum.map(|c| c / weight.max(1.0) * ICON_GROUND);

    let (width, height) = ICON_STAGE;
    let (tile, step) = (ICON_TILE as f32, (ICON_TILE + ICON_GAP) as f32);
    let (sin, cos) = ICON_TILT.to_radians().sin_cos();
    let stage = image::RgbImage::from_fn(width, height, |x, y| {
        let (x, y) = (
            x as f32 - width as f32 / 2.0,
            y as f32 - height as f32 / 2.0,
        );
        let (along, down) = (x * cos + y * sin, y * cos - x * sin);
        // Every other row starts half a step in.
        let shift = (down / step).floor().rem_euclid(2.0) * step / 2.0;
        let (u, v) = ((along + shift).rem_euclid(step), down.rem_euclid(step));
        let shape = in_rounded_square(u, v, tile, ICON_CORNER);
        let edge = tile - 1.0;
        let (u, v) = ((u - 0.5).clamp(0.0, edge), (v - 0.5).clamp(0.0, edge));
        let px = image::imageops::interpolate_bilinear(&icon, u, v);
        let [r, g, b, a] = px.map_or([0.0; 4], |px| px.0.map(f32::from));
        let over = shape * a / 255.0;
        let mixed: [f32; 3] =
            std::array::from_fn(|i| ground[i] + ([r, g, b][i] * ICON_LIGHT - ground[i]) * over);
        image::Rgb(mixed.map(|c| c.round() as u8))
    });
    encode(&image::DynamicImage::ImageRgb8(stage))
}

/// How much of the pixel at `x`, `y` is inside a square of `side` px with round corners:
/// all, none, or a part of it on the edge.
fn in_rounded_square(x: f32, y: f32, side: f32, corner: f32) -> f32 {
    let half = side / 2.0;
    let past = |at: f32| (at - half).abs() - (half - corner);
    let (dx, dy) = (past(x), past(y));
    let out = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner;
    (0.5 - out).clamp(0.0, 1.0)
}

/// `art` scaled down to `max` across if it is wider.
fn no_wider_than(art: image::DynamicImage, max: u32) -> Option<image::DynamicImage> {
    if art.width() <= max {
        return Some(art);
    }
    let height = (u64::from(art.height()) * u64::from(max) / u64::from(art.width())).max(1);
    Some(art.resize_exact(
        max,
        u32::try_from(height).ok()?,
        image::imageops::FilterType::CatmullRom,
    ))
}

/// `art` blurred by `sigma` px, or as it is for none.
fn blurred(art: &image::DynamicImage, sigma: f32) -> image::RgbImage {
    if sigma < 0.05 {
        art.to_rgb8()
    } else {
        art.blur(sigma).into_rgb8()
    }
}

/// Colour, exposure, then the highlights rolled off ([`roll_off`]) and a
/// picture still bright all over brought down whole (`mean_max`). A knee at or
/// above 1, or a cap at or above 1, leaves that step out.
fn tone(rgb: &mut image::RgbImage, tune: &StageTune, saturation: f32) {
    let to_linear: [f32; 256] = std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0));
    let roll = tune.knee < 1.0 && tune.ceiling > tune.knee;
    let mut luma_sum = 0.0f64;
    for px in rgb.pixels_mut() {
        if (saturation - 1.0).abs() > 0.001 {
            let mut rgba = [px.0[0], px.0[1], px.0[2], 255];
            saturate(&mut rgba, saturation);
            px.0 = [rgba[0], rgba[1], rgba[2]];
        }
        if (tune.exposure - 1.0).abs() > 0.001 {
            px.0 = px.0.map(|c| {
                (linear_to_srgb(to_linear[usize::from(c)] * tune.exposure) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8
            });
        }
        if roll {
            roll_off(&mut px.0, &to_linear, tune.knee, tune.ceiling);
        }
        let [r, g, b] = px.0.map(|c| to_linear[usize::from(c)]);
        luma_sum += f64::from(0.2126 * r + 0.7152 * g + 0.0722 * b);
    }
    let mean = (luma_sum / f64::from((rgb.width() * rgb.height()).max(1))) as f32;
    if tune.mean_max < 1.0 && mean > tune.mean_max {
        let k = tune.mean_max / mean;
        let dim: [u8; 256] = std::array::from_fn(|i| {
            (linear_to_srgb(to_linear[i] * k) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        });
        for px in rgb.pixels_mut() {
            px.0 = px.0.map(|c| dim[usize::from(c)]);
        }
    }
}

/// One pixel past the `knee` brought down toward the `ceiling` (see
/// [`StageTune`]). Its luminance is what is compressed, and
/// all three channels are scaled by the same factor, so a red sunset stays the
/// same red, only darker.
fn roll_off(px: &mut [u8; 3], to_linear: &[f32; 256], knee: f32, ceiling: f32) {
    let lin = px.map(|c| to_linear[usize::from(c)]);
    let luma = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    if luma <= knee {
        return;
    }
    let room = ceiling - knee;
    let rolled = knee + room * (1.0 - (-(luma - knee) / room).exp());
    let k = rolled / luma;
    for (c, l) in px.iter_mut().zip(lin) {
        *c = (linear_to_srgb(l * k) * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// CSS `saturate()`: each channel pushed away from the pixel's luminance.
fn saturate(px: &mut [u8; 4], amount: f32) {
    let [r, g, b, _] = px.map(f32::from);
    let luma = 0.213 * r + 0.715 * g + 0.072 * b;
    for c in &mut px[..3] {
        *c = (luma + (f32::from(*c) - luma) * amount)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
}

fn limited_reader(bytes: &[u8]) -> Option<image::ImageReader<std::io::Cursor<&[u8]>>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    Some(reader)
}

/// JPEG, or PNG when there is transparency to keep.
fn encode(img: &image::DynamicImage) -> Option<(Vec<u8>, &'static str)> {
    let mut out = Vec::new();
    if img.color().has_alpha() {
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .ok()?;
        Some((out, "png"))
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMB_QUALITY)
            .encode_image(&img.to_rgb8())
            .ok()?;
        Some((out, "jpg"))
    }
}

/// Target dimensions for a frame of `side` px, or `None` when the source is
/// within a quarter of that already. The *shorter* side is the one scaled to
/// `side`: the frame crops the art to fill, so both of its sides have to be
/// covered whatever the art's shape.
fn thumb_dims(w: u32, h: u32, side: u32) -> Option<(u32, u32)> {
    let short = w.min(h);
    if short == 0 || short <= side + side / 4 {
        return None;
    }
    let scale = f64::from(side) / f64::from(short);
    let fit = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    Some((fit(w), fit(h)))
}

/// FNV-1a over the whole file: stable across builds, which `DefaultHasher`
/// does not promise, and plenty to tell one cached image from the next.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Cache-name suffix for the vertical art, kept apart from the landscape
/// capsule cached as `{app_id}.jpg` by every build up to 1.0.4.
const PORTRAIT_SUFFIX: &str = "_600x900";

/// How we currently look a portrait up. **Bump this whenever `fetch_portrait`
/// learns a new place to look.**
///
/// A "this game has no vertical art" marker is only as true as the search that
/// produced it, and that bit me the first day: a build that only tried the
/// guessable URLs marked Europa Universalis V and Surviving Mars: Relaunched
/// as artless, and the very next build (the one that reads the store manifest
/// and *can* find their art) never asked again, because the marker was
/// already there. Stamping the marker with the strategy makes the old verdicts
/// expire on their own instead of outliving the code that reached them.
///
/// 3: added the hosted index, so every "artless" verdict reached before it
/// existed has to be re-asked, which is the whole population this release is
/// for.
///
/// 4: the manifest's 1x capsule is tried when its 2x turns out not to exist.
/// ARK: Survival Evolved sat on the landscape header because of a verdict
/// reached on the 2x alone.
///
/// 5: the Microsoft Store and GOG are asked by exact name, for games Steam
/// does not sell and for Steam games with only a header; and a store that
/// turned us away (429, offline) is no longer taken for "no art", which had
/// left Rust, Counter-Strike 2 and Dota 2 on the letter tile.
///
/// 6: VNDB, and SteamGridDB with the person's own key (discussion #140).
///
/// 7: console games by their title, and their screen as wide art.
///
/// 8: a phone's games by their name on Google Play, and its pictures.
///
/// 9: a disc's games by their title, and an emulator's app as the emulator.
const LOOKUP_STRATEGY: u32 = 9;

/// Steam publishes vertical art for older games later on, so a negative
/// verdict also expires with time, not just with a better search.
const MARKER_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);

/// The same for a phone's games, and how long their pictures from Google Play are kept:
/// the makers change those with every season and offer. Clash Royale's said `claim it
/// starting Dec 27` on 31-12-2026, and would have for good. A
/// picture the person picked is never looked at again.
const SEASON: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

fn ttl_of(file: &Path) -> std::time::Duration {
    let name = file.file_name().and_then(|n| n.to_str());
    match name.is_some_and(play::is_of_a_phone_game) {
        true => SEASON,
        false => MARKER_TTL,
    }
}

/// `true` if a "no vertical art" marker is still worth believing: written by
/// the search we run today, and recent enough. Anything else (missing, an older
/// strategy, stale, unreadable) means ask Steam again.
async fn marker_still_stands(marker: &std::path::Path) -> bool {
    let Ok(body) = tokio::fs::read_to_string(marker).await else {
        return false;
    };
    if body.trim().parse::<u32>() != Ok(LOOKUP_STRATEGY) {
        return false;
    }
    tokio::fs::metadata(marker)
        .await
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().map(|age| age < ttl_of(marker)).unwrap_or(true))
        .unwrap_or(false)
}

/// Report a game we found no art for, if we know it by slug.
///
/// A bare Steam app id is skipped on purpose: the index is keyed by slug, so a
/// row we can't name is a row nobody can act on.
fn report_no_cover(cover: &CoverKey, source: &str) {
    if let CoverKey::Slug(slug) = cover {
        hoard_agent::telemetry::no_cover(slug, source);
    }
}

/// Where the `slug -> cover URL` index lives. Static file on the marketing
/// site, so publishing a cover for a newly-popular game is a web deploy, not
/// an app release, which is the whole point of hosting an index instead of baking
/// the list into the binary.
const COVER_INDEX_URL: &str = "https://hoard.services/covers.json";

/// How long a downloaded index is trusted before we re-fetch it. A week: the
/// list changes when we add games to it, which is rare, and a stale entry
/// still points at working art.
const INDEX_TTL: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

/// The parsed index, loaded at most once per process. `None` means "not loaded
/// yet, or the last attempt failed": a failure must not be memoised, or one
/// offline launch would blank every non-Steam cover until the app restarts.
static COVER_INDEX: tokio::sync::Mutex<Option<std::sync::Arc<serde_json::Value>>> =
    tokio::sync::Mutex::const_new(None);

/// Fetch a non-Steam game's cover through the hosted index.
///
/// [`Fetch::Missing`] means the index loaded and this slug isn't in it: a real
/// verdict, worth a marker. An unreachable index or a dead URL is
/// [`Fetch::Unavailable`]: try again next launch.
async fn index_cover(slug: &str, dir: &std::path::Path) -> Fetch {
    match index_lookup(slug, dir).await {
        Some(url) => match fetch(&url).await {
            Fetch::Bytes(b) => Fetch::Bytes(b),
            // The index pointed somewhere dead. That's our list being wrong,
            // not the game having no art, so don't burn it in with a marker.
            Fetch::Missing | Fetch::Unavailable => Fetch::Unavailable,
        },
        None => match load_index(dir).await {
            // Index in hand and the slug isn't there: a real "no art" verdict.
            Some(_) => Fetch::Missing,
            None => Fetch::Unavailable,
        },
    }
}

/// The cover URL this index has for `slug`, if any.
async fn index_lookup(slug: &str, dir: &std::path::Path) -> Option<String> {
    let index = load_index(dir).await?;
    url_in(&index, slug)
}

/// `slug`'s URL in a parsed index.
///
/// An emulator's saves are tracked one row per title, `emu-<id>-<title>`, and
/// no list can name those: `emu-ryujinx-0000000000000001` is whichever game
/// that profile holds, and 25 people had it with no art between 15 Aug and
/// 10 Nov 2026. So an `emu-` slug with no entry of its own gets its
/// emulator's, found by dropping segments off the end. Longest first, because
/// ids have dashes too (`emu-retroarch-states`).
///
/// Before its emulator's art, a title gets the game's under any emulator:
/// `emu-any-0100f2c0115b6000` is Tears of the Kingdom whether Eden, Yuzu or
/// Ryujinx runs it, one row in the list for the six Switch emulators.
fn url_in(index: &serde_json::Value, slug: &str) -> Option<String> {
    if let Some(console) = slug.strip_prefix(CONSOLE) {
        let url = index.get("consoles")?.get(console)?.as_str()?;
        return Some(url.to_string());
    }
    let covers = index.get("covers")?;
    let url = |key: &str| covers.get(key).and_then(|u| u.as_str()).map(str::to_string);
    if let Some(found) = title_url_in(index, slug) {
        return Some(found);
    }
    let mut key = slug;
    loop {
        if let Some(found) = url(key) {
            return Some(found);
        }
        let rest = key.strip_prefix("emu-")?;
        key = &key[.."emu-".len() + rest.rfind('-')?];
    }
}

/// `slug`'s own art in a parsed index: its row, or for an emulator's title
/// the game's under any emulator. Never the emulator's logo.
fn title_url_in(index: &serde_json::Value, slug: &str) -> Option<String> {
    let covers = index.get("covers")?;
    let url = |key: &str| covers.get(key).and_then(|u| u.as_str()).map(str::to_string);
    if let Some(found) = url(slug) {
        return Some(found);
    }
    let rest = slug.strip_prefix("emu-")?;
    // Which dash ends the emulator's id is not known here, so each tail after
    // one is tried, longest first: `states-snes9x`, then `snes9x`.
    rest.match_indices('-')
        .map(|(at, _)| &rest[at + 1..])
        .filter(|title| !title.is_empty())
        .find_map(|title| url(&format!("emu-any-{title}")))
}

/// An emulator's title kept with its emulator's logo, before the list named
/// the game: the game's own art, once the list has it. `own` stamps a title
/// kept with its own art; without it, a kept cover may be the logo (every
/// title kept by 1.3.1 is either). Asked of the index in memory each time the
/// cover is read, so it costs nothing until the list gains the title.
async fn title_art_over_logo(
    slug: &str,
    dir: &std::path::Path,
    own: &std::path::Path,
) -> Option<Vec<u8>> {
    if !slug.starts_with("emu-") || tokio::fs::try_exists(own).await.unwrap_or(true) {
        return None;
    }
    let url = title_url_in(&*load_index(dir).await?, slug)?;
    match fetch(&url).await {
        Fetch::Bytes(bytes) => Some(bytes),
        Fetch::Missing | Fetch::Unavailable => None,
    }
}

/// Whether the index has art of `slug`'s own (see [`title_url_in`]). An index
/// that cannot be had says yes: no telling apart, no report.
async fn index_names_title(slug: &str, dir: &std::path::Path) -> bool {
    match load_index(dir).await {
        Some(index) => title_url_in(&index, slug).is_some(),
        None => true,
    }
}

/// The index, from memory, else disk (while fresh), else the network.
async fn load_index(dir: &std::path::Path) -> Option<std::sync::Arc<serde_json::Value>> {
    let mut slot = COVER_INDEX.lock().await;
    if let Some(index) = slot.as_ref() {
        return Some(index.clone());
    }

    // Kept alongside the cover images rather than in the app's data dir: it's
    // derived, and losing it costs exactly one download.
    let cached = dir.join("index.json");
    if index_cache_is_fresh(&cached).await {
        if let Some(parsed) = tokio::fs::read(&cached)
            .await
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        {
            let index = std::sync::Arc::new(parsed);
            *slot = Some(index.clone());
            return Some(index);
        }
    }

    let body = match fetch(COVER_INDEX_URL).await {
        Fetch::Bytes(b) => b,
        // Offline. A stale copy beats no covers at all, so fall back to
        // whatever is on disk regardless of age.
        Fetch::Missing | Fetch::Unavailable => {
            let parsed = tokio::fs::read(&cached)
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())?;
            let index = std::sync::Arc::new(parsed);
            *slot = Some(index.clone());
            return Some(index);
        }
    };

    let parsed: serde_json::Value = serde_json::from_slice(&body).ok()?;
    let _ = tokio::fs::create_dir_all(dir).await;
    let _ = tokio::fs::write(&cached, &body).await;
    let index = std::sync::Arc::new(parsed);
    *slot = Some(index.clone());
    Some(index)
}

async fn index_cache_is_fresh(path: &std::path::Path) -> bool {
    tokio::fs::metadata(path)
        .await
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().map(|age| age < INDEX_TTL).unwrap_or(false))
        .unwrap_or(false)
}

/// Fetch a game's vertical cover from Steam, in two tiers.
///
/// 1. **The flat legacy path**, `apps/<id>/library_600x900_2x.jpg`. One
///    request, and it answers for most of the catalog. Note the `_2x`: plain
///    `library_600x900.jpg` lies, it serves a 300×450 scaled copy, and the
///    poster is about 300 CSS px wide, so on any HiDPI screen that's visibly soft.
/// 2. **The store's asset manifest** for everything else. Recent releases
///    (Europa Universalis V, Surviving Mars: Relaunched and friends) publish each
///    asset type under its own hashed directory, so *every* guessable URL 404s and
///    the old code silently fell back to the landscape header, which is why
///    those games showed up as widescreen rectangles. See
///    [`library_capsule_urls`].
///
/// [`Fetch::Missing`] only when Steam positively says there's no vertical art:
/// a network error is not proof, and the caller writes a permanent marker on
/// that verdict.
async fn fetch_portrait(app_id: u32) -> Fetch {
    let flat = format!(
        "https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900_2x.jpg"
    );
    match fetch(&flat).await {
        Fetch::Bytes(b) => return Fetch::Bytes(b),
        // Offline: stop here rather than dragging the store API into it.
        Fetch::Unavailable => return Fetch::Unavailable,
        Fetch::Missing => {}
    }
    first_of(library_capsule_urls(app_id, PORTRAIT_ASSETS).await).await
}

/// The first of the listed URLs that answers with an image.
async fn first_of(listed: Capsule) -> Fetch {
    match listed {
        Capsule::At(urls) => {
            for url in urls {
                match fetch(&url).await {
                    Fetch::Missing => {}
                    found_or_offline => return found_or_offline,
                }
            }
            Fetch::Missing
        }
        Capsule::Absent => Fetch::Missing,
        Capsule::Unavailable => Fetch::Unavailable,
    }
}

/// The manifest's names for the vertical capsule, the 2x first.
const PORTRAIT_ASSETS: &[&str] = &["library_capsule_2x", "library_capsule"];
/// The manifest's name for the wide library art. Its 2x is 3840 px across,
/// twice anything the page draws it at.
const HERO_ASSETS: &[&str] = &["library_hero"];

/// What Steam's asset manifest says about one kind of a game's art.
enum Capsule {
    /// The manifest lists that art at these URLs, best first.
    At(Vec<String>),
    /// The manifest came back and this game has none of that art.
    Absent,
    /// The manifest was unreachable: no verdict either way.
    Unavailable,
}

/// Ask Steam's store service where one kind of a game's art lives: the
/// manifest's `keys` for it, [`PORTRAIT_ASSETS`] or [`HERO_ASSETS`].
///
/// The vertical capsule is the case that made this necessary.
///
/// Newer store items keep every asset in a per-asset hashed directory
/// (`store_item_assets/steam/apps/<id>/<40-hex>/library_600x900_2x.jpg`), and
/// that hash appears in no other public endpoint: `appdetails` exposes only
/// the header and the small capsules, each under a *different* hash. So
/// `GetItems` is the one public answer to "where is this game's 600×900 art",
/// and it also says whether the game has one at all.
async fn library_capsule_urls(app_id: u32, keys: &[&str]) -> Capsule {
    let input = serde_json::json!({
        "ids": [{ "appid": app_id }],
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true },
    })
    .to_string();
    let resp = reqwest::Client::new()
        .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
        .query(&[("input_json", input.as_str())])
        .send()
        .await;
    let json: serde_json::Value = match resp {
        Ok(r) if r.status().is_success() => match r.json().await {
            Ok(j) => j,
            Err(_) => return Capsule::Unavailable,
        },
        // A 4xx here means we asked wrong, not that the art is missing; either
        // way there's nothing to learn, and a marker would be a lie.
        _ => return Capsule::Unavailable,
    };
    match assets_of(&json).map(|assets| capsule_paths(assets, keys)) {
        // Manifest present, no library capsule in it: the game really has none.
        Some(paths) if paths.is_empty() => Capsule::Absent,
        Some(paths) => Capsule::At(
            paths
                .iter()
                .map(|path| {
                    format!("https://shared.cloudflare.steamstatic.com/store_item_assets/{path}")
                })
                .collect(),
        ),
        None => Capsule::Unavailable,
    }
}

/// The `assets` object of the single item in a `GetItems` response.
fn assets_of(json: &serde_json::Value) -> Option<&serde_json::Value> {
    json.get("response")?
        .get("store_items")?
        .as_array()?
        .first()?
        .get("assets")
}

/// Resolve an asset manifest to the CDN-relative paths of the art under `keys`,
/// in their order: for the vertical capsule the 2x (the true 600×900) first and
/// the 1x after it.
///
/// `asset_url_format` is a template (`steam/apps/<id>/${FILENAME}?t=<epoch>`) and
/// the capsule entry is the filename to substitute in, itself possibly
/// prefixed by that asset's hash directory.
///
/// Both, because a listed file is not a file that exists: ARK: Survival
/// Evolved (346110) lists a `library_600x900_2x.jpg` that 404s, next to a 1x
/// that is a real 600×900. Taking the manifest at its word left it on the
/// landscape header.
/// What the store's manifest calls the vertical art Steam made itself.
const STEAM_MADE_PORTRAIT: &str = "portrait.png";

fn capsule_paths(assets: &serde_json::Value, keys: &[&str]) -> Vec<String> {
    let Some(format) = assets.get("asset_url_format").and_then(|f| f.as_str()) else {
        return Vec::new();
    };
    let mut paths: Vec<String> = keys
        .iter()
        .filter_map(|key| assets.get(key)?.as_str())
        // A game that never had vertical art uploaded gets one made by Steam
        // out of its header, the wide picture letterboxed over a blur of
        // itself, and the manifest names it `portrait.png` (Rune Classic's,
        // 2026). Not the game's art: the stores after Steam have some.
        .filter(|file| *file != STEAM_MADE_PORTRAIT)
        .map(|file| format.replace("${FILENAME}", file))
        .collect();
    paths.dedup();
    paths
}

/// Returns `true` if the game has a user-set custom cover on disk, or with
/// `background`, a custom background.
#[tauri::command]
pub async fn has_custom_cover(
    app: tauri::AppHandle,
    key: String,
    background: Option<bool>,
) -> Result<bool, String> {
    let cover = CoverKey::parse(&key).ok_or_else(|| format!("cover: bad key {key:?}"))?;
    let stems = stems_for(&app, &cover).await;
    let dir = own_dir(&app).await?;
    let own = Own::from_flag(background);
    tokio::task::spawn_blocking(move || find_custom(&dir, &stems, own).is_some())
        .await
        .map_err(|e| e.to_string())
}

/// Copy a user-selected image into [`own_dir`] as a custom cover for the
/// given game, or with `background`, as the picture behind its page. The file
/// is stored as `{key}_custom.{ext}` (`_custom_hero` for a background)
/// preserving the original extension. Any previous one is replaced.
#[tauri::command]
pub async fn set_custom_cover(
    app: tauri::AppHandle,
    key: String,
    source_path: String,
    background: Option<bool>,
) -> Result<(), String> {
    let src = std::path::Path::new(&source_path);
    if !src.exists() {
        return Err(format!("source file does not exist: {source_path}"));
    }

    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_lowercase();

    let (cover, own) = game_and_kind(&key, background)?;
    let dest = fresh_custom_slot(&app, &cover, own, &ext).await?;
    tokio::fs::copy(src, &dest)
        .await
        .map_err(|e| e.to_string())?;
    worn::tell(&app, &cover, own, LookPick::File).await;
    Ok(())
}

fn game_and_kind(key: &str, background: Option<bool>) -> Result<(CoverKey, Own), String> {
    let cover = CoverKey::parse(key).ok_or_else(|| format!("cover: bad key {key:?}"))?;
    Ok((cover, Own::from_flag(background)))
}

/// Where a game's own cover (or background) goes as an `ext` file, with any earlier
/// one, of whatever extension, already gone.
async fn fresh_custom_slot(
    app: &AppHandle,
    cover: &CoverKey,
    own: Own,
    ext: &str,
) -> Result<PathBuf, String> {
    let dir = own_dir(app).await?;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| e.to_string())?;
    drop_custom(app, &dir, cover, own).await;
    Ok(dir.join(format!("{}{}.{ext}", cover.stem(), own.suffix())))
}

/// Takes a game's own picture away, with the link it came from. Under both its names,
/// or giving it up would surface one set years ago under the app-id filename.
async fn drop_custom(app: &AppHandle, dir: &Path, cover: &CoverKey, own: Own) {
    for stem in stems_for(app, cover).await {
        for ext in CUSTOM_EXTENSIONS {
            let old = dir.join(format!("{stem}{}.{ext}", own.suffix()));
            let _ = tokio::fs::remove_file(&old).await;
        }
        worn::note_link(dir, &stem, own, None);
    }
}

// ---- art picked by hand: the «Covers and backgrounds» shop
//
// The shop lists the pictures of the games a name looks like from three
// stores: Steam's, and the Microsoft Store's and GOG's (chosen on 19-12-2026),
// which need no key and often have larger art (Hades: a 1440×2160 cover at
// Microsoft, 600×900 at Steam). The window draws them straight from each
// store's CDN, with its store and its size in pixels on it. Only the one
// picked is downloaded, here, into the slot a picture of your own goes in:
// nothing is hosted by us.

/// How many games the shop lists for one name.
const ART_GAMES: usize = hoard_agent::catalog::ART_SEARCH_LIMIT;

/// Store results that are not a game: their art is the game's, or none.
const NOT_A_GAME: &[&str] = &[
    "soundtrack",
    "ost",
    "demo",
    "artbook",
    "playtest",
    "sdk",
    "server",
];

/// Where a picture of Steam's is served from, for a path in its asset manifest.
const STORE_ASSETS: &str = "https://shared.cloudflare.steamstatic.com/store_item_assets/";

/// The biggest picture the shop downloads: Steam's widest art is a few MB.
const ART_MAX_BYTES: usize = 32 * 1024 * 1024;

/// One game the shop offers pictures of. A picture may still not load (an
/// old game the store dropped): the window leaves out what does not.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtGame {
    pub name: String,
    /// The game's key in the window: `steam-<app id>`, or the store's name
    /// and its own id for a game only another store sells.
    pub id: String,
    /// Steam's app id, which its screenshots are asked by
    /// ([`art_screenshots`]); none for a game Steam does not sell.
    pub app_id: Option<u32>,
    /// Every word asked for is in the name: see `hoard_core::ipc::ArtMatch`.
    pub whole: bool,
    /// Its covers and wide art from every store that has the game, Steam's
    /// first; the other stores' screenshots too, which come with the rest.
    pub pictures: Vec<ArtPic>,
}

/// Which store a picture in the shop comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtStore {
    Steam,
    Microsoft,
    Gog,
    Vndb,
    SteamGridDb,
}

/// What a picture is: a cover, a game's wide art, or a screenshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PicKind {
    Cover,
    Hero,
    Shot,
}

/// One picture the shop offers: `thumb` for the shelf, `full` for the one
/// picked, downloaded and used.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ArtPic {
    pub thumb: String,
    pub full: String,
    pub kind: PicKind,
    pub store: ArtStore,
    /// Its size in pixels when the store says (the Microsoft Store does); the
    /// window asks [`art_size`] for the rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

impl ArtPic {
    fn new(kind: PicKind, store: ArtStore, thumb: String, full: String) -> Self {
        ArtPic {
            thumb,
            full,
            kind,
            store,
            width: None,
            height: None,
        }
    }
}

/// A game another store sells, with its pictures, before it is matched with
/// the games Steam has.
#[derive(Debug)]
struct StoreGame {
    name: String,
    id: String,
    pictures: Vec<ArtPic>,
}

/// One screenshot: small for the shelf, full size for the one picked.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Shot {
    pub thumb: String,
    pub full: String,
}

/// A game's art as the shop draws it: the cover large and small, the wide art.
struct ArtUrls {
    cover: String,
    cover_small: String,
    hero: String,
}

/// The games whose pictures the shop offers for `query`, best first.
///
/// The catalogue's first: the service compares the names
/// (`catalog::art_matches`). Then the store's, for a game too new or too
/// small for the catalogue, held to the same rules
/// (`hoard_agent::catalog::art_matches`), so a name that only shares a word
/// stays out. When some game has every word, only those are kept; otherwise
/// what comes back is the series. Then one ask to Steam for where all of
/// their covers and wide art are. The Microsoft Store and GOG are asked at
/// the same time ([`other_store_games`]): their pictures of a game Steam has
/// go with it, and a game only they sell is added ([`add_other_stores`]).
#[tauri::command]
pub async fn art_search(app: AppHandle, query: String) -> Result<Vec<ArtGame>, String> {
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let state = app.state::<crate::state::AppState>();
    let prefs = art_prefs();
    let (catalogue, store, others) = tokio::join!(
        crate::commands::catalog::art_matches(&state, &query),
        steam_store_search(&query),
        other_store_games(&query, &prefs)
    );
    let store = store.unwrap_or_default();
    // The store ranks by how much a game is played; the catalogue cannot.
    let popular: Vec<u64> = store.iter().map(|(id, _)| u64::from(*id)).collect();
    let store: Vec<(String, u64)> = store
        .into_iter()
        .filter(|(_, name)| !names_not_a_game(name))
        .map(|(id, name)| (name, u64::from(id)))
        .collect();
    let store = hoard_agent::catalog::art_matches(
        &query,
        store.iter().map(|(name, id)| (name.as_str(), Some(*id))),
        ART_GAMES,
    );
    let games = merge_art_matches(catalogue, store, &popular, ART_GAMES);
    let ids: Vec<u32> = games
        .iter()
        .filter_map(|g| u32::try_from(g.steam_app_id).ok())
        .collect();
    let mut urls = art_urls(&ids).await;
    let mut games: Vec<ArtGame> = games
        .into_iter()
        .filter_map(|g| {
            let app_id = u32::try_from(g.steam_app_id).ok()?;
            let art = urls.remove(&app_id).unwrap_or_else(|| flat_art(app_id));
            Some(ArtGame {
                name: g.name,
                id: format!("steam-{app_id}"),
                app_id: Some(app_id),
                whole: g.whole,
                pictures: vec![
                    ArtPic::new(PicKind::Cover, ArtStore::Steam, art.cover_small, art.cover),
                    ArtPic::new(PicKind::Hero, ArtStore::Steam, art.hero.clone(), art.hero),
                ],
            })
        })
        .collect();
    add_other_stores(&query, &mut games, others, ART_GAMES);
    Ok(games)
}

/// Whether two stores' names are the same game: the same letters and digits,
/// or one an edition of the other (`Cyberpunk 2077: Ultimate Edition`).
fn same_game(a: &str, b: &str) -> bool {
    let (bare_a, bare_b) = (bare_name(a), bare_name(b));
    same_name(a, &bare_b) || edition_of(a, &bare_b) || edition_of(b, &bare_a)
}

/// `others` into `games`. The pictures of a game the list has go with it,
/// after Steam's. A game it lacks is added when its name answers `query` the
/// way the list's do: only the ones with every word when any game has them
/// all, the series otherwise; up to `limit` games in all.
fn add_other_stores(query: &str, games: &mut Vec<ArtGame>, others: Vec<StoreGame>, limit: usize) {
    let mut left: Vec<Option<StoreGame>> = Vec::new();
    for other in others {
        match games.iter_mut().find(|g| same_game(&g.name, &other.name)) {
            Some(game) => game.pictures.extend(other.pictures),
            None => left.push(Some(other)),
        }
    }
    let names: Vec<(String, u64)> = left
        .iter()
        .enumerate()
        .filter_map(|(at, g)| Some((g.as_ref()?.name.clone(), at as u64)))
        .collect();
    let hits = hoard_agent::catalog::art_matches(
        query,
        names.iter().map(|(name, at)| (name.as_str(), Some(*at))),
        limit,
    );
    let had_whole = games.iter().any(|g| g.whole);
    let any_whole = had_whole || hits.iter().any(|h| h.whole);
    if any_whole && !had_whole {
        games.retain(|g| g.whole);
    }
    for hit in hits.into_iter().filter(|h| h.whole == any_whole) {
        let Some(other) = usize::try_from(hit.steam_app_id)
            .ok()
            .and_then(|at| left.get_mut(at)?.take())
        else {
            continue;
        };
        // Two of theirs can be one game (an edition of the other).
        if let Some(game) = games.iter_mut().find(|g| same_game(&g.name, &other.name)) {
            game.pictures.extend(other.pictures);
            continue;
        }
        if games.len() >= limit {
            break;
        }
        games.push(ArtGame {
            name: other.name,
            id: other.id,
            app_id: None,
            whole: hit.whole,
            pictures: other.pictures,
        });
    }
}

/// The games the Microsoft Store, GOG, VNDB and (with the person's key)
/// SteamGridDB have for `query`, with their pictures, in that order. Empty for
/// a store that cannot be asked: Steam's are still there.
async fn other_store_games(query: &str, prefs: &ArtPrefs) -> Vec<StoreGame> {
    let grid = async {
        match prefs.steamgriddb_key.as_deref() {
            Some(key) => steamgriddb::games(query, key, prefs.adult).await,
            None => Vec::new(),
        }
    };
    let (microsoft, gog, novels, grid) = tokio::join!(
        ms_store_games(query),
        gog_store_games(query),
        vndb::games(query, prefs.adult),
        grid
    );
    microsoft
        .into_iter()
        .chain(gog)
        .chain(novels)
        .chain(grid)
        .collect()
}

/// How many products of each other store the shop looks at for one name.
const OTHER_STORE_GAMES: usize = 10;

/// The Microsoft Store's games for `query`: one search, then one ask for all
/// of their pictures.
async fn ms_store_games(query: &str) -> Vec<StoreGame> {
    let client = reqwest::Client::new();
    let search = client
        .get(MS_SEARCH_URL)
        .query(&[
            ("query", query),
            ("market", "US"),
            ("languages", "en-US"),
            ("productFamilyNames", "Games"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(found) = store_json(search).await else {
        return Vec::new();
    };
    let ids = ms_product_ids(&found);
    if ids.is_empty() {
        return Vec::new();
    }
    let products = client
        .get(MS_PRODUCT_URL)
        .query(&[
            ("bigIds", ids.join(",").as_str()),
            ("market", "US"),
            ("languages", "en-US"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(products) = store_json(products).await else {
        return Vec::new();
    };
    let mut games = ms_games(&products);
    games.sort_by_key(|g| ids.iter().position(|id| g.id.ends_with(id.as_str())));
    games
}

/// Every product id in a Microsoft Store search answer, in its order, once.
fn ms_product_ids(found: &serde_json::Value) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let products = found
        .get("Results")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| r.get("Products")?.as_array())
        .flatten();
    for p in products {
        let id = text_at(p, "ProductId");
        if !id.is_empty() && !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
        }
    }
    ids.truncate(OTHER_STORE_GAMES);
    ids
}

/// The games in a Microsoft Store products answer (add-ons left out), each
/// with its poster as the cover, its wide art and its screenshots, sized as
/// the store says. Thumbnails are the store's own copies at a width asked for.
fn ms_games(products: &serde_json::Value) -> Vec<StoreGame> {
    let https = |uri: &str| match uri.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => uri.to_string(),
    };
    let mut games = Vec::new();
    for p in products
        .get("Products")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
    {
        if text_at(p, "ProductKind") != "Game" {
            continue;
        }
        let Some(props) = p.get("LocalizedProperties").and_then(|l| l.get(0)) else {
            continue;
        };
        let name = text_at(props, "ProductTitle").trim().to_string();
        let id = text_at(p, "ProductId");
        if name.is_empty() || id.is_empty() {
            continue;
        }
        let mut pictures: Vec<ArtPic> = Vec::new();
        for (purpose, kind, thumb_width) in [
            ("Poster", PicKind::Cover, 300),
            ("SuperHeroArt", PicKind::Hero, 640),
            ("Screenshot", PicKind::Shot, 640),
        ] {
            let images = props
                .get("Images")
                .and_then(|i| i.as_array())
                .into_iter()
                .flatten()
                .filter(|i| text_at(i, "ImagePurpose") == purpose);
            for image in images {
                let full = https(text_at(image, "Uri"));
                if !full.starts_with("https://") || pictures.iter().any(|p| p.full == full) {
                    continue;
                }
                let size = |key: &str| {
                    image
                        .get(key)
                        .and_then(|v| v.as_u64())
                        .and_then(|v| u32::try_from(v).ok())
                        .filter(|v| *v > 0)
                };
                pictures.push(ArtPic {
                    thumb: format!("{full}?w={thumb_width}&q=80"),
                    full,
                    kind,
                    store: ArtStore::Microsoft,
                    width: size("Width"),
                    height: size("Height"),
                });
            }
        }
        if !pictures.is_empty() {
            games.push(StoreGame {
                name,
                id: format!("microsoft-{id}"),
                pictures,
            });
        }
    }
    games
}

/// GOG's games for `query`, from its public catalogue search, which carries
/// every picture already.
async fn gog_store_games(query: &str) -> Vec<StoreGame> {
    let like = format!("like:{query}");
    let limit = OTHER_STORE_GAMES.to_string();
    let search = reqwest::Client::new()
        .get(GOG_SEARCH_URL)
        .query(&[
            ("limit", limit.as_str()),
            ("query", like.as_str()),
            ("productType", "in:game,pack"),
            ("locale", "en-US"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    match store_json(search).await {
        Some(found) => gog_games(&found),
        None => Vec::new(),
    }
}

/// The games in a GOG catalogue answer: the vertical cover (342×482, small,
/// drawn as it is), the wide art behind its Galaxy page (without the logo
/// its store banner has) and the screenshots. A screenshot's address holds a
/// `{formatter}` for the size: none is the one uploaded, `ggvgm` a 510 px copy.
fn gog_games(found: &serde_json::Value) -> Vec<StoreGame> {
    let https = |v: &serde_json::Value, key: &str| {
        v.get(key)?
            .as_str()
            .filter(|u| u.starts_with("https://"))
            .map(str::to_string)
    };
    let mut games = Vec::new();
    for p in found
        .get("products")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
    {
        let name = text_at(p, "title").trim().to_string();
        let id = match p.get("id") {
            Some(serde_json::Value::String(id)) => id.clone(),
            Some(serde_json::Value::Number(id)) => id.to_string(),
            _ => continue,
        };
        if name.is_empty() {
            continue;
        }
        let mut pictures = Vec::new();
        if let Some(cover) = https(p, "coverVertical") {
            pictures.push(ArtPic::new(
                PicKind::Cover,
                ArtStore::Gog,
                cover.clone(),
                cover,
            ));
        }
        if let Some(hero) = https(p, "galaxyBackgroundImage") {
            let thumb = gog_sized(&hero, "product_card_v2_mobile_slider_639");
            pictures.push(ArtPic::new(PicKind::Hero, ArtStore::Gog, thumb, hero));
        }
        let shots = p
            .get("screenshots")
            .and_then(|s| s.as_array())
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str())
            .filter(|s| s.starts_with("https://") && s.contains("_{formatter}"));
        for shot in shots {
            pictures.push(ArtPic::new(
                PicKind::Shot,
                ArtStore::Gog,
                shot.replace("{formatter}", "ggvgm"),
                shot.replace("_{formatter}", ""),
            ));
        }
        if !pictures.is_empty() {
            games.push(StoreGame {
                name,
                id: format!("gog-{id}"),
                pictures,
            });
        }
    }
    games
}

/// A GOG picture's address at one of its sizes: `<hash>.jpg` becomes
/// `<hash>_<formatter>.jpg`. As it is when it has no extension to put it before.
fn gog_sized(url: &str, formatter: &str) -> String {
    match url.rsplit_once('.') {
        Some((stem, ext)) if !stem.ends_with('/') && !ext.contains('/') => {
            format!("{stem}_{formatter}.{ext}")
        }
        _ => url.to_string(),
    }
}

/// The catalogue's matches, then the store's it lacks, once each: only the
/// whole ones when there are any, the series when there are none. Those of
/// the catalogue's the store also found go first, in the store's order
/// (`popular`): `elden` is Elden Ring before Elden: Path of the Forgotten.
fn merge_art_matches(
    mut catalogue: Vec<hoard_core::ipc::ArtMatch>,
    store: Vec<hoard_core::ipc::ArtMatch>,
    popular: &[u64],
    limit: usize,
) -> Vec<hoard_core::ipc::ArtMatch> {
    let place = |id: u64| popular.iter().position(|p| *p == id).unwrap_or(usize::MAX);
    catalogue.sort_by_key(|g| place(g.steam_app_id));
    let any_whole = catalogue.iter().chain(&store).any(|g| g.whole);
    let mut seen = std::collections::HashSet::new();
    catalogue
        .into_iter()
        .chain(store)
        .filter(|g| g.whole == any_whole && seen.insert(g.steam_app_id))
        .take(limit)
        .collect()
}

/// A store result named as a soundtrack, a demo, a server: not a game.
fn names_not_a_game(name: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| NOT_A_GAME.contains(&w))
}

/// The guessable paths of a game's cover and wide art, for one the store's
/// manifest says nothing about.
fn flat_art(app_id: u32) -> ArtUrls {
    let base = format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}");
    ArtUrls {
        cover: format!("{base}/library_600x900_2x.jpg"),
        cover_small: format!("{base}/library_600x900.jpg"),
        hero: format!("{base}/library_hero.jpg"),
    }
}

/// Where Steam keeps each game's cover and wide art, in one ask for them all
/// (the store's `GetItems`, as [`library_capsule_urls`] does for one). A game
/// it says nothing of is left out, for [`flat_art`]. Its answers come in the
/// order asked, and one for a game the store no longer sells is empty.
async fn art_urls(ids: &[u32]) -> HashMap<u32, ArtUrls> {
    let mut found = HashMap::new();
    if ids.is_empty() {
        return found;
    }
    let asked: Vec<serde_json::Value> = ids
        .iter()
        .map(|id| serde_json::json!({ "appid": id }))
        .collect();
    let input = serde_json::json!({
        "ids": asked,
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true },
    })
    .to_string();
    let sent = reqwest::Client::new()
        .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
        .query(&[("input_json", input.as_str())])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(json) = store_json(sent).await else {
        return found;
    };
    let items = json
        .get("response")
        .and_then(|r| r.get("store_items"))
        .and_then(|i| i.as_array());
    for item in items.into_iter().flatten() {
        let Some(id) = item
            .get("appid")
            .and_then(|v| v.as_u64())
            .and_then(|v| u32::try_from(v).ok())
            .filter(|id| *id != 0)
        else {
            continue;
        };
        let Some(assets) = item.get("assets") else {
            continue;
        };
        let flat = flat_art(id);
        let at = |keys: &[&str]| {
            capsule_paths(assets, keys)
                .into_iter()
                .next()
                .map(|path| format!("{STORE_ASSETS}{path}"))
        };
        // The manifest's 2x and 1x; one alone stands in for both.
        let large = at(&PORTRAIT_ASSETS[..1]);
        let small = at(&PORTRAIT_ASSETS[1..]);
        found.insert(
            id,
            ArtUrls {
                cover: large.clone().or(small.clone()).unwrap_or(flat.cover),
                cover_small: small.or(large).unwrap_or(flat.cover_small),
                hero: at(HERO_ASSETS).unwrap_or(flat.hero),
            },
        );
    }
    found
}

/// A game's screenshots, full size, for the shop's backgrounds. Empty when the
/// store has none or cannot be asked: the game's wide art is still there.
#[tauri::command]
pub async fn art_screenshots(app_id: u32) -> Vec<Shot> {
    let id = app_id.to_string();
    let sent = reqwest::Client::new()
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[("appids", id.as_str()), ("filters", "screenshots")])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(json) = store_json(sent).await else {
        return Vec::new();
    };
    screenshot_urls(&json, &id)
}

/// Every screenshot in an app details answer for `id`, small and full size.
fn screenshot_urls(json: &serde_json::Value, id: &str) -> Vec<Shot> {
    let https = |s: &serde_json::Value, key: &str| {
        s.get(key)?
            .as_str()
            .filter(|u| u.starts_with("https://"))
            .map(str::to_string)
    };
    json.get(id)
        .and_then(|a| a.get("data"))
        .and_then(|d| d.get("screenshots"))
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let full = https(s, "path_full")?;
            let thumb = https(s, "path_thumbnail").unwrap_or_else(|| full.clone());
            Some(Shot { thumb, full })
        })
        .collect()
}

/// Download a picture picked in the shop into the slot [`set_custom_cover`]
/// fills from a file: the game's own cover, or with `background`, the picture
/// behind its page. Only the shop's pictures, at their largest
/// ([`largest_picture`]), and only what is a picture; any earlier one of the
/// game's own is replaced. Its link goes to the account's other machines, which
/// download their own ([`worn`]).
#[tauri::command]
pub async fn set_custom_cover_from_url(
    app: tauri::AppHandle,
    key: String,
    url: String,
    background: Option<bool>,
) -> Result<(), String> {
    let (cover, own) = game_and_kind(&key, background)?;
    let (bytes, ext) = largest_picture(&url).await?;
    let dest = fresh_custom_slot(&app, &cover, own, ext).await?;
    tokio::fs::write(&dest, &bytes)
        .await
        .map_err(|e| e.to_string())?;
    worn::note_link(&own_dir(&app).await?, &cover.stem(), own, Some(&url));
    worn::tell(&app, &cover, own, LookPick::Value { value: url }).await;
    Ok(())
}

/// A picture the shop listed at its largest: a screenshot as it was uploaded
/// when Steam still has that size ([`as_uploaded`]), else as listed. The size
/// the shop shows on it ([`art_size`]) is this one's.
async fn largest_picture(url: &str) -> Result<(Vec<u8>, &'static str), String> {
    if let Some(big) = as_uploaded(url) {
        if let Ok(picture) = shop_picture(&big).await {
            return Ok(picture);
        }
    }
    shop_picture(url).await
}

/// A picture the shop listed, downloaded and checked: one of the stores'
/// ([`is_shop_picture`]), not past [`ART_MAX_BYTES`], and a picture by its
/// own first bytes. With the extension its format goes by.
async fn shop_picture(url: &str) -> Result<(Vec<u8>, &'static str), String> {
    if !is_shop_picture(url) {
        return Err(format!("cover: not one of the shop's pictures: {url}"));
    }
    let bytes = match fetch(url).await {
        Fetch::Bytes(b) => b,
        Fetch::Missing => return Err("cover: the store has no such picture".to_string()),
        Fetch::Unavailable => return Err("cover: the store could not be reached".to_string()),
    };
    if bytes.len() > ART_MAX_BYTES {
        return Err(format!(
            "cover: {} bytes is too big for a picture",
            bytes.len()
        ));
    }
    let ext = picture_ext(&bytes).ok_or("cover: the download is not a picture")?;
    Ok((bytes, ext))
}

/// The extension a picture goes by, read from its own first bytes; None for
/// what is not one. Only formats a custom picture may be ([`CUSTOM_EXTENSIONS`]).
fn picture_ext(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Jpeg => Some("jpg"),
        image::ImageFormat::Png => Some("png"),
        image::ImageFormat::WebP => Some("webp"),
        image::ImageFormat::Gif => Some("gif"),
        image::ImageFormat::Bmp => Some("bmp"),
        image::ImageFormat::Tiff => Some("tif"),
        _ => None,
    }
}

/// The screenshot as it was uploaded, before the store cut it down to the
/// size it shows: `ss_<hash>.1920x1080.jpg` is `ss_<hash>.jpg`, which for
/// some games is 3840 × 2160 (Elden Ring, checked 14-12-2026). None for a URL
/// that carries no size.
fn as_uploaded(url: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(url).ok()?;
    let (dir, file) = url.path().rsplit_once('/')?;
    let mut parts: Vec<&str> = file.split('.').collect();
    if parts.len() < 3 {
        return None;
    }
    let (w, h) = parts[parts.len() - 2].split_once('x')?;
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !number(w) || !number(h) {
        return None;
    }
    parts.remove(parts.len() - 2);
    let path = format!("{dir}/{}", parts.join("."));
    url.set_path(&path);
    Some(url.into())
}

/// A name the user reads, made safe for a file on Windows as well as here:
/// none of the characters NTFS refuses, no leading dot (hidden here), no
/// trailing dot or space (dropped by Windows), not a device name, not empty,
/// not past 120 characters.
fn picture_file_stem(name: &str) -> String {
    let swapped: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let joined = swapped.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(120).collect();
    let stem = cut.trim_start_matches('.').trim_end_matches(['.', ' ']);
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"];
    if stem.is_empty() {
        "Hoard".to_string()
    } else if DEVICES.contains(&stem.to_ascii_uppercase().as_str()) {
        format!("{stem}_")
    } else {
        stem.to_string()
    }
}

/// Save a copy of a picture from the shop in the user's pictures folder,
/// under `Hoard`, where a Wrapped card goes (`wrapple_save_card`): to use as
/// the desktop's background, say. A screenshot is saved as it was uploaded
/// when Steam still has that size ([`as_uploaded`]). `name` is the file's
/// name without its extension; a file already there keeps its name and this
/// one is numbered. Returns where it went. Nothing about the game changes.
#[tauri::command]
pub async fn save_art_copy(
    app: tauri::AppHandle,
    url: String,
    name: String,
) -> Result<String, String> {
    let (bytes, ext) = largest_picture(&url).await?;
    keep_picture_copy(&app, &bytes, ext, &name).await
}

/// How much of a picture is read for its size: the header is in the first
/// few KB, unless a large colour profile or thumbnail comes first.
const HEAD_BYTES: [usize; 2] = [64 * 1024, 512 * 1024];

/// How many pictures are sized at once: a shelf asks for every one it shows.
static SIZE_SLOTS: LazyLock<tokio::sync::Semaphore> =
    LazyLock::new(|| tokio::sync::Semaphore::new(6));

/// A picture's size in pixels, as the shop shows it on each one a store gives
/// none for: the size Download and Use get ([`largest_picture`]). Read from
/// the picture's first bytes, one ranged ask, without downloading the rest.
/// None when it cannot be had.
#[tauri::command]
pub async fn art_size(url: String) -> Option<(u32, u32)> {
    if !is_shop_picture(&url) {
        return None;
    }
    let _slot = SIZE_SLOTS.acquire().await.ok()?;
    if let Some(big) = as_uploaded(&url) {
        if let Some(size) = picture_size(&big).await {
            return Some(size);
        }
    }
    picture_size(&url).await
}

/// The size in the header of the picture at `url`, from as few of its first
/// bytes as do ([`HEAD_BYTES`]).
async fn picture_size(url: &str) -> Option<(u32, u32)> {
    for want in HEAD_BYTES {
        let mut resp = reqwest::Client::new()
            .get(url)
            .header(reqwest::header::RANGE, format!("bytes=0-{}", want - 1))
            .timeout(STORE_TIMEOUT)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        // A server that ignores the range sends it all: stop reading early.
        let mut head = Vec::new();
        while head.len() < want {
            match resp.chunk().await.ok()? {
                Some(chunk) => head.extend_from_slice(&chunk),
                None => break,
            }
        }
        let whole = head.len() < want;
        if let Some(size) = size_in(&head) {
            return Some(size);
        }
        if whole {
            return None;
        }
    }
    None
}

/// The width and height a picture's header gives, from its first bytes.
fn size_in(head: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(head))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .filter(|(w, h)| *w > 0 && *h > 0)
}

/// Save a copy of what a game wears now, as it was before the window made it
/// into a page: its cover, or with `background`, its wide art. That is one of
/// the person's own when there is one, else the picture as it came from Steam
/// (or the store that had it), never the darkened background the page shows;
/// for a game with no wide art anywhere, its cover, which the page is made
/// from. Where it goes and how it is named, as [`save_art_copy`].
#[tauri::command]
pub async fn save_current_art(
    app: tauri::AppHandle,
    key: String,
    app_id: Option<u32>,
    background: Option<bool>,
    name: String,
) -> Result<String, String> {
    let bytes = if background == Some(true) {
        wide_source(&app, &key, app_id).await?.0
    } else {
        let cover = CoverKey::parse(&key).ok_or_else(|| format!("cover: bad key {key:?}"))?;
        source_bytes(&app, &cover, &covers_dir(&app)?).await?
    };
    let ext = picture_ext(&bytes).ok_or("cover: the art on disk is not a picture")?;
    keep_picture_copy(&app, &bytes, ext, &name).await
}

/// Write `bytes` as `name.ext` in the user's pictures folder, under `Hoard`,
/// numbered when that name is taken. Returns where it went.
async fn keep_picture_copy(
    app: &tauri::AppHandle,
    bytes: &[u8],
    ext: &str,
    name: &str,
) -> Result<String, String> {
    let paths = app.path();
    let dir = paths
        .picture_dir()
        .or_else(|_| paths.download_dir())
        .or_else(|_| paths.home_dir())
        .map_err(|e| format!("no pictures folder found: {e}"))?
        .join("Hoard");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    let stem = picture_file_stem(name);
    // `create_new`, so a file of the same name is never written over, even
    // one that appeared between looking and writing.
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let dest = dir.join(file);
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .await
        {
            Ok(mut out) => {
                use tokio::io::AsyncWriteExt;
                if let Err(e) = out.write_all(bytes).await {
                    drop(out);
                    let _ = tokio::fs::remove_file(&dest).await;
                    return Err(format!("couldn't save the picture: {e}"));
                }
                return Ok(dest.to_string_lossy().into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("couldn't save the picture: {e}")),
        }
    }
    Err(format!(
        "couldn't save the picture: {} is full of «{stem}»",
        dir.display()
    ))
}

/// A background the shop is trying on, made the way it will be once used
/// ([`make_stage`]: black bands off, toned as every background is), so what
/// the window shows while it is picked is what it gets. Only the shop's
/// pictures; kept nowhere.
#[tauri::command]
pub async fn art_stage_preview(url: String) -> Result<Response, String> {
    let (bytes, _) = shop_picture(&url).await?;
    tokio::task::spawn_blocking(move || make_stage(&bytes, &StageTune::default()))
        .await
        .map_err(|e| e.to_string())?
        .map(|(made, _)| Response::new(made))
        .ok_or_else(|| "cover: the picture could not be read".to_string())
}

/// Drop the art marked adult this device kept, and every copy made of it:
/// called when it may no longer be shown. The next ask finds what may.
#[tauri::command]
pub async fn forget_adult_art(app: tauri::AppHandle) -> Result<u32, String> {
    let dir = covers_dir(&app)?;
    tokio::task::spawn_blocking(move || drop_adult_art(&dir))
        .await
        .map_err(|e| e.to_string())
}

fn drop_adult_art(dir: &Path) -> u32 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut dropped = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(ADULT_STAMP) {
            continue;
        }
        let Some(base) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(stem) = base
            .strip_suffix(PORTRAIT_SUFFIX)
            .or_else(|| base.strip_suffix(HERO_SUFFIX))
        else {
            continue;
        };
        for ext in ["jpg", "gen", ADULT_STAMP] {
            let _ = std::fs::remove_file(dir.join(format!("{base}.{ext}")));
        }
        let variants = SIZES.map(Variant::Sized).into_iter().chain([
            Variant::Stage,
            Variant::CoverStage,
            Variant::IconStage,
        ]);
        for variant in variants {
            drop_stale_copies(dir, &format!("{stem}_{}_", variant.tag()));
        }
        dropped += 1;
    }
    dropped
}

/// Forget every "no art anywhere" verdict on this device, covers' and
/// backgrounds': a source was added (a SteamGridDB key) or let more through
/// (adult art), so what was not found may be now. What is on screen stays there while it
/// is looked for: an emulator's logo or screen, and a poster drawn for want of a real one.
#[tauri::command]
pub async fn retry_missing_art(app: tauri::AppHandle) -> Result<u32, String> {
    let dir = covers_dir(&app)?;
    tokio::task::spawn_blocking(move || forget_verdicts(&dir))
        .await
        .map_err(|e| e.to_string())
}

fn forget_verdicts(dir: &Path) -> u32 {
    // Before the files: a search that ends between the two has its own taken below.
    FORGOTTEN.fetch_add(1, Ordering::SeqCst);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let verdicts = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_verdict(p));
    verdicts
        .filter(|path| std::fs::remove_file(path).is_ok())
        .count() as u32
}

/// Whether the file at `path` is what keeps a game from being looked for again.
fn is_verdict(path: &Path) -> bool {
    let base = path.file_stem().and_then(|s| s.to_str());
    match path.extension().and_then(|e| e.to_str()) {
        Some("none") => true,
        Some("gen") => base.is_some_and(is_emulated),
        _ => false,
    }
}

/// Asked before a key is saved, so a wrong one is said and not kept. `Err`
/// when SteamGridDB could not be asked.
#[tauri::command]
pub async fn check_steamgriddb_key(key: String) -> Result<bool, String> {
    steamgriddb::takes(key.trim())
        .await
        .map_err(|()| "steamgriddb: no answer".to_string())
}

/// Delete a user's custom cover (or with `background`, background),
/// reverting to the downloaded art, or for a game with none, to the test card.
#[tauri::command]
pub async fn remove_custom_cover(
    app: tauri::AppHandle,
    key: String,
    background: Option<bool>,
) -> Result<(), String> {
    let (cover, own) = game_and_kind(&key, background)?;
    drop_custom(&app, &own_dir(&app).await?, &cover, own).await;
    worn::tell(&app, &cover, own, LookPick::Default).await;
    Ok(())
}

/// Outcome of asking the CDN for one image. The distinction that matters is
/// between "this asset does not exist" (final, worth remembering) and "we
/// couldn't reach Steam" (temporary, must be retried).
enum Fetch<T = Vec<u8>> {
    Bytes(T),
    /// The CDN answered, and the answer was no (404 / empty body).
    Missing,
    /// Offline, DNS down, 5xx: no verdict about the asset itself.
    Unavailable,
}

/// GET an image URL, classifying the outcome. See [`Fetch`].
async fn fetch(url: &str) -> Fetch {
    // With a name: Wikimedia, where the consoles' photos are, refuses who gives none.
    let agent = concat!("hoard-desktop/", env!("CARGO_PKG_VERSION"));
    let asked = reqwest::Client::new()
        .get(url)
        .header(reqwest::header::USER_AGENT, agent);
    let Ok(resp) = asked.send().await else {
        return Fetch::Unavailable;
    };
    // "Too many requests" and "timed out" are the server turning us away for
    // now, not an answer about the asset. Taken as one, a burst of covers at
    // start-up left whole shelves on the letter tile for 30 days.
    let status = resp.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status == reqwest::StatusCode::REQUEST_TIMEOUT
    {
        return Fetch::Unavailable;
    }
    if status.is_client_error() {
        return Fetch::Missing;
    }
    if !resp.status().is_success() {
        return Fetch::Unavailable;
    }
    match resp.bytes().await {
        Ok(b) if !b.is_empty() => Fetch::Bytes(b.to_vec()),
        Ok(_) => Fetch::Missing,
        Err(_) => Fetch::Unavailable,
    }
}

/// GET an image URL, returning its bytes on a 2xx with a non-empty body.
async fn fetch_image(url: &str) -> Option<Vec<u8>> {
    match fetch(url).await {
        Fetch::Bytes(b) => Some(b),
        Fetch::Missing | Fetch::Unavailable => None,
    }
}

/// Resolve a game's real header-image URL via Steam's appdetails API. Covers
/// games whose store assets live only under the hashed `store_item_assets`
/// path, for which the legacy `apps/<id>/header.jpg` returns 404.
async fn appdetails_header_url(app_id: u32) -> Option<String> {
    let id = app_id.to_string();
    let resp = reqwest::Client::new()
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[
            ("appids", id.as_str()),
            ("filters", "basic"),
            ("l", "english"),
        ])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    json.get(&id)?
        .get("data")?
        .get("header_image")?
        .as_str()
        .map(|s| s.to_string())
}

/// Resolve a game slug to its Steam app id so the UI can fetch a cover.
///
/// Covers depend on a Steam app id, but a save tracked on another device
/// arrives here with only its `game_slug`, and this machine never detected it, so
/// the local detection report has no id for it. Two layered sources, cheapest
/// first:
///   1. The Ludusavi catalog, keyed by the exact slug, which the service
///      answers (offline, instant). Resolves the long tail of catalogued games
///      (Victoria 3, Europa Universalis and the rest).
///   2. Steam's store search, queried with the de-slugified name. This catches
///      games Ludusavi doesn't list at all (e.g. Rust, which has no documented
///      save path) but that still exist on Steam. Best-effort and network-bound;
///      the JS side memoises the answer for the session so it runs at most once
///      per slug.
///
/// Returns `None` when neither source knows the game; the UI keeps the
/// initial-letter tile.
#[tauri::command]
pub async fn steam_app_id_for_slug(app: AppHandle, slug: String) -> Option<u32> {
    if let Some(id) = catalog_app_id(&app, &slug).await {
        return Some(id);
    }
    steam_store_search_app_id(&store_name(&app, &slug).await).await
}

/// The name to look a game up by in the stores: its slug as words, without
/// the version a save folder sometimes carries (`balatro-v1-0-1` is Balatro,
/// `marvels-spider-man-remastered-v4-630-0-0` is Marvel's Spider-Man
/// Remastered). Only a `v<digits>` segment marks a version: `fifa-19` and
/// `dota-2` keep their numbers.
fn search_name(slug: &str) -> String {
    let parts: Vec<&str> = slug.split('-').collect();
    let parts = rejoin_apostrophes(&parts);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let mut end = parts.len();
    while end > 1 && parts[end - 1].chars().all(|c| c.is_ascii_digit()) {
        end -= 1;
    }
    let version =
        |p: &str| p.len() > 1 && p.starts_with('v') && p[1..].chars().all(|c| c.is_ascii_digit());
    let end = if end > 1 && version(parts[end - 1]) {
        end - 1
    } else {
        parts.len()
    };
    deslugify(&parts[..end].join("-"))
}

/// A slug writes `Liar's Bar` as `liar-s-bar`, and the store finds nothing for
/// "liar s bar" but finds it for "liars bar": the piece an apostrophe split off
/// goes back onto its word.
fn rejoin_apostrophes(parts: &[&str]) -> Vec<String> {
    const SPLIT_OFF: &[&str] = &["s", "t", "d", "ll", "re", "ve"];
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    for part in parts {
        match out.last_mut() {
            Some(word) if SPLIT_OFF.contains(part) && !word.is_empty() => word.push_str(part),
            _ => out.push((*part).to_string()),
        }
    }
    out
}

/// The same name without the word a catalogue or a store adds to tell two
/// releases apart, for when the full name found nothing: the year of a remake
/// (`resident evil 2 2019` is Steam's Resident Evil 2, `tomb raider 2013` its
/// Tomb Raider) or the Microsoft Store's `ms` (`fallout4 ms` is Fallout 4).
/// A year is only dropped after two words or more, and only one a game could
/// have been made in: Anno 1800, Cyberpunk 2077 and Battlefield 2042 keep
/// theirs.
fn shorter_name(name: &str) -> Option<String> {
    let (rest, last) = name.rsplit_once(' ')?;
    let year = last.len() == 4
        && last
            .parse::<u32>()
            .is_ok_and(|y| (1970..=2039).contains(&y))
        && rest.split(' ').count() >= 2;
    (year || last == "ms").then(|| rest.to_string())
}

/// Turn a slug back into a search term: `europa-universalis-v` → `europa
/// universalis v`. Good enough for Steam's fuzzy, case-insensitive search.
fn deslugify(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ask Steam's public store search for the app id of the best match for
/// `term`. Returns the top-ranked result's id (Steam orders by relevance, so
/// the canonical game wins over demos and soundtracks). Any failure (offline, a
/// non-200, an empty result set) resolves to `None`.
async fn steam_store_search_app_id(term: &str) -> Option<u32> {
    let found = steam_store_search(term).await.ok()?;
    exact_in(&found, term).or_else(|| nearest_in(&found, term))
}

/// The store search's results for `term`, best first, as (app id, name).
/// `Err` when Steam could not be asked: offline is not "no such game".
async fn steam_store_search(term: &str) -> Result<Vec<(u32, String)>, ()> {
    if term.is_empty() {
        return Ok(Vec::new());
    }
    let resp = reqwest::Client::new()
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", term), ("l", "english"), ("cc", "us")])
        .timeout(STORE_TIMEOUT)
        .send()
        .await
        .map_err(|_| ())?;
    if !resp.status().is_success() {
        return Err(());
    }
    let json: serde_json::Value = resp.json().await.map_err(|_| ())?;
    Ok(json
        .get("items")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|it| {
                    let id = it.get("id")?.as_u64()? as u32;
                    let name = it.get("name")?.as_str()?.to_string();
                    Some((id, name))
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The app id of the store result named exactly `term`, letters and digits
/// alone compared: "sid meier s civilization vii" is "Sid Meier's
/// Civilization VII", "minecraft java edition" is not "Minecraft Dungeons".
async fn steam_store_exact(term: &str) -> Result<Option<u32>, ()> {
    Ok(exact_in(&steam_store_search(term).await?, term))
}

/// A phone's game on Steam when no result is named exactly like it: see
/// [`play::Page::may_be`]. Only one by the same maker.
async fn phone_on_steam(page: &play::Page) -> Result<Option<u32>, ()> {
    let mut found = steam_store_search(&page.name).await?;
    found.extend(steam_store_search(&play::without_pitch(&page.name)).await?);
    let mut seen = std::collections::HashSet::new();
    found.retain(|(id, name)| page.may_be(name) && seen.insert(*id));
    for (id, _) in found.into_iter().take(3) {
        if page.by(&steam_makers(id).await?) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Who made and who published a Steam game.
async fn steam_makers(app_id: u32) -> Result<Vec<String>, ()> {
    let id = app_id.to_string();
    let resp = reqwest::Client::new()
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[
            ("appids", id.as_str()),
            ("filters", "developers,publishers"),
            ("l", "english"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await
        .map_err(|_| ())?;
    if !resp.status().is_success() {
        return Err(());
    }
    let json: serde_json::Value = resp.json().await.map_err(|_| ())?;
    let data = &json[&id]["data"];
    let listed = ["developers", "publishers"].map(|by| data[by].as_array());
    let names = listed.into_iter().flatten().flatten();
    Ok(names
        .filter_map(|n| Some(n.as_str()?.to_string()))
        .collect())
}

/// A name as letters and digits only, lowercased.
fn bare_name(name: &str) -> String {
    bare_as(name, false)
}

/// [`bare_name`], with only ASCII letters and digits when `ascii`.
fn bare_as(name: &str, ascii: bool) -> String {
    name.chars()
        .filter(|c| counts(*c, ascii))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `c` is part of a name compared in `ascii` mode, see [`same_name`].
fn counts(c: char, ascii: bool) -> bool {
    match ascii {
        true => c.is_ascii_alphanumeric(),
        false => c.is_alphanumeric(),
    }
}

/// Whether a store's `name` is `want`, a [`bare_name`]. A `want` made from a
/// slug is all ASCII, the slug having lost every other letter (`pok-mon` is
/// Pokémon), so the store's name loses them too. One from the catalogue keeps
/// them, and so does the comparison: "В тылу врага: Диверсанты 2" in ASCII is
/// "2", and so is every other game ending in 2.
fn same_name(name: &str, want: &str) -> bool {
    !want.is_empty() && bare_as(name, want.is_ascii()) == want
}

/// The app id of the result in `found` named exactly `term` ([`same_name`]).
fn exact_in(found: &[(u32, String)], term: &str) -> Option<u32> {
    let want = bare_name(term);
    found
        .iter()
        .find(|(_, name)| same_name(name, &want))
        .map(|(id, _)| *id)
}

/// The store's nearest result to `term` when none is named exactly like it:
/// the first that is `term` and then only words naming another release of
/// the same game (`grim fandango` is Grim Fandango Remastered). Never for a
/// one-word term: a folder called `steam`, `codex` or `restory` would turn
/// into Steam Frame, Codex Lost and a repair game.
///
/// Any name that merely started with `term` was taken until 08-12-2026, and
/// across the whole catalog 73 of 121 such matches were another game: the
/// sequel (Baldur's Gate 3 for Baldur's Gate), its soundtrack (Mega Man X3
/// Sound Collection), a demo.
fn nearest_in(found: &[(u32, String)], term: &str) -> Option<u32> {
    if term.split_whitespace().count() < 2 {
        return None;
    }
    let want = bare_name(term);
    found
        .iter()
        .find(|(_, name)| edition_of(name, &want))
        .map(|(id, _)| *id)
}

/// What stores add to a game's name for another release of the same game.
/// No numbers, ever: those are sequels.
const EDITION_WORDS: &[&str] = &[
    "anniversary",
    "classic",
    "collection",
    "complete",
    "cut",
    "definitive",
    "deluxe",
    "director",
    "directors",
    "edition",
    "enhanced",
    "extended",
    "forever",
    "game",
    "gold",
    "goty",
    "hd",
    "history",
    "infernal",
    "kai",
    "legacy",
    "of",
    "pac",
    "re",
    "redux",
    "remake",
    "remaster",
    "remastered",
    "resurrected",
    "retold",
    "s",
    "special",
    "the",
    "year",
];

/// Whether `name` is `want` ([`bare_name`] form, compared as [`same_name`]
/// does) followed only by [`EDITION_WORDS`].
fn edition_of(name: &str, want: &str) -> bool {
    if want.is_empty() {
        return false;
    }
    let ascii = want.is_ascii();
    let mut wanted = want.chars().peekable();
    let mut rest = None;
    for (at, c) in name.char_indices() {
        if wanted.peek().is_none() {
            rest = Some(&name[at..]);
            break;
        }
        if counts(c, ascii) && !c.to_lowercase().all(|lc| wanted.next() == Some(lc)) {
            return false;
        }
    }
    let rest = match rest {
        Some(rest) => rest,
        // The name ran out: it is `want` itself, or shorter.
        None if wanted.peek().is_none() => "",
        None => return false,
    };
    // The words cannot run on from the name: "Momodora II" is not
    // "Momodora I" and an edition.
    if rest.chars().next().is_some_and(char::is_alphanumeric) {
        return false;
    }
    rest.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .all(|w| EDITION_WORDS.contains(&w.to_lowercase().as_str()))
}

/// Keep `bytes` as the game's vertical art, stamped with the
/// [`GENERATION`] it was found under, and forget any "no art" verdict.
async fn keep_portrait(
    dir: &std::path::Path,
    portrait: &std::path::Path,
    marker: &std::path::Path,
    bytes: &[u8],
) {
    let _ = tokio::fs::create_dir_all(dir).await;
    let _ = tokio::fs::write(portrait, bytes).await;
    stamp_current(portrait).await;
    let _ = tokio::fs::remove_file(marker).await;
    let _ = tokio::fs::remove_file(portrait.with_extension(ADULT_STAMP)).await;
}

/// The vertical art our list has for `cover`, for a Steam game with none of
/// its own. Only a slug is a key in the list.
async fn listed_portrait(cover: &CoverKey, dir: &std::path::Path) -> Option<Vec<u8>> {
    match cover {
        CoverKey::Slug(slug) => match index_cover(slug, dir).await {
            Fetch::Bytes(bytes) => Some(bytes),
            Fetch::Missing | Fetch::Unavailable => None,
        },
        CoverKey::Steam(_) => None,
    }
}

/// Remember that every source we ask today came back without vertical art,
/// stamped with the strategy that concluded it (see [`LOOKUP_STRATEGY`]).
async fn mark_artless(dir: &std::path::Path, marker: &std::path::Path) {
    let _ = tokio::fs::create_dir_all(dir).await;
    let _ = tokio::fs::write(marker, LOOKUP_STRATEGY.to_string()).await;
}

/// Steam's name for `app_id`, from the store's app details.
async fn appdetails_name(app_id: u32) -> Option<String> {
    let id = app_id.to_string();
    let resp = reqwest::Client::new()
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[
            ("appids", id.as_str()),
            ("filters", "basic"),
            ("l", "english"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    json.get(&id)?
        .get("data")?
        .get("name")?
        .as_str()
        .map(str::to_string)
}

// ---- other stores

/// How long one question to a store may take. A cover is asked for while the
/// shelf is on screen: a hung request must not hold the tile for minutes.
const STORE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The Microsoft Store's catalogue, which answers without a key: a search by
/// name, then a product's images.
const MS_SEARCH_URL: &str =
    "https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest";
const MS_PRODUCT_URL: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";

/// GOG's public catalogue search.
const GOG_SEARCH_URL: &str = "https://catalog.gog.com/v1/catalog";

/// Vertical art for the game named exactly `name` from a store other than
/// Steam: the Microsoft Store's poster first (1440x2160, and the only source
/// for its own games, Microsoft Solitaire Collection the first of them), then
/// GOG's cover (342x482, for older PC games Steam keeps no vertical art for,
/// Rune Classic one of them). The exact name, as [`bare_name`] compares
/// them, else another release of the same game ([`edition_of`]: GOG sells SWAT
/// 4 as SWAT 4: Gold Edition). Any other near miss is someone else's game.
///
/// Then VNDB's, for the visual novels no store sells, and SteamGridDB's when
/// the person gave a key; with whether the art is marked adult, which only
/// those two can say and only `prefs` lets through.
///
/// [`Fetch::Missing`] only when every source answered and none has it.
async fn other_store_cover(name: &str, prefs: &ArtPrefs) -> Fetch<(Vec<u8>, bool)> {
    let mut unanswered = false;
    for source in 0..4 {
        let got = match source {
            0 => plain(ms_store_image(name, "Poster", "w=600&h=900&q=90").await),
            1 => plain(gog_cover(name).await),
            2 => vndb::cover(name, prefs.adult).await,
            _ => match prefs.steamgriddb_key.as_deref() {
                Some(key) => steamgriddb::cover(name, Which::First, key, prefs.adult).await,
                None => Fetch::Missing,
            },
        };
        match got {
            Fetch::Bytes(found) => return Fetch::Bytes(found),
            Fetch::Unavailable => unanswered = true,
            Fetch::Missing => {}
        }
    }
    if unanswered {
        Fetch::Unavailable
    } else {
        Fetch::Missing
    }
}

#[cfg(test)]
fn plain_of(got: Fetch<(Vec<u8>, bool)>) -> Fetch {
    match got {
        Fetch::Bytes((bytes, _)) => Fetch::Bytes(bytes),
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
    }
}

/// Art from a store that marks nothing as adult.
fn plain(got: Fetch) -> Fetch<(Vec<u8>, bool)> {
    match got {
        Fetch::Bytes(bytes) => Fetch::Bytes((bytes, false)),
        Fetch::Missing => Fetch::Missing,
        Fetch::Unavailable => Fetch::Unavailable,
    }
}

/// What the person's settings say about art, read once per search.
#[derive(Default, Clone)]
struct ArtPrefs {
    /// Art marked adult may be shown (`Prefs::adult_art_shown`).
    adult: bool,
    steamgriddb_key: Option<String>,
}

impl std::fmt::Debug for ArtPrefs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtPrefs")
            .field("adult", &self.adult)
            .field(
                "steamgriddb_key",
                &self.steamgriddb_key.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

fn art_prefs() -> ArtPrefs {
    match hoard_agent::prefs::Prefs::load_default() {
        Ok((p, _)) => ArtPrefs {
            adult: p.adult_art_shown(),
            steamgriddb_key: p.steamgriddb_key().map(str::to_string),
        },
        Err(_) => ArtPrefs::default(),
    }
}

/// Beside a kept picture, `<picture>.adult` says it was marked adult, so it
/// can be found and dropped when that is no longer wanted
/// ([`forget_adult_art`]).
const ADULT_STAMP: &str = "adult";

async fn stamp_adult(picture: &std::path::Path, adult: bool) {
    let stamp = picture.with_extension(ADULT_STAMP);
    if adult {
        let _ = tokio::fs::write(&stamp, b"").await;
    } else {
        let _ = tokio::fs::remove_file(&stamp).await;
    }
}

/// The Microsoft Store's `purpose` image ("Poster", "SuperHeroArt") of the
/// product named exactly `name`, resized by the store's CDN as `size` asks.
async fn ms_store_image(name: &str, purpose: &str, size: &str) -> Fetch {
    let want = bare_name(name);
    if want.is_empty() {
        return Fetch::Missing;
    }
    let search = reqwest::Client::new()
        .get(MS_SEARCH_URL)
        .query(&[
            ("query", name),
            ("market", "US"),
            ("languages", "en-US"),
            // Games only: a folder called `windows-media-player` is not a
            // game, and the store's app of that name is not its cover.
            ("productFamilyNames", "Games"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(found) = store_json(search).await else {
        return Fetch::Unavailable;
    };
    let Some(id) = ms_product_id(&found, &want) else {
        return Fetch::Missing;
    };
    let product = reqwest::Client::new()
        .get(format!("{MS_PRODUCT_URL}/{id}"))
        .query(&[("market", "US"), ("languages", "en-US")])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(product) = store_json(product).await else {
        return Fetch::Unavailable;
    };
    match ms_image_url(&product, purpose) {
        Some(url) => fetch(&format!("{url}?{size}")).await,
        None => Fetch::Missing,
    }
}

/// GOG's vertical cover of the game named exactly `name`.
async fn gog_cover(name: &str) -> Fetch {
    let want = bare_name(name);
    if want.is_empty() {
        return Fetch::Missing;
    }
    let query = format!("like:{name}");
    let search = reqwest::Client::new()
        .get(GOG_SEARCH_URL)
        .query(&[
            ("limit", "20"),
            ("query", query.as_str()),
            ("productType", "in:game,pack"),
            ("locale", "en-US"),
        ])
        .timeout(STORE_TIMEOUT)
        .send()
        .await;
    let Some(found) = store_json(search).await else {
        return Fetch::Unavailable;
    };
    match gog_cover_url(&found, &want) {
        Some(url) => fetch(&url).await,
        None => Fetch::Missing,
    }
}

/// A store's answer as JSON, or `None` when it could not be had (offline,
/// turned away, not JSON): no verdict about the game either way.
async fn store_json(sent: Result<reqwest::Response, reqwest::Error>) -> Option<serde_json::Value> {
    let resp = sent.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json().await.ok()
}

/// The id of the product titled exactly `want` (a [`bare_name`]) in a Microsoft
/// Store search answer.
/// `v[key]` as text, or nothing.
fn text_at<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v.get(key).and_then(|t| t.as_str()).unwrap_or("")
}

fn ms_product_id(found: &serde_json::Value, want: &str) -> Option<String> {
    let products: Vec<&serde_json::Value> = found
        .get("Results")?
        .as_array()?
        .iter()
        .filter_map(|r| r.get("Products")?.as_array())
        .flatten()
        .collect();
    products
        .iter()
        .find(|p| same_name(text_at(p, "Title"), want))
        .or_else(|| {
            products
                .iter()
                .find(|p| edition_of(text_at(p, "Title"), want))
        })?
        .get("ProductId")?
        .as_str()
        .map(str::to_string)
}

/// The largest `purpose` image of a Microsoft Store product, as an https URL
/// (the catalogue writes them scheme-relative, `//store-images...`).
fn ms_image_url(product: &serde_json::Value, purpose: &str) -> Option<String> {
    let images = product
        .get("Product")?
        .get("LocalizedProperties")?
        .get(0)?
        .get("Images")?
        .as_array()?;
    let uri = images
        .iter()
        .filter(|i| i.get("ImagePurpose").and_then(|p| p.as_str()) == Some(purpose))
        .max_by_key(|i| i.get("Width").and_then(|w| w.as_u64()).unwrap_or(0))?
        .get("Uri")?
        .as_str()?;
    Some(match uri.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => uri.to_string(),
    })
}

/// The vertical cover of the product titled exactly `want` (a [`bare_name`])
/// in a GOG catalogue answer.
fn gog_cover_url(found: &serde_json::Value, want: &str) -> Option<String> {
    let products = found.get("products")?.as_array()?;
    products
        .iter()
        .find(|p| same_name(text_at(p, "title"), want))
        .or_else(|| {
            products
                .iter()
                .find(|p| edition_of(text_at(p, "title"), want))
        })?
        .get("coverVertical")?
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    fn names_in(dir: &std::path::Path) -> Vec<String> {
        let files = std::fs::read_dir(dir).unwrap();
        let mut names: Vec<String> = files
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn a_new_source_has_everything_looked_for_with_its_picture_still_up() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let touch = |name: &str| std::fs::write(d.join(name), b"9").unwrap();
        for name in [
            "slug-android-com-a_600x900.none",
            "slug-android-com-a_play.jpg",
            "slug-android-com-a_hero.none",
            "slug-b_600x900.jpg",
            "slug-b_600x900.gen",
            "slug-emu-ppsspp-ulus10160_600x900.jpg",
            "slug-emu-ppsspp-ulus10160_600x900.gen",
        ] {
            touch(name);
        }
        assert_eq!(super::forget_verdicts(d), 3);
        let left = [
            "slug-android-com-a_play.jpg",
            "slug-b_600x900.gen",
            "slug-b_600x900.jpg",
            "slug-emu-ppsspp-ulus10160_600x900.jpg",
        ];
        assert_eq!(names_in(d), left);

        // The same from a search that was under way, and not from one that was not.
        let path = d.join("slug-android-com-a_600x900.jpg");
        let none = "slug-android-com-a_600x900.none";
        super::with_every_source(path.clone(), async {
            super::forget_verdicts(d);
            touch(none);
        })
        .await;
        assert_eq!(names_in(d), left);
        super::with_every_source(path, async { touch(none) }).await;
        assert!(d.join(none).exists());
    }

    #[tokio::test]
    async fn a_poster_gives_way_to_another_picture_and_to_no_answer_never() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let (drawn, portrait) = (at("slug-a_play.jpg"), at("slug-a_600x900.jpg"));
        let marker = at("slug-a_600x900.none");
        let found = |bytes: &[u8]| Ok::<_, String>(bytes.to_vec());
        let ask = |found| super::gives_way(&drawn, &portrait, &marker, b"old", found);
        std::fs::write(&drawn, b"old").unwrap();

        // Offline, and a header with the poster still to be had: asked again next time.
        assert!(!ask(Err("store unreachable".into())).await);
        assert!(!ask(found(b"header")).await);
        assert_eq!(std::fs::read(&drawn).unwrap(), b"old");

        // Drawn again, the same and then from this season's picture.
        std::fs::write(&marker, LOOKUP_STRATEGY.to_string()).unwrap();
        assert!(!ask(found(b"old")).await);
        std::fs::write(&drawn, b"new").unwrap();
        assert!(ask(found(b"new")).await);
        assert_eq!(std::fs::read(&drawn).unwrap(), b"new");

        // No page on Google Play any more: what there is does.
        assert!(!ask(Err("no art anywhere".into())).await);
        assert!(drawn.exists());

        // Art of its own, which the poster would be read before.
        assert!(ask(found(b"header")).await);
        assert!(!drawn.exists());

        // And a real one, read before any poster.
        std::fs::write(&drawn, b"old").unwrap();
        std::fs::remove_file(&marker).unwrap();
        std::fs::write(&portrait, b"real").unwrap();
        assert!(ask(found(b"real")).await);
    }

    #[test]
    fn dropping_adult_art_takes_its_copies_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let touch = |name: &str| std::fs::write(d.join(name), b"x").unwrap();
        for name in [
            "slug-a_600x900.jpg",
            "slug-a_600x900.gen",
            "slug-a_600x900.adult",
            "slug-a_s96_0123456789abcdef.jpg",
            "slug-a_cstage2_0123456789abcdef.jpg",
            "slug-a_hero.jpg",
            "slug-b_600x900.jpg",
            "slug-b_s96_0123456789abcdef.jpg",
            "slug-c_hero.jpg",
            "slug-c_hero.adult",
            "slug-c_stage3_fedcba9876543210.jpg",
        ] {
            touch(name);
        }
        assert_eq!(super::drop_adult_art(d), 2);
        assert_eq!(
            names_in(d),
            [
                "slug-a_hero.jpg",
                "slug-b_600x900.jpg",
                "slug-b_s96_0123456789abcdef.jpg"
            ]
        );
    }

    use super::{
        assets_of, bare_name, capsule_paths, deslugify, marker_still_stands, move_own,
        out_of_season, CoverKey, Variant, LOOKUP_STRATEGY, SEASON,
    };

    /// The stores themselves, for the games that were left without art.
    /// `cargo test -p hoard-desktop -- --ignored the_stores_have_art`.
    #[tokio::test]
    #[ignore = "asks the Microsoft Store, GOG and Steam over the network"]
    async fn the_stores_have_art_for_the_games_left_without() {
        use super::Fetch;
        let size = |f: &Fetch| match f {
            Fetch::Bytes(b) => b.len(),
            Fetch::Missing => 0,
            Fetch::Unavailable => usize::MAX,
        };
        for name in ["Microsoft Solitaire Collection", "VALORANT", "Rune Classic"] {
            let got = super::plain_of(super::other_store_cover(name, &Default::default()).await);
            assert!(
                (10_000..usize::MAX).contains(&size(&got)),
                "{name}: {}",
                size(&got)
            );
        }
        assert_eq!(
            size(&super::plain_of(
                super::other_store_cover("win64", &Default::default()).await
            )),
            0
        );
        let found = super::steam_store_search("rust").await.unwrap();
        assert_eq!(super::exact_in(&found, "rust"), Some(252490));
        assert_eq!(
            super::appdetails_name(210950).await.as_deref(),
            Some("Rune Classic")
        );
    }

    #[test]
    fn the_wide_art_has_somewhere_else_to_come_from() {
        let details = serde_json::json!({"210950": {"success": true, "data": {"screenshots": [
            {"id": 0, "path_full": "https://shared.example/ss_1.1920x1080.jpg"},
            {"id": 1, "path_full": "https://shared.example/ss_2.1920x1080.jpg"},
        ]}}});
        assert_eq!(
            super::screenshot_url(&details, "210950").as_deref(),
            Some("https://shared.example/ss_1.1920x1080.jpg")
        );
        assert_eq!(super::screenshot_url(&details, "1"), None);

        let index = serde_json::json!({
            "covers": {"minecraft-java-edition": "cover.jpg"},
            "heroes": {"minecraft-java-edition": "hero.jpg"},
        });
        assert_eq!(
            super::hero_url_in(&index, "minecraft-java-edition").as_deref(),
            Some("hero.jpg")
        );
        assert_eq!(super::hero_url_in(&index, "rust"), None);
        // An index from before `heroes` has none, and says so.
        assert_eq!(
            super::hero_url_in(&serde_json::json!({"covers": {}}), "x"),
            None
        );
    }

    #[test]
    fn a_cover_standing_in_is_wide_soft_and_dark() {
        // A 2:3 poster, bright stripes on black.
        let art = image::RgbImage::from_fn(300, 450, |x, _| {
            if (x / 10) % 2 == 0 {
                image::Rgb([250, 250, 250])
            } else {
                image::Rgb([0, 0, 0])
            }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(art)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (made, _) = super::make_cover_stage(&png, &super::StageTune::default()).unwrap();
        let out = image::load_from_memory(&made).unwrap().to_rgb8();
        assert_eq!(out.width(), super::COVER_STAGE_WIDTH);
        assert!((out.width() as f32 / out.height() as f32 - 16.0 / 9.0).abs() < 0.02);
        // Blurred down to its colours: no stripe is left standing.
        // Away from the edges, which the blur clamps to.
        let row: Vec<u8> = (out.width() / 4..out.width() * 3 / 4)
            .map(|x| out.get_pixel(x, out.height() / 2).0[0])
            .collect();
        let (lo, hi) = (row.iter().min().unwrap(), row.iter().max().unwrap());
        assert!(hi - lo < 40, "stripes left: {lo}..{hi}");
    }

    #[test]
    fn an_icon_is_repeated_small_over_the_whole_window() {
        // Red, with a green middle and nothing in its corners.
        let icon = image::RgbaImage::from_fn(384, 384, |x, y| {
            let (dx, dy) = (x.abs_diff(192), y.abs_diff(192));
            match dx.max(dy) {
                0..=40 => image::Rgba([0, 255, 0, 255]),
                _ if dx + dy > 360 => image::Rgba([0, 0, 255, 0]),
                _ => image::Rgba([255, 0, 0, 255]),
            }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(icon)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (made, ext) = super::make_icon_stage(&png).unwrap();
        assert_eq!(ext, "jpg");
        let out = image::load_from_memory(&made).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), super::ICON_STAGE);
        // What `stageShape.ts` takes for art that fills the window.
        assert!(out.width() as f32 / out.height() as f32 >= 2.6);
        // A middle in every cell, none bigger than its tile.
        let green = |p: &image::Rgb<u8>| p.0[1] > 100 && p.0[0] < 60;
        let greens = out.pixels().filter(|p| green(p)).count() as f32;
        let step = (super::ICON_TILE + super::ICON_GAP) as f32;
        let cells = (out.width() * out.height()) as f32 / (step * step);
        let middle = (super::ICON_TILE as f32 * 81.0 / 384.0).powi(2);
        assert!((greens / (cells * middle) - 1.0).abs() < 0.15, "{greens}");
        // Dark enough for words on it, and the see-through corners stay unseen.
        assert!(out.pixels().all(|p| p.0[0] < 200 && p.0[1] < 200));
        assert!(out.pixels().all(|p| p.0[2] < 60));
        assert!(super::make_icon_stage(b"not a picture").is_none());
    }

    /// The look before 08-12-2026: soft, its highlights rolled off. Still one
    /// press away in the panel, so the steps it takes stay tested.
    fn soft() -> super::StageTune {
        super::StageTune {
            blur_left: 8.0,
            blur_right: 1.6,
            knee: 0.15,
            ceiling: 0.26,
            mean_max: 0.10,
            ..super::StageTune::default()
        }
    }

    #[test]
    fn the_wide_art_goes_behind_the_page_as_it_comes() {
        let art = image::RgbImage::from_fn(600, 200, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(art.clone())
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (made, _) = super::make_stage(&png, &super::StageTune::default()).unwrap();
        let out = image::load_from_memory(&made).unwrap().to_rgb8();
        // Only the JPEG's own loss between them.
        let worst = art
            .pixels()
            .zip(out.pixels())
            .map(|(a, b)| {
                a.0.iter()
                    .zip(b.0)
                    .map(|(x, y)| x.abs_diff(y))
                    .max()
                    .unwrap()
            })
            .max()
            .unwrap();
        assert!(worst < 24, "{worst}");
    }

    #[test]
    fn a_year_or_a_store_is_dropped_only_where_it_tells_releases_apart() {
        let short = |n: &str| super::shorter_name(n);
        assert_eq!(
            short("resident evil 2 2019").as_deref(),
            Some("resident evil 2")
        );
        assert_eq!(short("tomb raider 2013").as_deref(), Some("tomb raider"));
        assert_eq!(short("fallout4 ms").as_deref(), Some("fallout4"));
        assert_eq!(
            short("skyrim special edition ms").as_deref(),
            Some("skyrim special edition")
        );
        // The number is the name.
        assert_eq!(short("anno 1800"), None);
        assert_eq!(short("cyberpunk 2077"), None);
        assert_eq!(short("battlefield 2042"), None);
        assert_eq!(short("doom 2016"), None);
        assert_eq!(short("rust"), None);
        assert_eq!(short("ms"), None);
    }

    #[test]
    fn a_version_on_the_folder_is_not_part_of_the_name() {
        assert_eq!(super::search_name("balatro-v1-0-1"), "balatro");
        assert_eq!(
            super::search_name("marvels-spider-man-remastered-v4-630-0-0"),
            "marvels spider man remastered"
        );
        assert_eq!(super::search_name("balatro-v2"), "balatro");
        // Numbers that are the name stay.
        assert_eq!(super::search_name("fifa-19"), "fifa 19");
        assert_eq!(super::search_name("dota-2"), "dota 2");
        assert_eq!(
            super::search_name("europa-universalis-v"),
            "europa universalis v"
        );
        assert_eq!(super::search_name("openvrv1-0-11"), "openvrv1 0 11");
        assert_eq!(super::search_name("v2"), "v2");
        // An apostrophe the slug split off goes back onto its word.
        assert_eq!(super::search_name("liar-s-bar"), "liars bar");
        assert_eq!(
            super::search_name("castlevania-belmont-s-curse"),
            "castlevania belmonts curse"
        );
        assert_eq!(super::search_name("don-t-starve"), "dont starve");
        assert_eq!(super::search_name("s"), "s");
    }

    #[test]
    fn a_near_name_is_taken_only_for_another_edition() {
        let found = vec![
            (
                1466860,
                "Age of Empires IV: Anniversary Edition".to_string(),
            ),
            (
                4336170,
                "Age of Empires IV: Raiders of the North".to_string(),
            ),
        ];
        assert_eq!(
            super::nearest_in(&found, "age of empires iv"),
            Some(1466860)
        );
        let frame = vec![(4165890, "Steam Frame".to_string())];
        assert_eq!(super::nearest_in(&frame, "steam"), None);
        // Another game that starts the same, from the sweep of the catalog.
        let one = |name: &str| vec![(1, name.to_string())];
        for (asked, found) in [
            ("baldur s gate", "Baldur's Gate 3"),
            ("age of empires", "Age of Empires IV: Anniversary Edition"),
            ("mega man x3", "Mega Man X3 Sound Collection"),
            (
                "heroes of might and magic ii",
                "Heroes of Might and Magic III Remake",
            ),
            ("momodora i", "Momodora III"),
            ("rally point", "Rally Point: 3030 Demo"),
            ("the sims", "The Sims\u{2122} 4"),
        ] {
            assert_eq!(
                super::nearest_in(&one(found), asked),
                None,
                "{asked} took {found}"
            );
        }
        // The same game, another release.
        for (asked, found) in [
            ("grim fandango", "Grim Fandango Remastered"),
            ("halo 2", "Halo 2: Anniversary"),
            ("icewind dale", "Icewind Dale: Enhanced Edition"),
            ("pac man world 2", "PAC-MAN WORLD 2 Re-PAC"),
            (
                "diablo ii",
                "Diablo II: Resurrected \u{2013} Infernal Edition",
            ),
            (
                "the secret of monkey island",
                "The Secret of Monkey Island: Special Edition",
            ),
        ] {
            assert_eq!(
                super::nearest_in(&one(found), asked),
                Some(1),
                "{asked} missed {found}"
            );
        }
        let grounds = vec![(
            5038780,
            "Fantasy Grounds - Dungeons & Dragons World of Warcraft".to_string(),
        )];
        assert_eq!(super::nearest_in(&grounds, "world of warcraft"), None);
    }

    #[test]
    fn a_catalogue_name_keeps_its_letters_and_a_slug_still_finds_its_game() {
        // A slug lost the store's letters too: compared without them.
        let from_slug = bare_name(&deslugify("pok-mon-trading-card-game-live"));
        assert!(super::same_name(
            "Pokémon Trading Card Game Live",
            &from_slug
        ));
        assert!(super::edition_of(
            "Pokémon Trading Card Game Live Deluxe",
            &from_slug
        ));
        // The catalogue's name is compared whole: in ASCII both of these are
        // "2", as is every game ending in 2.
        let diversanty = bare_name("В тылу врага: Диверсанты 2");
        assert_eq!(diversanty, "втылуврагадиверсанты2");
        assert!(super::same_name("В тылу врага: Диверсанты 2", &diversanty));
        assert!(!super::same_name("Ведьмак 2", &diversanty));
        assert!(super::same_name("Viva Piñata", &bare_name("Viva Piñata")));
        assert!(!super::same_name("Viva Pinata", &bare_name("Viva Piñata")));
        let soldner = bare_name("Söldner-X: Himmelsstürmer");
        assert!(super::edition_of(
            "Söldner-X: Himmelsstürmer Gold Edition",
            &soldner
        ));
        assert!(!super::edition_of(
            "Söldner-X 2: Final Prototype",
            &bare_name("Söldner-X")
        ));
    }

    #[test]
    fn the_other_stores_are_read_by_name_or_edition() {
        let microsoft = serde_json::json!({"Results": [{"Products": [
            {"ProductId": "9NXP44L49SHJ", "Title": "Minecraft: Java & Bedrock Edition for PC"},
            {"ProductId": "9WZDNCRFHWD2", "Title": "Microsoft Solitaire Collection"},
        ]}]});
        let want = |name: &str| bare_name(&deslugify(name));
        assert_eq!(
            super::ms_product_id(&microsoft, &want("microsoft-solitaire-collection")).as_deref(),
            Some("9WZDNCRFHWD2")
        );
        // A longer title that starts the same is another product.
        assert_eq!(
            super::ms_product_id(&microsoft, &want("minecraft-java-edition")),
            None
        );

        let product = serde_json::json!({"Product": {"LocalizedProperties": [{"Images": [
            {"ImagePurpose": "Poster", "Width": 720, "Uri": "//store-images.example/small"},
            {"ImagePurpose": "Poster", "Width": 1440, "Uri": "//store-images.example/big"},
            {"ImagePurpose": "SuperHeroArt", "Width": 3840, "Uri": "//store-images.example/wide"},
        ]}]}});
        assert_eq!(
            super::ms_image_url(&product, "Poster").as_deref(),
            Some("https://store-images.example/big")
        );
        assert_eq!(
            super::ms_image_url(&product, "SuperHeroArt").as_deref(),
            Some("https://store-images.example/wide")
        );
        assert_eq!(super::ms_image_url(&product, "BoxArt"), None);

        let gog = serde_json::json!({"products": [
            {"title": "Rune Classic", "coverVertical": "https://images.gog-statics.example/rune.jpg"},
            {"title": "Gemini Rue", "coverVertical": "https://images.gog-statics.example/rue.jpg"},
            {"title": "Plain", "coverVertical": "http://insecure.example/plain.jpg"},
        ]});
        assert_eq!(
            super::gog_cover_url(&gog, &bare_name("Rune Classic")).as_deref(),
            Some("https://images.gog-statics.example/rune.jpg")
        );
        // Rune Classic is Rune re-released; Gemini Rue is another game.
        assert_eq!(
            super::gog_cover_url(&gog, &bare_name("Rune")).as_deref(),
            Some("https://images.gog-statics.example/rune.jpg")
        );
        assert_eq!(super::gog_cover_url(&gog, &bare_name("Gemini")), None);
        let swat = serde_json::json!({"products": [
            {"title": "SWAT 4: Gold Edition", "coverVertical": "https://images.gog-statics.example/swat.jpg"},
        ]});
        assert_eq!(
            super::gog_cover_url(&swat, &bare_name("SWAT 4")).as_deref(),
            Some("https://images.gog-statics.example/swat.jpg")
        );
        assert_eq!(super::gog_cover_url(&gog, &bare_name("Plain")), None);

        let steam = vec![
            (3891560, "Rust - Warhammer 40,000 Pack".to_string()),
            (252490, "Rust".to_string()),
        ];
        assert_eq!(super::exact_in(&steam, "rust"), Some(252490));
        assert_eq!(super::exact_in(&steam, "rust warhammer"), None);
        assert_eq!(super::exact_in(&steam, ""), None);
    }

    #[test]
    fn a_slug_matches_its_store_name_and_nothing_close() {
        let same = |slug: &str, name: &str| bare_name(&deslugify(slug)) == bare_name(name);
        assert!(same(
            "sid-meier-s-civilization-vii",
            "Sid Meier's Civilization VII"
        ));
        assert!(same(
            "s-t-a-l-k-e-r-2-heart-of-chornobyl",
            "S.T.A.L.K.E.R. 2: Heart of Chornobyl"
        ));
        assert!(same("rust", "Rust"));
        assert!(!same("minecraft-java-edition", "Minecraft Dungeons"));
        assert!(!same("rust", "Rusty Lake Paradise"));
    }

    #[test]
    fn a_numeric_key_is_a_steam_app_id() {
        assert!(matches!(
            CoverKey::parse("1245620"),
            Some(CoverKey::Steam(1245620))
        ));
        assert_eq!(CoverKey::parse("1245620").unwrap().stem(), "1245620");
    }

    #[test]
    fn a_prefixed_key_is_a_slug() {
        let key = CoverKey::parse("slug-minecraft-java-edition").unwrap();
        assert!(matches!(key, CoverKey::Slug(ref s) if s == "minecraft-java-edition"));
        assert_eq!(key.stem(), "slug-minecraft-java-edition");
    }

    #[test]
    fn numeric_slugs_survive_the_prefix() {
        // The catalog really does list games slugged `2` and `3`. Without the
        // prefix they would parse as Steam app ids and go looking for the art
        // of whatever app happens to hold that number.
        let key = CoverKey::parse("slug-2").unwrap();
        assert!(matches!(key, CoverKey::Slug(ref s) if s == "2"));
        assert_eq!(key.stem(), "slug-2");
    }

    #[test]
    fn a_stem_cannot_escape_the_covers_dir() {
        let key = CoverKey::parse("slug-../../etc/passwd").unwrap();
        assert_eq!(key.stem(), "slug-______etc_passwd");
        assert!(!key.stem().contains('/'));
        assert!(!key.stem().contains(".."));
    }

    #[test]
    fn an_empty_key_resolves_to_nothing() {
        assert!(CoverKey::parse("").is_none());
        assert!(CoverKey::parse("   ").is_none());
        assert!(CoverKey::parse("slug-").is_none());
    }

    /// `GetItems` payload for Elden Ring (1245620): flat layout, the files hang
    /// straight off `apps/<id>/`.
    const FLAT: &str = r#"{"response":{"store_items":[{"assets":{
        "asset_url_format": "steam/apps/1245620/${FILENAME}?t=1784684281",
        "header": "header.jpg",
        "library_capsule": "library_600x900.jpg",
        "library_capsule_2x": "library_600x900_2x.jpg"
    }}]}}"#;

    /// Surviving Mars: Relaunched (3215050). The case that started all of this:
    /// every asset under its own hashed directory, so NO guessable URL exists and
    /// without the manifest we ended up on the landscape header.
    const HASHED: &str = r#"{"response":{"store_items":[{"assets":{
        "asset_url_format": "steam/apps/3215050/${FILENAME}?t=1781089207",
        "header": "80132dfeee2f6463f4c71821edf426af6e8fed97/header.jpg",
        "library_capsule": "23c899254b69d740a0de3d3cc10a370b2316c51a/library_600x900.jpg",
        "library_capsule_2x": "23c899254b69d740a0de3d3cc10a370b2316c51a/library_600x900_2x.jpg"
    }}]}}"#;

    fn paths_of(payload: &str) -> Vec<String> {
        let json: serde_json::Value = serde_json::from_str(payload).unwrap();
        capsule_paths(assets_of(&json).unwrap(), super::PORTRAIT_ASSETS)
    }

    /// The capsule asked for first.
    fn path_of(payload: &str) -> Option<String> {
        paths_of(payload).into_iter().next()
    }

    #[test]
    fn the_1x_follows_the_2x() {
        // ARK: Survival Evolved (346110) has this very manifest shape, and its
        // 2x is a 404 on the CDN while the 1x is a 600×900 of 189 KB.
        assert_eq!(
            paths_of(FLAT),
            [
                "steam/apps/1245620/library_600x900_2x.jpg?t=1784684281",
                "steam/apps/1245620/library_600x900.jpg?t=1784684281",
            ]
        );
    }

    #[test]
    fn one_file_under_both_names_is_asked_once() {
        let payload = FLAT.replace("library_600x900_2x.jpg", "library_600x900.jpg");
        assert_eq!(paths_of(&payload).len(), 1);
    }

    #[test]
    fn resolves_the_flat_layout() {
        assert_eq!(
            path_of(FLAT).unwrap(),
            "steam/apps/1245620/library_600x900_2x.jpg?t=1784684281"
        );
    }

    #[test]
    fn resolves_the_hashed_layout() {
        assert_eq!(
            path_of(HASHED).unwrap(),
            "steam/apps/3215050/23c899254b69d740a0de3d3cc10a370b2316c51a/library_600x900_2x.jpg?t=1781089207"
        );
    }

    #[test]
    fn falls_back_to_the_1x_when_thats_all_there_is() {
        let payload = HASHED.replace("library_capsule_2x", "library_hero_2x");
        assert!(path_of(&payload)
            .unwrap()
            .ends_with("library_600x900.jpg?t=1781089207"));
    }

    #[tokio::test]
    async fn only_a_phones_art_goes_out_of_season() {
        let dir = tempfile::tempdir().unwrap();
        let aged = |name: &str| {
            let art = dir.path().join(name);
            std::fs::write(&art, super::LOOKUP_STRATEGY.to_string()).unwrap();
            let old = std::time::SystemTime::now() - SEASON - std::time::Duration::from_secs(60);
            let file = std::fs::File::options().write(true).open(&art).unwrap();
            file.set_modified(old).unwrap();
            art
        };
        let phone = aged("slug-android-com-supercell-clashroyale_hero.jpg");
        assert!(out_of_season(&phone).await);
        std::fs::write(&phone, b"new").unwrap();
        assert!(!out_of_season(&phone).await);
        assert!(!out_of_season(&aged("slug-hades_hero.jpg")).await);
        assert!(!marker_still_stands(&aged("slug-android-com-king_600x900.none")).await);
        assert!(marker_still_stands(&aged("slug-hades_600x900.none")).await);
    }

    #[test]
    fn a_picture_of_ones_own_leaves_the_cache_and_nothing_else_does() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, own) = (dir.path().join("cache"), dir.path().join("own"));
        std::fs::create_dir_all(&cache).unwrap();
        let picked = ["slug-larp_custom.jpg", "slug-larp_custom_hero.png"];
        for name in picked
            .iter()
            .chain(&["slug-larp_600x900.jpg", "slug-larp_hero.jpg"])
        {
            std::fs::write(cache.join(name), name).unwrap();
        }
        move_own(&cache, &own);
        for name in picked {
            assert_eq!(std::fs::read_to_string(own.join(name)).unwrap(), name);
            assert!(!cache.join(name).exists());
        }
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 2);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 2);
        // One picked since wins over what an older version left in the cache.
        std::fs::write(own.join(picked[0]), b"newer").unwrap();
        std::fs::write(cache.join(picked[0]), b"older").unwrap();
        move_own(&cache, &own);
        assert_eq!(std::fs::read(own.join(picked[0])).unwrap(), b"newer");
        // Nothing downloaded yet: nothing to move.
        move_own(&dir.path().join("none"), &own);
    }

    #[tokio::test]
    async fn a_marker_from_an_older_search_is_not_believed() {
        // The real 28 Jul case: a build that only tried the guessable URLs marked
        // Europa Universalis V as having no vertical art, and the next build, which
        // DOES know how to find it, never asked again.
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("3450310_600x900.none");

        // An empty marker: what that day's builds wrote.
        tokio::fs::write(&marker, b"").await.unwrap();
        assert!(!marker_still_stands(&marker).await);

        // A marker from an earlier strategy.
        tokio::fs::write(&marker, (LOOKUP_STRATEGY - 1).to_string())
            .await
            .unwrap();
        assert!(!marker_still_stands(&marker).await);

        // Today's does stand: without it every launch would ask again about
        // every game that really has no vertical art.
        tokio::fs::write(&marker, LOOKUP_STRATEGY.to_string())
            .await
            .unwrap();
        assert!(marker_still_stands(&marker).await);
    }

    #[tokio::test]
    async fn a_portrait_carries_the_generation_it_was_found_under() {
        let dir = tempfile::tempdir().unwrap();
        let portrait = dir.path().join("slug-x_600x900.jpg");
        let marker = dir.path().join("slug-x_600x900.none");
        // Stored by an older build: no stamp, so asked for once more.
        std::fs::write(&portrait, b"old").unwrap();
        assert!(!super::is_current(&portrait).await);
        std::fs::write(&marker, b"5").unwrap();
        super::keep_portrait(dir.path(), &portrait, &marker, b"new").await;
        assert!(super::is_current(&portrait).await);
        assert_eq!(std::fs::read(&portrait).unwrap(), b"new");
        assert!(!marker.exists());
        // A stamp from before this generation is not current.
        std::fs::write(portrait.with_extension("gen"), "0").unwrap();
        assert!(!super::is_current(&portrait).await);
    }

    #[tokio::test]
    async fn a_cached_index_answers_without_the_network() {
        // Guards the shape contract with `web/static/covers.json`: the lookup
        // reads `covers.<slug>`, so a flat `{slug: url}` file, the obvious thing to
        // write by hand, would silently resolve nothing.
        let dir = tempfile::tempdir().unwrap();
        tokio::fs::write(
            dir.path().join("index.json"),
            br#"{"version":1,"covers":{"minecraft-java-edition":"https://example.test/mc.png"}}"#,
        )
        .await
        .unwrap();

        assert_eq!(
            super::index_lookup("minecraft-java-edition", dir.path()).await,
            Some("https://example.test/mc.png".to_string())
        );
        assert_eq!(
            super::index_lookup("not-in-the-list", dir.path()).await,
            None
        );
    }

    #[test]
    fn a_title_under_an_emulator_gets_the_emulators_art() {
        let index = serde_json::json!({"covers": {
            "emu-ryujinx": "ryujinx.png",
            "emu-retroarch": "retroarch.png",
            "emu-retroarch-states": "states.png",
            "emu-eden-0100f2c0115b6000": "one-title.png",
            "ryujinx": "bare.png",
        }});
        let url = |slug: &str| super::url_in(&index, slug);

        assert_eq!(url("emu-ryujinx").as_deref(), Some("ryujinx.png"));
        assert_eq!(
            url("emu-ryujinx-0000000000000001").as_deref(),
            Some("ryujinx.png")
        );
        // An id with a dash of its own wins over the shorter one it starts with.
        assert_eq!(
            url("emu-retroarch-states-snes9x").as_deref(),
            Some("states.png")
        );
        assert_eq!(
            url("emu-retroarch-mupen64plus-next").as_deref(),
            Some("retroarch.png")
        );
        // A title that has a row of its own keeps it.
        assert_eq!(
            url("emu-eden-0100f2c0115b6000").as_deref(),
            Some("one-title.png")
        );
        // No emulator's art for an emulator nobody listed, and none of this
        // for a game that merely starts like one.
        assert_eq!(url("emu-eden-0100000000010000"), None);
        assert_eq!(url("emu-"), None);
        assert_eq!(url("ryujinx-2"), None);

        // A game's row under any emulator comes before the emulator's art.
        let index = serde_json::json!({"covers": {
            "emu-yuzu": "yuzu.png",
            "emu-any-0100f2c0115b6000": "totk.png",
            "emu-eden-0100f2c0115b6000": "totk-under-eden.png",
        }});
        let url = |slug: &str| super::url_in(&index, slug);
        assert_eq!(
            url("emu-yuzu-0100f2c0115b6000").as_deref(),
            Some("totk.png")
        );
        assert_eq!(
            url("emu-citron-0100f2c0115b6000").as_deref(),
            Some("totk.png")
        );
        assert_eq!(
            url("emu-eden-0100f2c0115b6000").as_deref(),
            Some("totk-under-eden.png")
        );
        assert_eq!(
            url("emu-yuzu-0100000000010000").as_deref(),
            Some("yuzu.png")
        );
        // Which of those is the title's own art and which its emulator's logo.
        assert!(super::title_url_in(&index, "emu-yuzu-0100f2c0115b6000").is_some());
        assert!(super::title_url_in(&index, "emu-yuzu-0100000000010000").is_none());
        assert_eq!(url("emu-any"), None);
        assert_eq!(url("emu-yuzu-"), Some("yuzu.png".into()));
    }

    #[tokio::test]
    async fn no_marker_means_ask() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!marker_still_stands(&dir.path().join("nada.none")).await);
    }

    #[test]
    fn a_consoles_photo_and_an_emulators_wide_art_come_from_their_own_lists() {
        let index = serde_json::json!({
            "covers": { "emu-eden": "eden.png" },
            "heroes": { "emu-eden": "eden-wide.png" },
            "consoles": { "snes": "snes.jpg" },
        });
        let photo = |key: &str| super::url_in(&index, key);
        assert_eq!(photo("console:snes").as_deref(), Some("snes.jpg"));
        assert_eq!(photo("console:lynx"), None);
        // A game with no art of its own is never shown as its console.
        assert_eq!(photo("emu-snes-chrono-trigger"), None);

        let wide = |slug: &str| super::emulator_hero_url_in(&index, slug);
        assert_eq!(
            wide("emu-eden-0100f2c0115b6000").as_deref(),
            Some("eden-wide.png")
        );
        assert_eq!(wide("emu-snes-chrono-trigger"), None);
    }

    #[test]
    fn a_consoles_screen_is_cut_wide_and_keeps_its_pixels() {
        let mut screen = image::RgbImage::new(256, 224);
        for (x, y, px) in screen.enumerate_pixels_mut() {
            *px = image::Rgb([x as u8, y as u8, 0]);
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(screen)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let made = super::console_screen(png.get_ref()).unwrap();
        let made = image::load_from_memory(&made).unwrap();
        assert_eq!((made.width(), made.height()), (1024, 640));
    }

    #[test]
    fn the_portrait_steam_made_itself_is_not_the_games_art() {
        let made = serde_json::json!({
            "asset_url_format": "steam/apps/210950/${FILENAME}?t=1535147286",
            "header": "header.jpg",
            "library_capsule": "portrait.png",
        });
        assert!(super::capsule_paths(&made, super::PORTRAIT_ASSETS).is_empty());
        let real = serde_json::json!({
            "asset_url_format": "steam/apps/220/${FILENAME}?t=1",
            "library_capsule": "ac2f/library_600x900.jpg",
            "library_capsule_2x": "ac2f/library_600x900_2x.jpg",
        });
        assert_eq!(super::capsule_paths(&real, super::PORTRAIT_ASSETS).len(), 2);
    }

    #[test]
    fn no_library_capsule_means_no_path() {
        // With no vertical capsule the caller writes the `.none` marker and
        // keeps the header: that has to be told apart from a network failure.
        let payload = HASHED.replace("library_capsule", "library_hero");
        assert!(path_of(&payload).is_none());
    }

    fn encoded(img: image::DynamicImage, format: image::ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), format)
            .unwrap();
        out
    }

    fn dims(bytes: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory(bytes).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn a_frame_lands_on_the_first_step_that_covers_it() {
        assert_eq!(super::thumb_side(36), Some(96));
        assert_eq!(super::thumb_side(96), Some(96));
        assert_eq!(super::thumb_side(97), Some(192));
        assert_eq!(super::thumb_side(768), Some(768));
        assert_eq!(super::thumb_side(769), None);
        assert_eq!(super::thumb_side(0), None);
    }

    #[test]
    fn the_short_side_is_the_one_scaled() {
        assert_eq!(super::thumb_dims(600, 900, 96), Some((96, 144)));
        // The landscape header: in a square frame its height runs out first.
        assert_eq!(super::thumb_dims(460, 215, 96), Some((205, 96)));
        // Within a quarter of the frame, the original is served as stored.
        assert_eq!(super::thumb_dims(600, 900, 480), None);
        assert_eq!(super::thumb_dims(600, 900, 768), None);
    }

    #[test]
    fn a_poster_becomes_a_jpeg_and_transparency_stays_png() {
        let poster = encoded(
            image::DynamicImage::new_rgb8(600, 900),
            image::ImageFormat::Jpeg,
        );
        let (small, ext) = super::make_thumb(&poster, 96).unwrap();
        assert_eq!((ext, dims(&small)), ("jpg", (96, 144)));

        let logo = encoded(
            image::DynamicImage::new_rgba8(900, 900),
            image::ImageFormat::Png,
        );
        let (small, ext) = super::make_thumb(&logo, 192).unwrap();
        assert_eq!((ext, dims(&small)), ("png", (192, 192)));

        assert!(super::make_thumb(&poster, 768).is_none());
        assert!(super::make_thumb(b"not an image", 96).is_none());
    }

    #[tokio::test]
    async fn an_emulators_pictures_are_asked_for_again_and_no_others() {
        let dir = tempfile::tempdir().unwrap();
        let kept = |name: &str, stamp: Option<&str>| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"art").unwrap();
            if let Some(stamp) = stamp {
                std::fs::write(path.with_extension("gen"), stamp).unwrap();
            }
            path
        };
        let game = kept("slug-hades_600x900.jpg", Some("3"));
        let wide = kept("slug-hades_hero.jpg", None);
        let logo = kept("slug-emu-pcsx2-slus-20312_600x900.jpg", Some("3"));
        let screen = kept("slug-emu-snes-chrono-trigger_hero.jpg", None);
        let banner = kept("slug-android-org-ppsspp-ppsspp_hero.jpg", None);
        for path in [&game, &wide] {
            assert!(super::is_current(path).await, "{path:?}");
        }
        for path in [&logo, &screen, &banner] {
            assert!(!super::is_current(path).await, "{path:?}");
            super::keep_hero(path, b"new", false).await;
            assert!(super::is_current(path).await, "{path:?}");
        }
    }

    #[test]
    fn an_emulators_app_wears_what_the_list_has_for_the_emulator() {
        let index = serde_json::json!({ "heroes": {
            "emu-ppsspp": "https://x/ppsspp.jpg",
            "android-com-retroarch": "https://x/its-own.jpg",
            "emu-retroarch": "https://x/retroarch.jpg",
            "emu-eden": "https://x/eden.jpg",
        }});
        let wide = |slug| super::listed_hero(&index, slug);
        assert_eq!(
            wide("android-org-ppsspp-ppsspp").as_deref(),
            Some("https://x/ppsspp.jpg")
        );
        assert_eq!(
            wide("android-com-retroarch").as_deref(),
            Some("https://x/its-own.jpg")
        );
        assert_eq!(wide("android-app-pocketfoundry"), None);
        // The catalogue's, whose `eden` is a game.
        assert_eq!(wide("ppsspp").as_deref(), Some("https://x/ppsspp.jpg"));
        assert_eq!(wide("eden"), None);
        assert!(super::is_emulated("slug-ppsspp_600x900.jpg"));
        assert!(!super::is_emulated("slug-eden_600x900.jpg"));
    }

    #[test]
    fn art_that_cannot_be_read_is_a_cover_but_never_a_background() {
        let dir = tempfile::tempdir().unwrap();
        let made = |variant| super::copy_of(dir.path(), "slug-x", variant, b"nope".to_vec());
        assert!(made(Variant::Sized(96)).is_some());
        assert!(made(Variant::Stage).is_none());
    }

    #[test]
    fn the_manifest_answers_for_the_wide_art_too() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"response":{"store_items":[{"assets":{
                "asset_url_format": "steam/apps/3215050/${FILENAME}?t=1",
                "library_capsule": "aa/library_600x900.jpg",
                "library_hero": "bb/library_hero.jpg",
                "library_hero_2x": "bb/library_hero_2x.jpg"
            }}]}}"#,
        )
        .unwrap();
        assert_eq!(
            capsule_paths(assets_of(&json).unwrap(), super::HERO_ASSETS),
            ["steam/apps/3215050/bb/library_hero.jpg?t=1"]
        );
    }

    #[test]
    fn the_wide_art_keeps_its_shadows_and_loses_its_glare() {
        let to_linear: [f32; 256] =
            std::array::from_fn(|i| super::srgb_to_linear(i as f32 / 255.0));
        let rolled = |px: [u8; 3]| {
            let mut px = px;
            super::roll_off(&mut px, &to_linear, soft().knee, soft().ceiling);
            px
        };
        // Below the knee nothing moves.
        assert_eq!(rolled([60, 70, 80]), [60, 70, 80]);
        // White comes down to the ceiling and no further.
        let white = rolled([255, 255, 255]);
        let ceiling = (super::linear_to_srgb(soft().ceiling) * 255.0).round() as u8;
        assert!(
            white[0] <= ceiling && white[0] > ceiling - 3,
            "{white:?} vs {ceiling}"
        );
        // Brighter stays brighter: the order of the tones is kept.
        let mut last = 0;
        for v in (0..=255).step_by(5) {
            let [g, ..] = rolled([v, v, v]);
            assert!(g >= last, "{v} -> {g} after {last}");
            last = g;
        }
        // A colour keeps its hue.
        let [r, g, b] = rolled([250, 120, 40]);
        assert!(r > g && g > b, "{r} {g} {b}");
    }

    #[test]
    fn the_wide_art_is_softened_once_at_its_own_size() {
        let art = encoded(
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                1920,
                620,
                image::Rgb([255, 255, 255]),
            )),
            image::ImageFormat::Jpeg,
        );
        let (made, ext) = super::make_stage(&art, &soft()).unwrap();
        assert_eq!((ext, dims(&made)), ("jpg", (1920, 620)));
        let px = image::load_from_memory(&made)
            .unwrap()
            .to_rgb8()
            .get_pixel(10, 10)
            .0;
        assert!(px[0] < 160, "{px:?}");
        assert_eq!(Variant::Stage.tag(), "stage3");
    }

    #[test]
    fn only_a_picture_bright_all_over_is_brought_down_whole() {
        let flat = |v: u8| {
            encoded(
                image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                    1920,
                    620,
                    image::Rgb([v, v, v]),
                )),
                image::ImageFormat::Png,
            )
        };
        let mean = |made: &[u8]| {
            let img = image::load_from_memory(made).unwrap().to_rgb8();
            let sum: f32 = img
                .pixels()
                .map(|p| super::srgb_to_linear(f32::from(p.0[1]) / 255.0))
                .sum();
            sum / (img.width() * img.height()) as f32
        };
        // A dark picture keeps its level: below the knee, nothing moves.
        let (dark, _) = super::make_stage(&flat(80), &soft()).unwrap();
        let level = mean(&dark);
        assert!(
            (level - super::srgb_to_linear(80.0 / 255.0)).abs() < 0.005,
            "{level}"
        );
        // A white one is not a flat light wall at the ceiling: it comes down
        // to the most a picture may be on average.
        let (white, _) = super::make_stage(&flat(255), &soft()).unwrap();
        let level = mean(&white);
        assert!((level - soft().mean_max).abs() < 0.01, "{level}");
    }

    #[test]
    fn saturate_matches_css() {
        let mut grey = [128, 128, 128, 255];
        super::saturate(&mut grey, 1.5);
        assert_eq!(grey, [128, 128, 128, 255]);
        let mut red = [200, 100, 100, 7];
        super::saturate(&mut red, 1.5);
        assert_eq!(red, [239, 89, 89, 7]);
    }

    #[test]
    fn a_new_copy_clears_the_ones_made_for_an_older_look() {
        let dir = tempfile::tempdir().unwrap();
        let old: Vec<String> = ["h960", "h1440", "h1920", "st", "stage", "stage2", "cstage"]
            .iter()
            .map(|tag| format!("slug-x_{tag}_{:016x}.jpg", 1))
            .collect();
        // The art as downloaded stays: it is what every copy is made from.
        let keep = [
            "slug-x_hero.jpg".to_owned(),
            format!("slug-y_h960_{:016x}.jpg", 1),
            format!("slug-y_stage_{:016x}.jpg", 1),
        ];
        for name in old.iter().chain(&keep) {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        let wide = encoded(
            image::DynamicImage::new_rgb8(1920, 620),
            image::ImageFormat::Jpeg,
        );
        let poster = encoded(
            image::DynamicImage::new_rgb8(600, 900),
            image::ImageFormat::Jpeg,
        );
        assert!(super::copy_of(dir.path(), "slug-x", Variant::Stage, wide).is_some());
        assert!(super::copy_of(dir.path(), "slug-x", Variant::CoverStage, poster).is_some());
        let left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        for name in &old {
            assert!(!left.contains(name), "{name} left behind");
        }
        for name in &keep {
            assert!(left.contains(name), "{name} removed");
        }
        assert!(left.iter().any(|n| n.starts_with("slug-x_stage3_")));
        assert!(left.iter().any(|n| n.starts_with("slug-x_cstage2_")));
    }

    #[test]
    fn a_copy_is_reused_until_the_art_changes() {
        let dir = tempfile::tempdir().unwrap();
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            v.sort();
            v
        };
        let first = encoded(
            image::DynamicImage::new_rgb8(600, 900),
            image::ImageFormat::Jpeg,
        );
        let copy = super::copy_of(dir.path(), "slug-x", Variant::Sized(96), first.clone()).unwrap();
        assert_eq!(dims(&copy), (96, 144));
        let made = names();
        assert_eq!(made.len(), 1);

        // Served from disk, not scaled again.
        std::fs::write(dir.path().join(&made[0]), b"from disk").unwrap();
        assert_eq!(
            super::copy_of(dir.path(), "slug-x", Variant::Sized(96), first).unwrap(),
            b"from disk"
        );

        // A game whose stem happens to end like a size step is none of its business.
        let neighbour = format!("slug-x_s96_s96_{:016x}.jpg", 1);
        std::fs::write(dir.path().join(&neighbour), b"x").unwrap();

        // New art for the same game (a custom cover, say): new copy, old one gone.
        let second = encoded(
            image::DynamicImage::new_rgb8(900, 1350),
            image::ImageFormat::Jpeg,
        );
        super::copy_of(dir.path(), "slug-x", Variant::Sized(96), second);
        let now = names();
        assert_eq!(now.len(), 2);
        assert!(now.contains(&neighbour));
        assert!(!now.contains(&made[0]));
    }
}

#[cfg(test)]
mod shop_tests {
    use super::{
        add_other_stores, as_uploaded, gog_games, gog_sized, is_shop_picture, merge_art_matches,
        ms_games, ms_product_ids, names_not_a_game, picture_ext, picture_file_stem,
        screenshot_urls, size_in, without_bands, ArtGame, ArtPic, ArtStore, PicKind, Shot,
        StoreGame,
    };
    use hoard_core::ipc::ArtMatch;

    /// Black all over but for `inside` (x0, y0, x1, y1), filled with a
    /// picture that is nowhere near black.
    fn framed(w: u32, h: u32, inside: (u32, u32, u32, u32)) -> image::DynamicImage {
        let (x0, y0, x1, y1) = inside;
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
            if x >= x0 && x < x1 && y >= y0 && y < y1 {
                image::Rgb([90 + (x % 120) as u8, 140, 60 + (y % 150) as u8])
            } else {
                image::Rgb([0, 0, 0])
            }
        }))
    }

    #[test]
    fn a_screenshots_black_bands_are_taken_off() {
        // Letterbox: 130 black lines above and below, as Horizon's has.
        let cut = without_bands(framed(1920, 1080, (0, 130, 1920, 950)));
        assert_eq!((cut.width(), cut.height()), (1920, 1080 - 2 * 132));
        // Pillarbox: a 4:3 picture inside a wide frame.
        let cut = without_bands(framed(1920, 1080, (240, 0, 1680, 1080)));
        assert_eq!((cut.width(), cut.height()), (1920 - 2 * 242, 1080));
        // A speck of noise in a band does not keep it.
        let mut noisy = framed(1920, 1080, (0, 130, 1920, 950)).into_rgb8();
        for x in [5, 700, 1500] {
            noisy.put_pixel(x, 40, image::Rgb([200, 200, 200]));
        }
        let cut = without_bands(image::DynamicImage::ImageRgb8(noisy));
        assert_eq!(cut.height(), 1080 - 2 * 132);
    }

    #[test]
    fn a_dark_picture_is_left_whole() {
        // Black all over: nothing is taken, there would be nothing left.
        let cut = without_bands(framed(1920, 1080, (0, 0, 0, 0)));
        assert_eq!((cut.width(), cut.height()), (1920, 1080));
        // A night sky: dark, but every line has its stars (1 % of it).
        let sky = image::RgbImage::from_fn(1920, 1080, |x, y| {
            if (x + y * 7) % 100 == 0 {
                image::Rgb([230, 230, 255])
            } else {
                image::Rgb([4, 6, 14])
            }
        });
        let cut = without_bands(image::DynamicImage::ImageRgb8(sky));
        assert_eq!((cut.width(), cut.height()), (1920, 1080));
        // A band more than half the picture: kept, it may be the picture.
        let cut = without_bands(framed(1920, 1080, (0, 700, 1920, 1080)));
        assert_eq!(cut.height(), 1080);
    }

    #[test]
    fn a_screenshot_is_saved_at_the_size_it_was_uploaded() {
        assert_eq!(
            as_uploaded("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1245620/ss_94.1920x1080.jpg?t=17").as_deref(),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1245620/ss_94.jpg?t=17")
        );
        // Art with no size in its name is already the biggest there is.
        assert_eq!(
            as_uploaded("https://cdn.cloudflare.steamstatic.com/steam/apps/1/library_hero.jpg"),
            None
        );
        assert_eq!(
            as_uploaded("https://s.steamstatic.com/a/ss_1.600x.jpg"),
            None
        );
        assert_eq!(
            as_uploaded("https://s.steamstatic.com/a/ss_1.axb.jpg"),
            None
        );
    }

    #[test]
    fn a_picture_is_named_for_windows_too() {
        assert_eq!(
            picture_file_stem("Grand Theft Auto V - Captura"),
            "Grand Theft Auto V - Captura"
        );
        assert_eq!(
            picture_file_stem("STAR WARS: Jedi / Survivor?"),
            "STAR WARS Jedi Survivor"
        );
        assert_eq!(picture_file_stem("..hidden. "), "hidden");
        assert_eq!(picture_file_stem("  \t "), "Hoard");
        assert_eq!(picture_file_stem("con"), "con_");
        assert_eq!(picture_file_stem(&"ñ".repeat(300)).chars().count(), 120);
    }

    #[test]
    fn a_picture_goes_by_its_own_first_bytes() {
        assert_eq!(picture_ext(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]), Some("jpg"));
        assert_eq!(picture_ext(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"), Some("png"));
        assert_eq!(picture_ext(b"BM\0\0\0\0\0\0\0\0"), Some("bmp"));
        assert_eq!(picture_ext(b"<!doctype html>"), None);
        assert_eq!(picture_ext(&[]), None);
    }

    fn m(name: &str, id: u64, whole: bool) -> ArtMatch {
        ArtMatch {
            name: name.into(),
            steam_app_id: id,
            whole,
        }
    }

    #[test]
    fn the_store_fills_in_what_the_catalogue_lacks_once() {
        let got = merge_art_matches(
            vec![m("Factorio", 427520, true)],
            vec![
                m("Factorio", 427520, true),
                m("Factorio: Space Age", 645390, true),
            ],
            &[],
            24,
        );
        let ids: Vec<u64> = got.iter().map(|g| g.steam_app_id).collect();
        assert_eq!(ids, [427520, 645390]);
    }

    #[test]
    fn a_game_with_every_word_puts_the_series_away() {
        // The catalogue only has the series; the store has the game itself.
        let got = merge_art_matches(
            vec![m("Grand Theft Auto V", 271590, false)],
            vec![m("Grand Theft Auto VI", 9, true)],
            &[],
            24,
        );
        assert_eq!(got, [m("Grand Theft Auto VI", 9, true)]);
        // Nothing whole anywhere: the series stays.
        let got = merge_art_matches(
            vec![m("Grand Theft Auto V", 271590, false)],
            vec![],
            &[],
            24,
        );
        assert_eq!(got.len(), 1);
    }

    /// Asks Steam, so it runs by hand (`--ignored`), when its answers may
    /// have changed shape.
    #[tokio::test]
    #[ignore = "asks Steam"]
    async fn steam_answers_with_covers_backgrounds_and_screenshots() {
        let urls = super::art_urls(&[271590, 3240220, 12180]).await;
        let legacy = &urls[&271590];
        assert!(
            legacy.cover.contains("library_600x900_2x.jpg"),
            "{}",
            legacy.cover
        );
        assert!(legacy.cover_small.contains("library_600x900.jpg"));
        // The newer edition keeps its art under hashed folders.
        assert!(urls[&3240220].hero.contains("/store_item_assets/"));
        // One the store no longer sells is left to the guessable paths.
        assert!(!urls.contains_key(&12180));
        let shots = super::art_screenshots(271590).await;
        assert!(shots.len() > 5, "{}", shots.len());
        assert!(shots.iter().all(|s| s.thumb.contains("600x338")));
    }

    #[test]
    fn what_the_store_finds_first_comes_first() {
        let got = merge_art_matches(
            vec![
                m("Elden: Path of the Forgotten", 715020, true),
                m("Elden Ring", 1245620, true),
            ],
            vec![],
            &[1245620, 2622380],
            24,
        );
        assert_eq!(got[0].name, "Elden Ring");
    }

    #[test]
    fn soundtracks_and_demos_are_not_games() {
        assert!(names_not_a_game("Factorio - Soundtrack"));
        assert!(names_not_a_game("Factorio Demo"));
        assert!(!names_not_a_game("Factorio: Space Age"));
        assert!(!names_not_a_game("Demonologist"));
    }

    #[test]
    fn only_the_stores_pictures_are_downloaded() {
        assert!(is_shop_picture(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/1/x.jpg"
        ));
        assert!(is_shop_picture(
            "https://cdn.cloudflare.steamstatic.com/steam/apps/1/library_hero.jpg"
        ));
        assert!(is_shop_picture(
            "https://store-images.s-microsoft.com/image/apps.48496.1.e8c4"
        ));
        assert!(is_shop_picture("https://images.gog-statics.com/abc.jpg"));
        assert!(is_shop_picture("https://images-4.gog-statics.com/abc.jpg"));
        assert!(!is_shop_picture(
            "http://cdn.cloudflare.steamstatic.com/steam/apps/1/a.jpg"
        ));
        assert!(!is_shop_picture(
            "https://steamstatic.com.example.org/a.jpg"
        ));
        assert!(!is_shop_picture("https://example.org/?.steamstatic.com"));
        assert!(!is_shop_picture("https://images-x.gog-statics.com/a.jpg"));
        assert!(!is_shop_picture("https://evil.s-microsoft.com/a.jpg"));
        assert!(!is_shop_picture("file:///etc/passwd"));
    }

    #[test]
    fn a_size_is_read_from_the_first_bytes() {
        let mut png = Vec::new();
        image::RgbImage::new(37, 21)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        // Up to the first picture data, without the end.
        assert_eq!(size_in(&png[..png.len() - 12]), Some((37, 21)));
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(640, 360, image::Rgb([200, 30, 30]))
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        assert_eq!(size_in(&jpeg[..jpeg.len() / 2]), Some((640, 360)));
        assert_eq!(size_in(b"<!doctype html>"), None);
    }

    fn pic(kind: PicKind, store: ArtStore, url: &str) -> ArtPic {
        ArtPic::new(kind, store, url.into(), url.into())
    }

    fn steam_game(name: &str, id: u32, whole: bool) -> ArtGame {
        ArtGame {
            name: name.into(),
            id: format!("steam-{id}"),
            app_id: Some(id),
            whole,
            pictures: vec![pic(PicKind::Cover, ArtStore::Steam, "s")],
        }
    }

    fn store_game(name: &str, store: ArtStore) -> StoreGame {
        StoreGame {
            name: name.into(),
            id: format!("{store:?}-{name}"),
            pictures: vec![pic(PicKind::Cover, store, name)],
        }
    }

    #[test]
    fn other_stores_join_the_game_steam_has_or_add_their_own() {
        let mut games = vec![
            steam_game("Hades", 1145360, true),
            steam_game("Hades II", 1145350, true),
        ];
        add_other_stores(
            "hades",
            &mut games,
            vec![
                store_game("Hades", ArtStore::Microsoft),
                store_game("Hades II", ArtStore::Microsoft),
                store_game("Hades' Star", ArtStore::Gog),
                store_game("The Pedestrian", ArtStore::Gog),
            ],
            12,
        );
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Hades", "Hades II", "Hades' Star"]);
        let stores = |g: &ArtGame| g.pictures.iter().map(|p| p.store).collect::<Vec<_>>();
        assert_eq!(stores(&games[0]), [ArtStore::Steam, ArtStore::Microsoft]);
        assert_eq!(stores(&games[1]), [ArtStore::Steam, ArtStore::Microsoft]);
        assert_eq!(games[2].app_id, None);

        // A gold edition is the same game; an ultimate one is a game of its
        // own, as Steam lists them. Only GOG sells these.
        let mut games = Vec::new();
        add_other_stores(
            "cyberpunk",
            &mut games,
            vec![
                store_game("Cyberpunk 2077", ArtStore::Gog),
                store_game("Cyberpunk 2077 Gold Edition", ArtStore::Gog),
                store_game("Cyberpunk 2077: Ultimate Edition", ArtStore::Gog),
            ],
            12,
        );
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert!(
            names.contains(&"Cyberpunk 2077: Ultimate Edition"),
            "{names:?}"
        );
        let plain = games.iter().find(|g| g.name == "Cyberpunk 2077").unwrap();
        assert_eq!((games.len(), plain.pictures.len()), (2, 2));
    }

    /// The two other stores themselves, and the size of a picture of each.
    /// `cargo test -p hoard-desktop -- --ignored the_other_stores_answer --nocapture`.
    #[tokio::test]
    #[ignore = "asks the Microsoft Store and GOG over the network"]
    async fn the_other_stores_answer() {
        for query in ["hades", "cyberpunk 2077"] {
            let games = super::other_store_games(query, &Default::default()).await;
            for g in &games {
                let count = |s, k| {
                    g.pictures
                        .iter()
                        .filter(|p| p.store == s && p.kind == k)
                        .count()
                };
                println!(
                    "{query}: {} ({}) covers {} wide {} shots {}",
                    g.name,
                    g.id,
                    count(ArtStore::Microsoft, PicKind::Cover)
                        + count(ArtStore::Gog, PicKind::Cover),
                    count(ArtStore::Microsoft, PicKind::Hero) + count(ArtStore::Gog, PicKind::Hero),
                    count(ArtStore::Microsoft, PicKind::Shot) + count(ArtStore::Gog, PicKind::Shot),
                );
            }
            assert!(!games.is_empty(), "nothing for {query}");
            let first = &games[0].pictures[0];
            let size = super::art_size(first.full.clone()).await;
            println!(
                "{query}: {} is {size:?}, the store says {:?}x{:?}",
                first.full, first.width, first.height
            );
            assert!(size.is_some());
        }
    }

    #[test]
    fn the_microsoft_store_gives_games_with_their_sizes() {
        let search = serde_json::json!({"Results": [{"Products": [
            {"ProductId": "9P8DL6W0JBB8", "Title": "Hades"},
            {"ProductId": "9P2B9G6PC4LG", "Title": "Tarnished Pack"},
            {"ProductId": "9P8DL6W0JBB8", "Title": "Hades"},
        ]}]});
        assert_eq!(ms_product_ids(&search), ["9P8DL6W0JBB8", "9P2B9G6PC4LG"]);
        let image = |purpose: &str, uri: &str, w: u32, h: u32| serde_json::json!({"ImagePurpose": purpose, "Uri": uri, "Width": w, "Height": h});
        let products = serde_json::json!({"Products": [
            {"ProductId": "9P8DL6W0JBB8", "ProductKind": "Game", "LocalizedProperties": [{
                "ProductTitle": "Hades",
                "Images": [
                    image("Screenshot", "//store-images.s-microsoft.com/s1", 3840, 2160),
                    image("Poster", "//store-images.s-microsoft.com/p", 1440, 2160),
                    image("BoxArt", "//store-images.s-microsoft.com/b", 1080, 1080),
                    image("Screenshot", "//store-images.s-microsoft.com/s1", 3840, 2160),
                    image("SuperHeroArt", "//store-images.s-microsoft.com/h", 3840, 2160),
                ],
            }]},
            {"ProductId": "9P2B9G6PC4LG", "ProductKind": "Durable", "LocalizedProperties": [{
                "ProductTitle": "Tarnished Pack",
                "Images": [image("Poster", "//store-images.s-microsoft.com/t", 1, 1)],
            }]},
        ]});
        let games = ms_games(&products);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "microsoft-9P8DL6W0JBB8");
        let pics = &games[0].pictures;
        let kinds: Vec<PicKind> = pics.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [PicKind::Cover, PicKind::Hero, PicKind::Shot]);
        assert_eq!(pics[0].full, "https://store-images.s-microsoft.com/p");
        assert_eq!(
            pics[0].thumb,
            "https://store-images.s-microsoft.com/p?w=300&q=80"
        );
        assert_eq!((pics[0].width, pics[0].height), (Some(1440), Some(2160)));
    }

    #[test]
    fn gog_gives_covers_wide_art_and_screenshots() {
        let found = serde_json::json!({"products": [{
            "id": "2093619782",
            "title": "Cyberpunk 2077",
            "coverVertical": "https://images.gog-statics.com/v.jpg",
            "coverHorizontal": "https://images.gog-statics.com/banner.png",
            "galaxyBackgroundImage": "https://images.gog-statics.com/bg.jpg",
            "screenshots": ["https://images.gog-statics.com/s1_{formatter}.jpg", "http://x/s2_{formatter}.jpg"],
        }, {"id": 1, "title": ""}]});
        let games = gog_games(&found);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "gog-2093619782");
        let pics = &games[0].pictures;
        assert_eq!(pics.len(), 3);
        assert_eq!(
            pics[1].thumb,
            "https://images.gog-statics.com/bg_product_card_v2_mobile_slider_639.jpg"
        );
        assert_eq!(pics[2].full, "https://images.gog-statics.com/s1.jpg");
        assert_eq!(pics[2].thumb, "https://images.gog-statics.com/s1_ggvgm.jpg");
        assert_eq!(
            gog_sized("https://images.gog-statics.com/noext", "x"),
            "https://images.gog-statics.com/noext"
        );
    }

    #[test]
    fn every_full_size_screenshot_is_listed() {
        let json = serde_json::json!({
            "12": { "success": true, "data": { "screenshots": [
                { "id": 0, "path_full": "https://s.steamstatic.com/a.jpg",
                  "path_thumbnail": "https://s.steamstatic.com/a.600x338.jpg" },
                { "id": 1, "path_full": "http://insecure/b.jpg" },
                { "id": 2, "path_full": "https://s.steamstatic.com/c.jpg" }
            ] } }
        });
        let shot = |thumb: &str, full: &str| Shot {
            thumb: thumb.into(),
            full: full.into(),
        };
        assert_eq!(
            screenshot_urls(&json, "12"),
            [
                shot(
                    "https://s.steamstatic.com/a.600x338.jpg",
                    "https://s.steamstatic.com/a.jpg"
                ),
                shot(
                    "https://s.steamstatic.com/c.jpg",
                    "https://s.steamstatic.com/c.jpg"
                ),
            ]
        );
        assert!(screenshot_urls(&serde_json::json!({}), "12").is_empty());
    }
}
