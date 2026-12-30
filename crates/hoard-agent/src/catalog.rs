//! The game catalogue (Ludusavi) as the app keeps it: refreshed from upstream
//! into the user's cache, with a small sidecar that says when.
//!
//! The service refreshes it (ADR 0021, Slice 8), so the window never loads it. A
//! desktop that meets an older service still refreshes on its own, through these
//! same functions.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::launch::kv;

/// How stale the cached catalogue gets before a refresh: a day, which is how often
/// Ludusavi publishes, and what the Settings copy promises.
pub const REFRESH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Sidecar next to the catalogue JSON, so "updated N days ago" needs no parse of
/// the catalogue itself.
const META_FILENAME: &str = "ludusavi-catalog.meta.json";

/// The catalogue in use.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogStatus {
    pub games: usize,
    /// A downloaded copy is in use rather than the one the build shipped with.
    pub has_runtime_override: bool,
    /// Unix seconds of the last refresh, when there was one.
    pub updated_at: Option<u64>,
}

/// A refresh that went through.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogUpdate {
    pub games: usize,
    pub updated_at: u64,
    pub size_bytes: u64,
    /// For diagnostics; never shown to users.
    pub path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Meta {
    version: u8,
    updated_at: u64,
    games: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<SourceCopy>,
}

/// The upstream file the stored copy was made from, so that a refresh can ask for
/// it only if there is a newer one: it is 18 MB down, and converting it is the
/// highest the service's memory ever gets.
#[derive(Debug, Serialize, Deserialize)]
struct SourceCopy {
    etag: String,
    /// The Hoard that converted it. Another one may keep fields this one dropped.
    made_by: String,
    /// What was written. A copy of another size is not the one this describes.
    size_bytes: u64,
}

impl SourceCopy {
    fn still_good(&self, size_bytes: u64) -> bool {
        self.made_by == env!("CARGO_PKG_VERSION") && self.size_bytes == size_bytes
    }
}

fn meta_path() -> Option<PathBuf> {
    let runtime = hoard_manifest::ludusavi::runtime_override_path()?;
    Some(runtime.with_file_name(META_FILENAME))
}

