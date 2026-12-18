//! The game catalogue (Ludusavi) as the app keeps it: refreshed from upstream
//! into the user's cache, with a small sidecar that says when.
//!
//! The service refreshes it (ADR 0021, Slice 8), so the window never loads it. A
//! desktop that meets an older service still refreshes on its own, through these
//! same functions.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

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
/// that wants to say which.
///
/// The process that runs this keeps using the catalogue it loaded: the new one is
/// picked up by the next start, because swapping it under a running sweep would
/// make one report out of two catalogues.
pub async fn refresh(stage: impl Fn(&'static str)) -> anyhow::Result<CatalogUpdate> {
    let url = hoard_manifest::ludusavi::DEFAULT_UPSTREAM_URL;
    stage("downloading");
    tracing::info!(url, "fetching Ludusavi manifest");
    // The YAML is ~17 MB and GitHub raw is usually quick; the ceiling is for a
    // stream that stalls, which would otherwise hold the refresh for ever.
    let client = reqwest::Client::builder()
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()?;
    let yaml = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    tracing::info!(bytes = yaml.len(), "manifest downloaded");

    stage("parsing");
    let games =
        tokio::task::spawn_blocking(move || hoard_manifest::ludusavi::save_runtime_override(&yaml))
            .await??;

    stage("saving");
    let path = hoard_manifest::ludusavi::runtime_override_path()
        .ok_or_else(|| anyhow::anyhow!("no cache dir on this system"))?;
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let updated_at = now_secs();
    if let Some(mp) = meta_path() {
        let meta = Meta {
            version: 1,
            updated_at,
            games,
        };
        // Best effort: without it Settings says "unknown" instead of a date, and the
        // next check refreshes again, which is the safe side to err on.
        if let Ok(json) = serde_json::to_vec(&meta) {
            let _ = std::fs::write(&mp, json);
        }
    }
    stage("done");
    Ok(CatalogUpdate {
        games,
        updated_at,
        size_bytes,
        path: path.display().to_string(),
    })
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

/// The catalogue says Steam Cloud already syncs this game. A slug it does not
/// know (a folder picked by hand, an emulator) is `false`.
pub fn steam_cloud(slug: &str) -> bool {
    hoard_manifest::ludusavi::find_by_slug(slug).is_some_and(|e| e.cloud_steam)
}

/// The slugs among `slugs` that [`steam_cloud`] says yes to, once each and
/// sorted. The Library asks for all its games in one go: only a detected game
/// carries the flag, and tracked, cloud-only and played ones would otherwise
/// cost a question each.
pub fn steam_cloud_slugs<S: AsRef<str>>(slugs: &[S]) -> Vec<String> {
    slugs
        .iter()
        .map(AsRef::as_ref)
        .filter(|slug| steam_cloud(slug))
        .map(str::to_owned)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// What Steam leaves at the root of every folder its Auto-Cloud syncs.
const STEAM_AUTOCLOUD_MARK: &str = "steam_autocloud.vdf";

/// Which other cloud keeps this game's saves, for its page: the catalogue's word
/// and, stronger, the tracked folders where Steam left its mark.
pub fn game_cloud(slug: &str) -> hoard_core::ipc::GameCloud {
    let folders: Vec<PathBuf> = crate::state::CliState::load_default()
        .map(|(state, _)| {
            state
                .saves
                .values()
                .filter(|s| s.game_slug == slug)
                .map(|s| s.local_path.clone())
                .collect()
        })
        .unwrap_or_default();
    hoard_core::ipc::GameCloud {
        steam: steam_cloud(slug),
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
/// It only narrows a list. The flag is the catalogue's word and can be wrong for
/// one game (Steam Cloud switched off for it, an entry out of date), so nothing
/// that tracks, backs up or restores reads it.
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
    hits.sort_by(|a, b| a.slug.cmp(&b.slug));
    hits.into_iter().filter_map(as_game).take(limit).collect()
}

/// One catalogue entry by slug, shaped like `/v1/games/{slug}`.
pub fn game(slug: &str) -> Option<hoard_core::wire::Game> {
    hoard_manifest::ludusavi::find_by_slug(slug).and_then(as_game)
}

fn as_game(e: &hoard_manifest::ludusavi::LudusaviEntry) -> Option<hoard_core::wire::Game> {
    Some(hoard_core::wire::Game {
        slug: hoard_core::ids::GameSlug::parse(&e.slug).ok()?,
        display_name: e.display_name.clone(),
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
    }
}

#[cfg(test)]
mod tests {
    use super::{steam_autocloud_folders, SteamCloudFilter, STEAM_AUTOCLOUD_MARK};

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
}
