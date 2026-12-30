use std::collections::BTreeSet;
use std::time::Duration;

use anyhow::{bail, Result};
use clap::Subcommand;
use serde::Serialize;

use hoard_agent::detection::DetectionTrace;
use hoard_agent::library::PlaytimeGameInfo;
use hoard_agent::manifest::Os;
use hoard_agent::playtime::PlaytimeStore;
use hoard_agent::state::CliState;
use hoard_agent::{
    catalog, cloud_auth, detection, library, playtime_catalog, session, steam_saves,
};
use hoard_core::ipc::{CatalogInfo, Payload, Request, SteamSaves};

use crate::commands::link;
use crate::output;

/// What the self-hosted `/v1/games` hands out when not asked for a size.
const SEARCH_LIMIT: usize = 20;

/// A diagnosis replays detection for one game, deep places included.
const DIAGNOSE_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Knowing what is installed sweeps the disks, network shares included: 20 s at
/// most in the service. This only catches one that stopped answering.
const PLAYED_LIMIT: Duration = Duration::from_secs(2 * 60);

/// Comparing every name in the catalogue, the first time after loading it.
const ART_LIMIT: Duration = Duration::from_secs(30);

/// A 17 MB download and its conversion, on a slow line.
const CATALOG_REFRESH_LIMIT: Duration = Duration::from_secs(5 * 60);

/// The service's first question loads the catalogue; after that it is a lookup.
const STEAM_CLOUD_LIMIT: Duration = Duration::from_secs(60);