fn read_meta() -> Option<Meta> {
    let bytes = std::fs::read(meta_path()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Download the upstream manifest, convert it and store it as the runtime
/// override. `stage` hears `downloading`, `parsing`, `saving` and `done`, for a UI
/// that wants to say which; when upstream has nothing newer it goes straight to
/// `done`.
///
/// The process that runs this keeps using the catalogue it loaded: the new one is
/// picked up by the next start, because swapping it under a running sweep would
/// make one report out of two catalogues.
pub async fn refresh(stage: impl Fn(&'static str)) -> anyhow::Result<CatalogUpdate> {
    refresh_from(hoard_manifest::ludusavi::DEFAULT_UPSTREAM_URL, stage).await
}

async fn refresh_from(url: &str, stage: impl Fn(&'static str)) -> anyhow::Result<CatalogUpdate> {
    let path = hoard_manifest::ludusavi::runtime_override_path()
        .ok_or_else(|| anyhow::anyhow!("no cache dir on this system"))?;
    let stored_bytes = || std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let stored = read_meta().filter(|m| {
        m.copy
            .as_ref()
            .is_some_and(|c| c.still_good(stored_bytes()))
    });

    stage("downloading");
    tracing::info!(url, "fetching Ludusavi manifest");
    // The YAML is ~17 MB and GitHub raw is usually quick; the ceiling is for a
    // stream that stalls, which would otherwise hold the refresh for ever.
    let client = reqwest::Client::builder()
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut request = client.get(url);
    if let Some(copy) = stored.as_ref().and_then(|m| m.copy.as_ref()) {
        request = request.header(reqwest::header::IF_NONE_MATCH, &copy.etag);
    }
    let response = request.send().await?.error_for_status()?;
    let done = |meta: Meta| {
        // Best effort: without it Settings says "unknown" instead of a date, and the
        // next check refreshes again, which is the safe side to err on.
        if let (Some(at), Ok(json)) = (meta_path(), serde_json::to_vec(&meta)) {
            let _ = std::fs::write(at, json);
        }
        stage("done");
        CatalogUpdate {
            games: meta.games,
            updated_at: meta.updated_at,
            size_bytes: stored_bytes(),
            path: path.display().to_string(),
        }
    };
    if let (reqwest::StatusCode::NOT_MODIFIED, Some(meta)) = (response.status(), stored) {
        tracing::info!("the stored catalogue is still the latest");
        return Ok(done(Meta {
            updated_at: now_secs(),
            ..meta
        }));
    }
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let yaml = response.text().await?;
    tracing::info!(bytes = yaml.len(), "manifest downloaded");

    stage("parsing");
    let games =
        tokio::task::spawn_blocking(move || hoard_manifest::ludusavi::save_runtime_override(&yaml))
            .await??;

    stage("saving");
    Ok(done(Meta {
        version: 1,
        updated_at: now_secs(),
        games,
        copy: etag.map(|etag| SourceCopy {
            etag,
            made_by: env!("CARGO_PKG_VERSION").to_string(),
            size_bytes: stored_bytes(),
        }),
    }))
}

/// The catalogue in use. It loads it when nothing has yet, which is why only the
/// service should ask.
pub fn status() -> CatalogStatus {
    let has_runtime_override = hoard_manifest::ludusavi::runtime_override_path()
        .map(|p| p.exists())
        .unwrap_or(false);
    CatalogStatus {
        games: hoard_manifest::ludusavi::catalog_size(),
        has_runtime_override,
        updated_at: read_meta().map(|m| m.updated_at),
    }
}

/// The cached copy is missing, unreadable or older than [`REFRESH_AFTER`].
pub fn is_stale() -> bool {
    match read_meta() {
        Some(meta) => now_secs().saturating_sub(meta.updated_at) >= REFRESH_AFTER.as_secs(),
        None => true,
    }
}

/// The Steam app id the catalogue gives a slug, for the cover art.
pub fn steam_app_id(slug: &str) -> Option<u64> {
    hoard_manifest::ludusavi::find_by_slug(slug).and_then(|e| e.steam_app_id)
}

/// How long [`SteamHere::now`] answers from memory. Finding the libraries sweeps
/// the disks, and the Library and every game's page ask.
const STEAM_HERE_FOR: Duration = Duration::from_secs(60);

/// The games Steam itself has on this machine: the ones it installed, and the
/// ones whose cloud copy it keeps a record of, which outlives an uninstall.
///
/// The catalogue's Steam Cloud flag is about the Steam edition of a game. Alone
/// it also said yes to a copy from anywhere else, which Steam never saw and does
/// not sync (Horizon Zero Dawn on a Windows machine, 20-12-2026).
#[derive(Debug, Default)]
pub struct SteamHere {
    apps: HashSet<u64>,
    accounts: Vec<SteamAccount>,
}

/// One account's folder in `userdata`, and where its owner switched Steam Cloud
/// off.
#[derive(Debug)]
struct SteamAccount {
    dir: PathBuf,
    off: bool,
    off_for: HashSet<u64>,
}

impl SteamHere {
    /// Blocking: it may sweep the disks for Steam libraries.
    pub fn now() -> Arc<Self> {
        static LAST: Mutex<Option<(Instant, Arc<SteamHere>)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, here)) = last.as_ref() {
            if at.elapsed() < STEAM_HERE_FOR {
                return here.clone();
            }
        }
        let libraries = crate::steam::detect_steam_libraries(crate::manifest::Os::current());
        let here = Arc::new(Self::in_libraries(&libraries));
        *last = Some((Instant::now(), here.clone()));
        here
    }

    fn in_libraries(libraries: &[PathBuf]) -> Self {
        let mut apps: HashSet<u64> = crate::steam::list_installed_steam_games_in(libraries)
            .unwrap_or_default()
            .into_iter()
            .map(|app| app.app_id)
            .collect();
        let accounts: Vec<SteamAccount> = crate::steam::steam_user_dirs(libraries)
            .unwrap_or_default()
            .into_iter()
            .map(SteamAccount::at)
            .collect();
        for account in &accounts {
            apps.extend(cloud_records(&account.dir));
        }
        Self { apps, accounts }
    }

    /// Steam Cloud syncs this game here: the catalogue says it can, and Steam
    /// has the game. A slug the catalogue does not know (a folder picked by
    /// hand, an emulator) is `false`.
    pub fn syncs(&self, slug: &str) -> bool {
        hoard_manifest::ludusavi::find_by_slug(slug).is_some_and(|e| {
            e.cloud_steam
                && e.steam_app_id
                    .iter()
                    .chain(e.steam_extra_ids)
                    .any(|id| self.apps.contains(id))
        })
    }

    /// Steam has put files of this game in its cloud and still may: what
    /// [`crate::steam_saves`] asks before leaving a game to Steam on its own.
    /// [`Self::syncs`] is not enough for that, it says yes to a game whose cloud
    /// never ran.
    pub fn copied(&self, slug: &str) -> bool {
        hoard_manifest::ludusavi::find_by_slug(slug).is_some_and(|e| {
            e.cloud_steam
                && e.steam_app_id
                    .iter()
                    .chain(e.steam_extra_ids)
                    .any(|id| self.accounts.iter().any(|a| a.copied(*id)))
        })
    }
}

impl SteamAccount {
    fn at(dir: PathBuf) -> Self {
        let shared = std::fs::read(dir.join("7/remote/sharedconfig.vdf"))
            .ok()
            .and_then(|b| kv::parse(&String::from_utf8_lossy(&b)));
        let steam = shared
            .as_ref()
            .and_then(|root| root.path(&["UserRoamingConfigStore", "Software", "Valve", "Steam"]));
        let is_off =
            |node: &kv::Node| node.get("cloudenabled").and_then(kv::Node::str) == Some("0");
        let off_for = match steam.and_then(|s| s.get("apps")) {
            Some(kv::Node::Map(apps)) => apps
                .iter()
                .filter(|(_, app)| is_off(app))
                .filter_map(|(id, _)| id.parse().ok())
                .collect(),
            _ => HashSet::new(),
        };
        Self {
            off: steam.is_some_and(is_off),
            off_for,
            dir,
        }
    }

    fn copied(&self, app: u64) -> bool {
        if self.off || self.off_for.contains(&app) {
            return false;
        }
        std::fs::read(self.dir.join(app.to_string()).join("remotecache.vdf"))
            .ok()
            .and_then(|b| kv::parse(&String::from_utf8_lossy(&b)))
            .is_some_and(|root| lists_a_copied_file(&root))
    }
}

/// A `remotecache.vdf` also names files Steam only plans to sync, with every
/// field at zero: a Linux laptop had ten of those for each of two games whose
/// cloud was empty, and on a Windows machine all 16 records of synced games had
/// a `remotetime` in every entry (30-12-2026).
fn lists_a_copied_file(root: &kv::Node) -> bool {
    let kv::Node::Map(apps) = root else {
        return false;
    };
    apps.iter()
        .filter_map(|(_, app)| match app {
            kv::Node::Map(files) => Some(files),
            kv::Node::Str(_) => None,
        })
        .flatten()
        .filter_map(|(_, file)| file.get("remotetime")?.str()?.parse::<u64>().ok())
        .any(|at| at > 0)
}

/// The apps one account's `userdata` has a cloud record for:
/// `<appid>/remotecache.vdf`, where Steam lists the files it synced.
fn cloud_records(account: &Path) -> Vec<u64> {
    let Ok(entries) = std::fs::read_dir(account) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().join("remotecache.vdf").is_file())
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

/// The slugs among `slugs` that Steam Cloud syncs on this machine, once each and
/// sorted: [`SteamHere::syncs`], or its mark in a tracked folder. The Library
/// asks for all its games in one go: only a detected game carries the flag, and
/// tracked, cloud-only and played ones would otherwise cost a question each.
pub fn steam_cloud_slugs<S: AsRef<str>>(slugs: &[S]) -> Vec<String> {
    let steam = SteamHere::now();
    let state = crate::state::CliState::load_default().map(|(state, _)| state);
    let marked = |slug: &str| {
        state.as_ref().is_ok_and(|state| {
            state
                .saves
                .values()
                .filter(|s| s.game_slug == slug)
                .any(|s| !steam_autocloud_folders(std::slice::from_ref(&s.local_path)).is_empty())
        })
    };
    slugs
        .iter()
        .map(AsRef::as_ref)
        .filter(|slug| steam.syncs(slug) || marked(slug))
        .map(str::to_owned)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// What Steam leaves at the root of every folder its Auto-Cloud syncs.
const STEAM_AUTOCLOUD_MARK: &str = "steam_autocloud.vdf";

/// Which other cloud keeps this game's saves, for its page: Steam has the game
/// here and, stronger, the tracked folders where it left its mark.
pub fn game_cloud(slug: &str) -> hoard_core::ipc::GameCloud {
    let state = crate::state::CliState::load_default()
        .map(|(state, _)| state)
        .unwrap_or_default();
    let choice = state.steam_choices.get(slug).copied();
    let folders: Vec<PathBuf> = state
        .saves
        .values()
        .filter(|s| s.game_slug == slug)
        .map(|s| s.local_path.clone())
        .collect();
    let steam = SteamHere::now();
    hoard_core::ipc::GameCloud {
        steam: steam.syncs(slug),
        steam_copied: steam.copied(slug),
        choice,
        steam_seen: steam_autocloud_folders(&folders)
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    }
}

/// The folders among `folders` that Steam Cloud syncs on this machine. The mark
/// sits at the root Steam syncs, which is the tracked folder itself on 5 of the
/// 38 a Windows machine tracked (17-12-2026), but can be one level above it
/// (`Saved` over `SaveGames`) or below it (a game folder over its `saves`).
///
/// The folder above does not count when it is one every game shares: Steam marks
/// `Saved Games` itself for a game that syncs all of it (seen on a Linux laptop,
/// 17-12-2026), and that mark says nothing about the other games in there.
pub fn steam_autocloud_folders(folders: &[PathBuf]) -> Vec<PathBuf> {
    const SHARED: [&str; 10] = [
        "saved games",
        "documents",
        "my games",
        "appdata",
        "local",
        "locallow",
        "roaming",
        "share",
        ".config",
        "application support",
    ];
    let marked = |dir: &std::path::Path| dir.join(STEAM_AUTOCLOUD_MARK).is_file();
    let own_parent = |dir: &std::path::Path| {
        dir.file_name()
            .is_some_and(|n| !SHARED.contains(&n.to_string_lossy().to_lowercase().as_str()))
    };
    folders
        .iter()
        .filter(|folder| {
            marked(folder)
                || folder.parent().is_some_and(|p| own_parent(p) && marked(p))
                || std::fs::read_dir(folder).is_ok_and(|entries| {
                    entries
                        .flatten()
                        .take(64)
                        .any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && marked(&e.path()))
                })
        })
        .cloned()
        .collect()
}

/// The Library's Steam Cloud filter, asked for in Hoard-help: people want to see
/// which games have no copy anywhere but this machine.
///
/// It only narrows a list. The flag can be wrong for one game (Steam Cloud
/// switched off for it, a catalogue entry out of date), so nothing that tracks,
/// backs up or restores reads it; those ask [`SteamHere::copied`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SteamCloudFilter {
    /// Leave out the games Steam Cloud syncs.
    Hide,
    /// Keep only those.
    Only,
}

impl SteamCloudFilter {
    pub fn keeps(self, steam_cloud: bool) -> bool {
        match self {
            Self::Hide => !steam_cloud,
            Self::Only => steam_cloud,
        }
    }
}

impl std::str::FromStr for SteamCloudFilter {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "hide" => Ok(Self::Hide),
            "only" => Ok(Self::Only),
            other => Err(format!("expected `hide` or `only`, got `{other}`")),
        }
    }
}

/// The catalogue as a search, for Cloud, which serves none: it is the same
/// Ludusavi data a self-hosted server loads into `/v1/games`, and this answers
/// the way that route does (substring of slug or name ignoring case, by slug,
/// at most `limit`).
pub fn search(query: Option<&str>, limit: usize) -> Vec<hoard_core::wire::Game> {
    let needle = query
        .map(|q| q.trim().to_lowercase())
        .filter(|q| !q.is_empty());
    let mut hits: Vec<_> = hoard_manifest::ludusavi::catalog()
        .iter()
        .filter(|e| {
            needle.as_deref().is_none_or(|n| {
                e.slug.to_lowercase().contains(n) || e.display_name.to_lowercase().contains(n)
            })
        })
        .collect();
    hits.sort_by(|a, b| a.slug.cmp(b.slug));
    hits.into_iter().filter_map(as_game).take(limit).collect()
}

/// One catalogue entry by slug, shaped like `/v1/games/{slug}`.
pub fn game(slug: &str) -> Option<hoard_core::wire::Game> {
    hoard_manifest::ludusavi::find_by_slug(slug).and_then(as_game)
}

fn as_game(e: &hoard_manifest::ludusavi::LudusaviEntry) -> Option<hoard_core::wire::Game> {
    Some(hoard_core::wire::Game {
        slug: hoard_core::ids::GameSlug::parse(e.slug).ok()?,
        display_name: e.display_name.to_string(),
        engine: None,
        save_paths_json: serde_json::to_string(&e.paths).ok(),
    })
}