#[derive(Subcommand)]
pub enum GameCommand {
    /// List or search games in the catalog
    Search {
        /// Optional substring (display name or slug)
        query: Option<String>,
    },
    /// Show details for a single game
    Show { slug: String },
    /// Games whose cover and background can be picked for a name: what the
    /// app's "Covers and backgrounds" lists. Initials count (`gta` is Grand
    /// Theft Auto) and so do roman numerals (`6` finds `VI`); when no game
    /// has every word, the series comes back, marked `whole: false`.
    Art {
        /// The name to look for
        query: String,
    },
    /// Explain how detection looks for one game: every step, the folders it
    /// tried, and why it kept or dropped each. The answer to "why doesn't this
    /// game show up?". Reads only.
    Diagnose {
        /// Game slug (`hoard games search` finds it)
        slug: String,
    },
    /// The "Played, no backup" list: online games installed here that have no
    /// save to sync, whose hours Hoard counts for the playtime recap anyway.
    /// `--exclude` stops counting a game's hours, `--include` starts again.
    Played {
        /// Stop counting this game's hours. Repeatable.
        #[arg(long, value_name = "SLUG")]
        exclude: Vec<String>,
        /// Count this game's hours again. Repeatable.
        #[arg(long, value_name = "SLUG")]
        include: Vec<String>,
    },
    /// Take games out, like "Remove this game" in the app: they leave the
    /// Collection, detection skips them, and their hours and backups stop on
    /// this device. The cloud versions, the files on disk and the hours they
    /// already have stay. `hoard games unignore` brings one back.
    Ignore {
        /// Game slugs (`hoard saves`, `hoard scan` and `hoard games played` show them)
        #[arg(required = true, value_name = "SLUG")]
        slugs: Vec<String>,
    },
    /// Bring ignored games back: the next scan can find them and their hours
    /// count again. A save that was backed up here has to be tracked again.
    Unignore {
        /// Game slugs (`hoard games ignored` shows them)
        #[arg(required = true, value_name = "SLUG")]
        slugs: Vec<String>,
    },
    /// The games taken out on this device: Settings › Detection › Ignored
    /// games in the app. Reads only.
    Ignored,
    /// Which games Steam Cloud already syncs, by the catalog. With no slugs,
    /// the ones in the Library: the saves tracked here and the last scan's
    /// list. `--steam-cloud hide` on `hoard saves` and `hoard scan` leaves
    /// them out.
    SteamCloud {
        /// Game slugs to ask about instead of the Library's
        slugs: Vec<String>,
    },
    /// Which other cloud keeps one game's saves: whether the catalog says
    /// Steam Cloud syncs it, and the tracked folders where Steam left its
    /// `steam_autocloud.vdf` (it syncs them on this machine). What the game's
    /// page shows under "Game's cloud". Reads only, unless `--keep` is given.
    Cloud {
        /// Game slug
        slug: String,
        /// Who keeps its saves from now on: Steam and Hoard, Steam alone, or
        /// whatever `hoard config set steam.saves` says. Hoard's copies made so
        /// far stay
        #[arg(long, value_enum)]
        keep: Option<Keep>,
    },
    /// The game catalog in use: how many games it knows and when it was last
    /// updated. The sync service refreshes it once a day on its own.
    Catalog {
        /// Download the latest catalog now
        #[arg(long)]
        refresh: bool,
    },
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Keep {
    Default,
    Both,
    Steam,
}

impl Keep {
    fn choice(self) -> Option<SteamSaves> {
        match self {
            Self::Default => None,
            Self::Both => Some(SteamSaves::Both),
            Self::Steam => Some(SteamSaves::Steam),
        }
    }
}

pub async fn run(cmd: GameCommand) -> Result<()> {
    match cmd {
        GameCommand::Search { query } => search(query).await,
        GameCommand::Show { slug } => show(slug).await,
        GameCommand::Art { query } => art(query).await,
        GameCommand::Diagnose { slug } => diagnose(slug).await,
        GameCommand::Played { exclude, include } => played(exclude, include).await,
        GameCommand::Ignore { slugs } => ignore(slugs).await,
        GameCommand::Unignore { slugs } => unignore(slugs).await,
        GameCommand::Ignored => ignored(),
        GameCommand::SteamCloud { slugs } => steam_cloud(slugs).await,
        GameCommand::Cloud { slug, keep } => game_cloud(slug, keep).await,
        GameCommand::Catalog { refresh } => catalog_status(refresh).await,
    }
}

/// Cloud serves no catalogue: it answers from the local copy, which is the same
/// Ludusavi data a self-hosted server loads and needs no network.
async fn catalog_client() -> Result<Option<hoard_agent::api::ApiClient>> {
    if cloud_auth::load_session()?.is_some() {
        return Ok(None);
    }
    Ok(Some(link::resolve_session().await?.client))
}

async fn search(query: Option<String>) -> Result<()> {
    let games = match catalog_client().await? {
        Some(client) => client.list_games(query.as_deref()).await?,
        None => catalog::search(query.as_deref(), SEARCH_LIMIT),
    };
    if games.is_empty() {
        println!("(no games)");
        return Ok(());
    }
    println!("{:<28} {:<32} ENGINE", "SLUG", "NAME");
    for g in games {
        println!(
            "{:<28} {:<32} {}",
            // `as_str`: the id's own Display ignores the column width.
            g.slug.as_str(),
            g.display_name,
            g.engine.unwrap_or_default()
        );
    }
    Ok(())
}

async fn show(slug: String) -> Result<()> {
    let g = match catalog_client().await? {
        Some(client) => client.get_game(&slug).await?,
        None => catalog::game(&slug).ok_or_else(|| {
            output::err(
                "not_found",
                format!("no game {slug} in the catalog; `hoard games search` finds the slug"),
            )
        })?,
    };
    println!("slug:    {}", g.slug);
    println!("name:    {}", g.display_name);
    if let Some(e) = g.engine {
        println!("engine:  {}", e);
    }
    if let Some(p) = g.save_paths_json {
        println!("paths:   {}", p);
    }
    Ok(())
}

/// The service compares the names when it keeps the catalogue; an older one,
/// or none, and this reads the catalogue itself.
async fn art(query: String) -> Result<()> {
    let asked = match link::detecting("catalog").await {
        Some(mut client) => {
            let request = Request::ArtSearch {
                query: query.clone(),
            };
            match link::ask_within(&mut client, request, ART_LIMIT).await {
                Ok(Payload::ArtMatches { games }) => Some(games),
                _ => None,
            }
        }
        None => None,
    };
    let games = match asked {
        Some(games) => games,
        None => {
            tokio::task::spawn_blocking(move || {
                catalog::art_search(&query, catalog::ART_SEARCH_LIMIT)
            })
            .await?
        }
    };
    output::emit(&games, |games| {
        if games.is_empty() {
            println!("(no games)");
            return;
        }
        if games.iter().all(|g| !g.whole) {
            println!("(no game has every word: the series instead)");
        }
        println!("{:<10} NAME", "STEAM ID");
        for g in games {
            println!("{:<10} {}", g.steam_app_id, g.name);
        }
    })
}

// ---- diagnose

#[derive(Serialize)]
pub struct TraceOut {
    pub slug: String,
    pub steps: Vec<TraceStepOut>,
}

/// One step of the pipeline. `step` names it (`manual_override`,
/// `steam_appid`, `filesystem`, `proton_prefix`, `refine`, `correlation`…),
/// `template` is what it worked from, `expanded` what it produced before any
/// check, `kept` what survived and `dropped` the rest, each with its reason.
#[derive(Serialize)]
pub struct TraceStepOut {
    pub step: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    pub expanded: Vec<String>,
    pub kept: Vec<String>,
    pub dropped: Vec<DroppedOut>,
}

#[derive(Serialize)]
pub struct DroppedOut {
    pub path: String,
    pub reason: String,
}

async fn diagnose(slug: String) -> Result<()> {
    let slug = slug.trim().to_string();
    if slug.is_empty() {
        bail!("the slug is empty");
    }
    let trace: DetectionTrace = match link::detecting("diagnose").await {
        Some(mut client) => {
            let request = Request::DiagnoseDetection { slug: slug.clone() };
            match link::ask_within(&mut client, request, DIAGNOSE_LIMIT).await? {
                Payload::DetectionTrace { trace } => serde_json::from_value(trace)?,
                other => bail!("the service answered a {other:?} to a diagnosis"),
            }
        }
        None => {
            session::set_context_offline();
            let (state, _) = CliState::load_default()?;
            detection::diagnose(&slug, Os::current(), &state).await
        }
    };
    // A slug nobody has heard of is not a detection problem. Unless a folder was
    // set for it by hand: then it is a custom game and its trace says something.
    let unknown = trace.attempts.iter().any(|step| {
        step.dropped
            .iter()
            .any(|d| d.reason == detection::NOT_IN_CATALOG)
    });
    let nothing_found = trace
        .attempts
        .iter()
        .all(|step| step.expanded.is_empty() && step.kept.is_empty());
    if unknown && nothing_found {
        return Err(output::err(
            "not_found",
            format!("no game {slug} in the catalog; `hoard games search` finds the slug"),
        ));
    }
    let out = TraceOut {
        slug: trace.slug,
        steps: trace
            .attempts
            .into_iter()
            .map(|step| TraceStepOut {
                step: step.kind,
                template: step.template,
                expanded: step.expanded,
                kept: step.kept,
                dropped: step
                    .dropped
                    .into_iter()
                    .map(|d| DroppedOut {
                        path: d.path,
                        reason: d.reason,
                    })
                    .collect(),
            })
            .collect(),
    };
    output::emit(&out, |out| {
        println!("detection for {}", out.slug);
        for step in &out.steps {
            println!();
            match &step.template {
                Some(template) => println!("[{}] {template}", step.step),
                None => println!("[{}]", step.step),
            }
            if step.expanded.is_empty() && step.kept.is_empty() && step.dropped.is_empty() {
                println!("  (nothing)");
            }
            for path in &step.kept {
                println!("  kept     {path}");
            }
            for d in &step.dropped {
                println!("  dropped  {}  ({})", d.path, d.reason);
            }
            // What it produced and neither kept nor dropped: inputs a later step
            // works on, which is worth seeing when the last step comes up empty.
            for path in step
                .expanded
                .iter()
                .filter(|p| !step.kept.contains(*p) && !step.dropped.iter().any(|d| &d.path == *p))
            {
                println!("  tried    {path}");
            }
        }
    })
}

// ---- played

#[derive(Serialize)]
pub struct PlayedGame {
    pub slug: String,
    pub display_name: String,
    /// The user stopped counting its hours.
    pub excluded: bool,
}

#[derive(Serialize)]
pub struct PlayedOut {
    pub games: Vec<PlayedGame>,
}

async fn played(exclude: Vec<String>, include: Vec<String>) -> Result<()> {
    let mut games = played_games().await?;

    if !exclude.is_empty() || !include.is_empty() {
        let exclude: Vec<String> = exclude.iter().map(|s| s.trim().to_string()).collect();
        let include: Vec<String> = include.iter().map(|s| s.trim().to_string()).collect();
        // The list is every game this can apply to: an installed one, or an
        // excluded one no longer installed. Anything else is a typo, and storing
        // it would quietly exclude nothing.
        for slug in exclude.iter().chain(&include) {
            if !games.iter().any(|g| &g.slug == slug) {
                return Err(output::err(
                    "not_found",
                    format!("{slug} isn't among the played games; `hoard games played` lists them"),
                ));
            }
        }
        session::set_context_offline();
        let (mut state, path) = CliState::load_default()?;
        for slug in &exclude {
            state.exclude_playtime(slug.clone());
        }
        for slug in &include {
            state.include_playtime(slug);
        }
        state.save(&path)?;
        for g in &mut games {
            if exclude.contains(&g.slug) {
                g.excluded = true;
            } else if include.contains(&g.slug) {
                g.excluded = false;
            }
        }
        // The service seeds the hours-only slots from `state.json`: this drops
        // the excluded ones and picks the included ones up without a restart.
        let applied = link::notify_reload().await;
        if !output::json() {
            println!("saved ({applied})");
            println!();
        }
    }

    let out = PlayedOut {
        games: games
            .into_iter()
            .map(|g| PlayedGame {
                slug: g.slug,
                display_name: g.display_name,
                excluded: g.excluded,
            })
            .collect(),
    };
    output::emit(&out, |out| {
        if out.games.is_empty() {
            println!("no online games without a save are installed here");
            return;
        }
        println!("{:<32} {:<32} PLAYTIME", "SLUG", "NAME");
        for g in &out.games {
            println!(
                "{:<32} {:<32} {}",
                g.slug,
                g.display_name,
                if g.excluded { "not counted" } else { "counted" }
            );
        }
    })
}

/// Asked of the service when it runs detection, as the app does; worked out here
/// otherwise, or when it can't answer.
async fn played_games() -> Result<Vec<PlaytimeGameInfo>> {
    if let Some(mut client) = link::detecting("played").await {
        match link::ask_within(&mut client, Request::PlaytimeGames, PLAYED_LIMIT).await {
            Ok(Payload::PlaytimeGames { games }) => return Ok(serde_json::from_value(games)?),
            Ok(other) => tracing::warn!(?other, "unexpected answer to the playtime games"),
            Err(e) => tracing::info!(
                error = %format!("{e:#}"),
                "the service can't list the playtime games; working them out here"
            ),
        }
    }
    session::set_context_offline();
    tokio::task::spawn_blocking(library::playtime_games).await?
}

// ---- ignored games

#[derive(Serialize)]
pub struct IgnoredGame {
    pub slug: String,
    pub display_name: String,
}

#[derive(Serialize)]
pub struct IgnoredOut {
    pub games: Vec<IgnoredGame>,
}

#[derive(Serialize)]
pub struct IgnoreOut {
    /// The games asked about, once each.
    pub games: Vec<IgnoredGame>,
    pub action: &'static str,
    /// Ids of the saves no longer backed up here. Always empty for `unignore`.
    pub untracked: Vec<String>,
    /// Whether the service has it already.
    pub applied: String,
}

async fn ignore(slugs: Vec<String>) -> Result<()> {
    let slugs = each_once(slugs);
    let mut known = library_slugs().await?;
    known.extend(slugs_with_hours());
    // Ignoring a typo would answer Ok and leave the real game where it was.
    for slug in &slugs {
        if !known.contains(slug)
            && catalog::game(slug).is_none()
            && playtime_catalog::by_slug(slug).is_none()
        {
            return Err(output::err(
                "not_found",
                format!(
                    "no game {slug} here or in the catalog; `hoard games search` finds the slug"
                ),
            ));
        }
    }
    let mut untracked = Vec::new();
    for slug in &slugs {
        untracked.extend(library::ignore_slug(slug)?);
    }
    changed("ignore", slugs, untracked).await
}

async fn unignore(slugs: Vec<String>) -> Result<()> {
    let slugs = each_once(slugs);
    session::set_context_offline();
    let (state, _) = CliState::load_default()?;
    if let Some(slug) = slugs.iter().find(|s| !state.is_ignored(s)) {
        return Err(output::err(
            "not_found",
            format!("{slug} isn't ignored; `hoard games ignored` lists the ones that are"),
        ));
    }
    for slug in &slugs {
        library::unignore_slug(slug)?;
    }
    changed("unignore", slugs, Vec::new()).await
}

fn ignored() -> Result<()> {
    session::set_context_offline();
    let (state, _) = CliState::load_default()?;
    let slugs: BTreeSet<String> = state.ignored_slugs.into_iter().collect();
    let out = IgnoredOut {
        games: slugs.into_iter().map(named).collect(),
    };
    output::emit(&out, |out| {
        if out.games.is_empty() {
            println!("no games are ignored on this device");
            return;
        }
        println!("{:<32} NAME", "SLUG");
        for g in &out.games {
            println!("{:<32} {}", g.slug, g.display_name);
        }
    })
}

/// Tells the service, which reads the watched saves and the uncounted games from
/// `state.json`, and answers.
async fn changed(action: &'static str, slugs: Vec<String>, untracked: Vec<String>) -> Result<()> {
    let out = IgnoreOut {
        games: slugs.into_iter().map(named).collect(),
        action,
        untracked,
        applied: link::notify_reload().await.to_string(),
    };
    output::emit(&out, |out| {
        let verb = if out.action == "ignore" {
            "ignoring"
        } else {
            "no longer ignoring"
        };
        for g in &out.games {
            println!("{verb} {} ({})", g.display_name, g.slug);
        }
        if !out.untracked.is_empty() {
            println!(
                "{} save(s) no longer backed up here. The cloud copies are untouched.",
                out.untracked.len()
            );
        }
        println!("{}", out.applied);
    })
}

fn named(slug: String) -> IgnoredGame {
    IgnoredGame {
        display_name: library::display_name_for_slug(&slug),
        slug,
    }
}

/// Trimmed and without repeats, in the order given.
fn each_once(slugs: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    slugs
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

/// A game with hours shows in the Collection even when nothing else knows it.
fn slugs_with_hours() -> Vec<String> {
    PlaytimeStore::default_path()
        .map(|path| PlaytimeStore::load(&path).summary().by_game)
        .unwrap_or_default()
        .into_keys()
        .collect()
}

// ---- steam cloud

#[derive(Serialize)]
pub struct SteamCloudOut {
    /// How many games were asked about.
    pub asked: usize,
    /// The ones Steam Cloud syncs, sorted.
    pub steam_cloud: Vec<String>,
}

async fn steam_cloud(slugs: Vec<String>) -> Result<()> {
    let slugs = if slugs.is_empty() {
        library_slugs().await?.into_iter().collect()
    } else {
        slugs
    };
    let asked = slugs.len();
    let out = SteamCloudOut {
        asked,
        steam_cloud: steam_cloud_games(slugs).await?.into_iter().collect(),
    };
    output::emit(&out, |out| {
        for slug in &out.steam_cloud {
            println!("{slug}");
        }
        println!(
            "\n{} of {} game(s) also sync through Steam Cloud",
            out.steam_cloud.len(),
            out.asked
        );
    })
}

/// The Library as this machine knows it without the network: what it tracks and
/// what the last scan found, each slug once.
async fn library_slugs() -> Result<BTreeSet<String>> {
    session::set_context_offline();
    tokio::task::spawn_blocking(|| -> Result<BTreeSet<String>> {
        let (state, _) = CliState::load_default()?;
        let mut slugs: BTreeSet<String> =
            state.saves.values().map(|s| s.game_slug.clone()).collect();
        if let Some(cached) = library::load_detection_from_disk() {
            slugs.extend(cached.report.games.into_iter().map(|g| g.slug));
        }
        Ok(slugs)
    })
    .await?
}

/// Which of `slugs` Steam Cloud syncs. Asked of the service when it keeps the
/// catalogue, which has it loaded already; worked out here otherwise, or when
/// it can't answer.
pub async fn steam_cloud_games(slugs: Vec<String>) -> Result<BTreeSet<String>> {
    if slugs.is_empty() {
        return Ok(BTreeSet::new());
    }
    if let Some(mut client) = link::detecting("steam-cloud").await {
        let request = Request::SteamCloudGames {
            slugs: slugs.clone(),
        };
        match link::ask_within(&mut client, request, STEAM_CLOUD_LIMIT).await {
            Ok(Payload::SteamCloudGames { slugs }) => return Ok(slugs.into_iter().collect()),
            Ok(other) => tracing::warn!(?other, "unexpected answer about Steam Cloud"),
            Err(e) => tracing::info!(
                error = %format!("{e:#}"),
                "the service can't say which games have Steam Cloud; asking the catalog here"
            ),
        }
    }
    let found = tokio::task::spawn_blocking(move || catalog::steam_cloud_slugs(&slugs)).await?;
    Ok(found.into_iter().collect())
}

async fn game_cloud(slug: String, keep: Option<Keep>) -> Result<()> {
    if let Some(keep) = keep {
        session::set_context_offline();
        let slug = slug.clone();
        tokio::task::spawn_blocking(move || steam_saves::choose(&slug, keep.choice())).await??;
        let applied = link::notify_reload().await;
        eprintln!("saved ({applied})");
    }
    let mut cloud = None;
    if let Some(mut client) = link::detecting("game-cloud").await {
        let request = Request::GameCloud { slug: slug.clone() };
        match link::ask_within(&mut client, request, STEAM_CLOUD_LIMIT).await {
            Ok(Payload::GameCloud(found)) => cloud = Some(found),
            Ok(other) => tracing::warn!(?other, "unexpected answer about the game's cloud"),
            Err(e) => tracing::info!(
                error = %format!("{e:#}"),
                "the service can't say which cloud keeps this game; looking here"
            ),
        }
    }
    let cloud = match cloud {
        Some(cloud) => cloud,
        None => {
            session::set_context_offline();
            tokio::task::spawn_blocking(move || catalog::game_cloud(&slug)).await?
        }
    };
    output::emit(&cloud, |cloud| {
        if !cloud.steam && cloud.steam_seen.is_empty() {
            println!("No other cloud keeps this game's saves, as far as Hoard can tell");
            return;
        }
        if cloud.steam {
            println!("The catalog says Steam Cloud syncs it");
        }
        for folder in &cloud.steam_seen {
            println!("Steam Cloud syncs {folder}");
        }
        if !cloud.steam_copied {
            println!("Steam's record shows no file of it in the cloud yet");
        }
        println!(
            "Kept by: {}",
            match cloud.choice {
                Some(SteamSaves::Both) => "Steam and Hoard, chosen for this game",
                Some(SteamSaves::Steam) => "Steam alone, chosen for this game",
                None => "the default (`hoard config show`, steam.saves)",
            }
        );
    })
}

// ---- catalog

#[derive(Serialize)]
pub struct CatalogOut {
    pub games: u64,
    /// A downloaded copy is in use, not the one this build shipped with.
    pub downloaded: bool,
    /// RFC 3339; absent when it was never refreshed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// This invocation downloaded it.
    pub refreshed: bool,
}

async fn catalog_status(refresh: bool) -> Result<()> {
    let info = match link::detecting("catalog").await {
        Some(mut client) => {
            let request = if refresh {
                eprintln!("downloading the catalog in the Hoard service…");
                Request::CatalogRefresh
            } else {
                Request::CatalogStatus
            };
            match link::ask_within(&mut client, request, CATALOG_REFRESH_LIMIT).await? {
                Payload::Catalog(info) => info,
                other => bail!("the service answered a {other:?} about the catalog"),
            }
        }
        None if refresh => {
            let update = catalog::refresh(|stage| eprintln!("{stage}…")).await?;
            CatalogInfo {
                games: update.games as u64,
                has_runtime_override: true,
                updated_at: Some(update.updated_at),
                size_bytes: Some(update.size_bytes),
            }
        }
        None => {
            let status = tokio::task::spawn_blocking(catalog::status).await?;
            CatalogInfo {
                games: status.games as u64,
                has_runtime_override: status.has_runtime_override,
                updated_at: status.updated_at,
                size_bytes: None,
            }
        }
    };
    let out = CatalogOut {
        games: info.games,
        downloaded: info.has_runtime_override,
        updated_at: info.updated_at.and_then(rfc3339),
        refreshed: refresh,
    };
    output::emit(&out, |out| {
        let source = if out.downloaded {
            "downloaded"
        } else {
            "shipped with this build"
        };
        match out.updated_at.as_deref() {
            Some(when) => println!("{} games · {source} · updated {when}", out.games),
            None => println!("{} games · {source} · never refreshed", out.games),
        }
    })
}

fn rfc3339(unix: u64) -> Option<String> {
    let at = time::OffsetDateTime::from_unix_timestamp(unix as i64).ok()?;
    at.format(&time::format_description::well_known::Rfc3339)
        .ok()
}