/// What a window asks the service about one game instead of loading the catalogue.
pub fn facts(slug: &str) -> hoard_core::ipc::GameFacts {
    hoard_core::ipc::GameFacts {
        steam_app_id: steam_app_id(slug),
        shields: crate::savefilter::shields_for_slug(slug),
        install_saves: crate::savefilter::install_save_patterns(slug),
        display_name: hoard_manifest::ludusavi::find_by_slug(slug)
            .map(|e| e.display_name.to_string()),
    }
}

/// How many games one art search answers with: two rows of covers.
pub const ART_SEARCH_LIMIT: usize = 24;

/// The catalogue's games whose name looks like `query`, for picking a cover or
/// a background by hand: the catalogue and its title-only index both, only the
/// games with a Steam app id (that is where the art is), best first and once
/// each. See [`art_matches`] for what "looks like" means.
pub fn art_search(query: &str, limit: usize) -> Vec<hoard_core::ipc::ArtMatch> {
    let catalogue = hoard_manifest::ludusavi::catalog()
        .iter()
        .map(|e| (e.display_name, e.steam_app_id));
    let titles = hoard_manifest::ludusavi::titles()
        .iter()
        .map(|t| (t.display_name, t.steam_app_id));
    art_matches(query, catalogue.chain(titles), limit)
}

/// The games among `names` that answer `query`, best first.
///
/// A name answers whole when every word asked for is in it, the last one
/// possibly half typed, and a number the same as its roman numeral (`gta 6`
/// and `Grand Theft Auto VI`). The first word may also stand for the
/// initials of the name's first words: `gta`, `cod`, `re 4`.
///
/// When no name answers whole, the words at the end are let go one by one
/// until some do, and those come back marked not whole: `GTA 6` is in no
/// catalogue yet, and every Grand Theft Auto is. That is the series, and the
/// window says so.
///
/// Initials are loose: `gta` is also Get to a Gun and Golden Tee Arcade. The
/// names they stand for come grouped, the biggest group first, and once one
/// is a series (three games or more) a name alone in its group is left out.
/// A series goes right after the name itself: `cod` is Call of Duty before
/// it is Code 7, which `cod` only starts.
pub fn art_matches<'a>(
    query: &str,
    names: impl Iterator<Item = (&'a str, Option<u64>)>,
    limit: usize,
) -> Vec<hoard_core::ipc::ArtMatch> {
    let mut asked = art_words(query);
    if asked.is_empty() {
        return Vec::new();
    }
    let names: Vec<(&str, u64, Vec<String>)> = names
        .filter_map(|(name, id)| Some((name, id?, art_words(name))))
        .collect();
    let mut whole = true;
    loop {
        let mut hits: Vec<ArtHit> = names
            .iter()
            .filter_map(|(name, id, words)| {
                let (rank, initials) = art_rank(&asked, words)?;
                Some(ArtHit {
                    rank,
                    group: initials.map(|n| words[..n].join(" ")),
                    name,
                    id: *id,
                    words,
                })
            })
            .collect();
        if !hits.is_empty() || asked.len() == 1 {
            let mut sizes: std::collections::HashMap<String, usize> = Default::default();
            for group in hits.iter().filter_map(|h| h.group.clone()) {
                *sizes.entry(group).or_default() += 1;
            }
            let size = |h: &ArtHit| h.group.as_ref().map_or(0, |g| sizes[g]);
            if sizes.values().any(|n| *n >= 3) {
                hits.retain(|h| h.group.is_none() || size(h) > 1);
            }
            let rank = |h: &ArtHit| if size(h) >= 3 { 1 } else { h.rank };
            hits.sort_by(|a, b| {
                rank(a)
                    .cmp(&rank(b))
                    .then_with(|| size(b).cmp(&size(a)))
                    .then_with(|| natural(a.words, b.words))
            });
            let mut seen = std::collections::HashSet::new();
            return hits
                .into_iter()
                .filter(|h| seen.insert(h.id))
                .take(limit)
                .map(|h| hoard_core::ipc::ArtMatch {
                    name: h.name.to_string(),
                    steam_app_id: h.id,
                    whole,
                })
                .collect();
        }
        asked.pop();
        whole = false;
    }
}

/// One name that answers an art search, while they are put in order.
struct ArtHit<'a> {
    /// See [`art_rank`].
    rank: u8,
    /// The name's words its initials stood for, when that is how it answered.
    group: Option<String>,
    name: &'a str,
    id: u64,
    words: &'a [String],
}

/// A name as the words a search compares: lowercased, accents and punctuation
/// gone, a roman numeral up to XX as its number.
fn art_words(name: &str) -> Vec<String> {
    const ROMAN: [&str; 20] = [
        "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv",
        "xv", "xvi", "xvii", "xviii", "xix", "xx",
    ];
    let folded: String = name.to_lowercase().chars().map(unaccent).collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| match ROMAN.iter().position(|r| *r == w) {
            Some(i) => (i + 1).to_string(),
            None => w.to_string(),
        })
        .collect()
}

/// The plain letter under the accents games are named with: `pokemon` finds
/// Pokémon, `nier` NieR.
fn unaccent(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// How well a name's `words` answer the `asked` ones, lower is better: 0 the
/// name itself, 1 the name starting with them, 2 every word somewhere in it,
/// 3 the same through the initials, with how many of the name's words they
/// stood for. `None` when it does not answer.
fn art_rank(asked: &[String], words: &[String]) -> Option<(u8, Option<usize>)> {
    if asked == words {
        return Some((0, None));
    }
    if all_in(asked, words) {
        let leads = asked.len() <= words.len()
            && asked
                .iter()
                .zip(words)
                .enumerate()
                .all(|(i, (a, w))| a == w || (i + 1 == asked.len() && typed(a, w)));
        return Some((if leads { 1 } else { 2 }, None));
    }
    // `gta` for Grand Theft Auto: two letters or more, all letters, and the
    // name has at least as many words to give them.
    let first = &asked[0];
    let n = first.chars().count();
    if n >= 2 && n <= words.len() && first.chars().all(char::is_alphabetic) {
        let initials: String = words[..n].iter().filter_map(|w| w.chars().next()).collect();
        if initials == *first && all_in(&asked[1..], &words[n..]) {
            return Some((3, Some(n)));
        }
    }
    None
}

/// Every asked word is a word of the name, each its own; the last one may be
/// half typed. A number never is: `1` is not the start of `12`.
fn all_in(asked: &[String], words: &[String]) -> bool {
    let mut used = vec![false; words.len()];
    asked.iter().enumerate().all(|(i, a)| {
        let last = i + 1 == asked.len();
        let found = words
            .iter()
            .enumerate()
            .find(|(j, w)| !used[*j] && (*w == a || (last && typed(a, w))));
        match found {
            Some((j, _)) => {
                used[j] = true;
                true
            }
            None => false,
        }
    })
}

/// `a` is the start of the word `w`, and not a number.
fn typed(a: &str, w: &str) -> bool {
    !a.chars().all(|c| c.is_ascii_digit()) && w.starts_with(a)
}

/// Names in the order a person counts them: `Grand Theft Auto 2` before
/// `Grand Theft Auto 4` (once `IV`), and both before `… Vice City`.
fn natural(a: &[String], b: &[String]) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b) {
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if order.is_ne() {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

#[cfg(test)]
mod art_tests {
    use super::*;

    const NAMES: &[(&str, Option<u64>)] = &[
        ("Grand Theft Auto V", Some(271590)),
        ("Grand Theft Auto IV: The Complete Edition", Some(12210)),
        ("Grand Theft Auto 2", Some(12180)),
        ("Grand Theft Auto: Vice City", Some(12110)),
        ("Grand Theft Auto", Some(12170)),
        ("Grand Theft Auto: San Andreas", Some(12120)),
        ("Grand Theft Auto: San Andreas", Some(12120)),
        ("Great Train Adventure", None),
        ("Get to a Gun", Some(935320)),
        ("Golden Tee Arcade Classics", Some(3698680)),
        ("Factorio", Some(427520)),
        ("Pokémon Legends", Some(1)),
        ("Resident Evil 4", Some(2050650)),
    ];

    fn ask(query: &str) -> Vec<(String, bool)> {
        art_matches(query, NAMES.iter().copied(), ART_SEARCH_LIMIT)
            .into_iter()
            .map(|m| (m.name, m.whole))
            .collect()
    }

    #[test]
    fn initials_bring_the_whole_series_in_counting_order() {
        let names: Vec<String> = ask("GTA").into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            [
                "Grand Theft Auto",
                "Grand Theft Auto 2",
                "Grand Theft Auto IV: The Complete Edition",
                "Grand Theft Auto V",
                "Grand Theft Auto: San Andreas",
                "Grand Theft Auto: Vice City",
            ]
        );
    }

    #[test]
    fn a_number_finds_its_roman_numeral_and_a_missing_one_falls_back_to_the_series() {
        assert_eq!(ask("gta 5"), [("Grand Theft Auto V".to_string(), true)]);
        assert_eq!(
            ask("grand theft auto iv")[0].0,
            "Grand Theft Auto IV: The Complete Edition"
        );
        let six = ask("GTA 6");
        assert_eq!(six.len(), 6);
        assert!(six.iter().all(|(_, whole)| !whole));
    }

    #[test]
    fn the_name_itself_comes_first_and_half_a_word_is_enough() {
        assert_eq!(ask("factorio"), [("Factorio".to_string(), true)]);
        assert_eq!(ask("fact")[0].0, "Factorio");
        assert_eq!(ask("pokemon")[0].0, "Pokémon Legends");
        assert_eq!(ask("re 4")[0].0, "Resident Evil 4");
        // A number is never half typed.
        assert!(ask("gta 1").iter().all(|(_, whole)| !whole));
    }

    #[test]
    fn a_name_that_only_shares_the_initials_makes_way_for_the_series() {
        let names: Vec<String> = ask("gta").into_iter().map(|(n, _)| n).collect();
        assert!(!names
            .iter()
            .any(|n| n.starts_with("Get") || n.starts_with("Golden")));
        // A series before a name `cod` only starts.
        let cod = art_matches(
            "cod",
            [
                ("Code 7", Some(1)),
                ("Call of Duty", Some(2)),
                ("Call of Duty 2", Some(3)),
                ("Call of Duty 4", Some(4)),
            ]
            .into_iter(),
            ART_SEARCH_LIMIT,
        );
        let cod: Vec<&str> = cod.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            cod,
            ["Call of Duty", "Call of Duty 2", "Call of Duty 4", "Code 7"]
        );
        // With no series to make way for, they stay.
        let few = art_matches(
            "gta",
            [("Get to a Gun", Some(1)), ("Grand Theft Auto", Some(2))].into_iter(),
            ART_SEARCH_LIMIT,
        );
        assert_eq!(few.len(), 2);
    }

    #[test]
    fn nothing_for_nothing() {
        assert!(ask("  ").is_empty());
        assert!(ask("zzzz").is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalogue's flag is about the Steam edition: a copy Steam never saw
    /// is not in Steam Cloud, installed from elsewhere or not.
    #[test]
    fn steam_cloud_needs_steam_to_have_the_game() {
        const HORIZON: &str = "horizon-zero-dawn";
        let lib = tempfile::tempdir().unwrap();
        let libs = [lib.path().to_path_buf()];
        let steamapps = lib.path().join("steamapps");
        let account = lib.path().join("userdata/1");
        std::fs::create_dir_all(&steamapps).unwrap();
        // Without the record, a folder in `userdata` is only screenshots or
        // settings.
        std::fs::create_dir_all(account.join("1151640")).unwrap();
        assert!(!SteamHere::in_libraries(&libs).syncs(HORIZON));

        let record = account.join("1151640/remotecache.vdf");
        std::fs::write(&record, "").unwrap();
        assert!(SteamHere::in_libraries(&libs).syncs(HORIZON), "uninstalled");
        std::fs::remove_file(record).unwrap();

        std::fs::write(
            steamapps.join("appmanifest_1151640.acf"),
            r#""AppState" { "appid" "1151640" "name" "Horizon Zero Dawn" "installdir" "Horizon Zero Dawn" }"#,
        )
        .unwrap();
        let here = SteamHere::in_libraries(&libs);
        assert!(here.syncs(HORIZON), "installed");
        assert!(!here.syncs("elden-ring"));
        assert!(!here.syncs("a-folder-picked-by-hand"));
    }

    /// Leaving a game to Steam takes a file Steam did put in its cloud, and a
    /// cloud nobody switched off.
    #[test]
    fn a_game_is_copied_by_steam_only_once_a_file_went_up() {
        const HORIZON: &str = "horizon-zero-dawn";
        let lib = tempfile::tempdir().unwrap();
        let libs = [lib.path().to_path_buf()];
        let account = lib.path().join("userdata/1");
        let record = account.join("1151640/remotecache.vdf");
        let shared = account.join("7/remote/sharedconfig.vdf");
        for f in [&record, &shared] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        }
        let copied = || SteamHere::in_libraries(&libs).copied(HORIZON);
        let entry = |remotetime: u64| {
            format!(
                r#""1151640" {{ "ChangeNumber" "4" "Saved Game/a.dat" {{ "root" "0" "size" "0" "remotetime" "{remotetime}" "syncstate" "2" }} }}"#
            )
        };
        let settings = |steam: &str| {
            format!(
                r#""UserRoamingConfigStore" {{ "Software" {{ "Valve" {{ "Steam" {{ {steam} }} }} }} }}"#
            )
        };

        std::fs::write(&record, "").unwrap();
        assert!(!copied(), "an empty record");
        std::fs::write(&record, entry(0)).unwrap();
        assert!(!copied(), "files it never put up");
        assert!(SteamHere::in_libraries(&libs).syncs(HORIZON));
        std::fs::write(&record, entry(1_795_978_470)).unwrap();
        assert!(copied());

        std::fs::write(
            &shared,
            settings(r#""apps" { "1151640" { "cloudenabled" "0" } }"#),
        )
        .unwrap();
        assert!(!copied(), "switched off for the game");
        std::fs::write(
            &shared,
            settings(r#""apps" { "220" { "cloudenabled" "0" } }"#),
        )
        .unwrap();
        assert!(copied(), "switched off for another one");
        std::fs::write(&shared, settings(r#""CloudEnabled" "0""#)).unwrap();
        assert!(!copied(), "switched off for all of Steam");
    }

    /// Steam marks the root it syncs: the folder itself, the one above it or one
    /// below it count; a sibling's mark does not.
    #[test]
    fn steam_cloud_is_seen_by_its_mark_near_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let mk = |rel: &str, mark: bool| {
            let dir = root.path().join(rel);
            std::fs::create_dir_all(&dir).unwrap();
            if mark {
                std::fs::write(dir.join(STEAM_AUTOCLOUD_MARK), "").unwrap();
            }
            dir
        };
        let itself = mk("Astro/Saved/SaveGames", true);
        let under = mk("Saved/SaveGames", false);
        mk("Saved", true);
        let over = mk("Planet/x", false);
        mk("Planet/x/saves", true);
        let plain = mk("Other/saves", false);
        mk("Other/sibling", true);
        // Steam marks a shared root for one game; the others in it are not synced.
        mk("Saved Games", true);
        let shared = mk("Saved Games/Another Game", false);
        let seen =
            steam_autocloud_folders(&[itself.clone(), under.clone(), over.clone(), plain, shared]);
        assert_eq!(seen, vec![itself, under, over]);
    }

    #[test]
    fn the_steam_cloud_filter_hides_or_keeps_only_those_games() {
        assert!(SteamCloudFilter::Hide.keeps(false));
        assert!(!SteamCloudFilter::Hide.keeps(true));
        assert!(SteamCloudFilter::Only.keeps(true));
        assert!(!SteamCloudFilter::Only.keeps(false));
    }

    /// The CLI flag and the wire spell it the same way.
    #[test]
    fn the_filter_reads_the_way_it_serializes() {
        for filter in [SteamCloudFilter::Hide, SteamCloudFilter::Only] {
            let wire = serde_json::to_value(filter).unwrap();
            assert_eq!(
                wire.as_str().unwrap().parse::<SteamCloudFilter>(),
                Ok(filter)
            );
        }
        assert!("Hide".parse::<SteamCloudFilter>().is_err());
    }

    /// Asked again, upstream says nothing changed and the stored catalogue stays as
    /// it was; asked with that copy gone, the whole file comes down again.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_refresh_downloads_only_what_changed() {
        use std::io::{BufRead, BufReader, Write};

        // Loaded first: otherwise a test on another thread could load the one-game
        // catalogue this one stores.
        hoard_manifest::ludusavi::catalog();
        let _guard = crate::test_lock::ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let cache = tempfile::tempdir().unwrap();
        let before = std::env::var_os("XDG_CACHE_HOME");
        std::env::set_var("XDG_CACHE_HOME", cache.path());

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let upstream = std::thread::spawn(move || {
            let yaml = "Some Game:\n  files:\n    <home>/some-game:\n      tags: [save]\n";
            let mut answered = Vec::new();
            for _ in 0..3 {
                let (mut sock, _) = listener.accept().unwrap();
                let asked_with = BufReader::new(sock.try_clone().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|l| !l.is_empty())
                    .find(|l| l.eq_ignore_ascii_case("if-none-match: \"v1\""));
                let (status, body) = match asked_with {
                    Some(_) => ("304 Not Modified", ""),
                    None => ("200 OK", yaml),
                };
                write!(
                    sock,
                    "HTTP/1.1 {status}\r\netag: \"v1\"\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                answered.push(status);
            }
            answered
        });

        let rt = tokio::runtime::Runtime::new().unwrap();
        let first = rt.block_on(refresh_from(&url, |_| ())).unwrap();
        let again = rt.block_on(refresh_from(&url, |_| ())).unwrap();
        assert_eq!((first.games, again.games), (1, 1));
        assert_eq!(first.size_bytes, again.size_bytes);
        std::fs::remove_file(&first.path).unwrap();
        rt.block_on(refresh_from(&url, |_| ())).unwrap();
        assert!(std::path::Path::new(&first.path).is_file());

        match before {
            Some(v) => std::env::set_var("XDG_CACHE_HOME", v),
            None => std::env::remove_var("XDG_CACHE_HOME"),
        }
        assert_eq!(
            upstream.join().unwrap(),
            ["200 OK", "304 Not Modified", "200 OK"]
        );
    }
}
