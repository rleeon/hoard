//! Library and tracking logic shared by desktop and CLI. The business lives here:
//! mutating `CliState`, talking to the server, building the list, all returning
//! data. Each frontend only draws the result and does its own follow-up (attaching
//! or detaching from the live agent on the desktop, restarting the daemon on the
//! CLI).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use hoard_core::kernel::slots;
use hoard_manifest::ludusavi;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::agent::{dir_size_bytes, WatchedSave};
use crate::anyps5;
use crate::api::ApiClient;
use crate::config::CliConfig;
use crate::detection::{verdict, Confidence, DetectedGame, DetectionReport};
use crate::filegroup::{self, FileGroup};
use crate::junkdirs;
use crate::level::{self, Home, WrongLevel};
use crate::manifest::Os;
use crate::presets::{self, SavePolicy};
use crate::state::{CliState, SaveState};
use crate::{launchers, playtime_catalog, steam};

// ---- tipos de wire compartidos ---------------------------------------------

/// One row of the "tracked games" list. The same wire shape for the desktop
/// (Tauri) and the CLI (printing).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedSave {
    pub save_id: String,
    pub game_slug: String,
    pub label: String,
    /// What the user calls this folder, carried in the label next to the
    /// number. `None` = never named; the UI shows just the number.
    #[serde(default)]
    pub name: Option<String>,
    /// Which slot of the title this folder is, derived from `label`
    /// ([`slots::slot_of`]). `None` = one of the older free-form labels, which
    /// renders with its text as-is.
    ///
    /// Computed here rather than in the frontend so the equivalences (`"main"`
    /// and `"default"` are slot 1) have a single owner; the CLI and the desktop
    /// render the same list.
    #[serde(default)]
    pub slot: Option<u32>,
    pub local_path: String,
    /// The server's head: the latest version that exists in the cloud, or on the
    /// self-hosted server, wherever it came from, which is usually another machine.
    ///
    /// It used to be called `last_version_num`, a name that invited reading it as
    /// "the version I have". The panel labelled it "Saved (v138)" with this machine
    /// anchored at v120 and the poller dead (ADR 0021 D.10): in a save tool that
    /// invites playing on top believing you are up to date, and that session would
    /// upload as v139 and walk the cloud's head backwards. The pair with
    /// [`Self::local_version_num`] is what stops them being confused again.
    pub cloud_version_num: Option<i64>,
    /// The version *this machine* is synced to (the local `CliState`'s
    /// `SaveState::last_version_num` cursor, which is what the kernel uses as
    /// `known_version`). `None` means this machine never uploaded or downloaded this
    /// save: it exists in the cloud but not here.
    #[serde(default)]
    pub local_version_num: Option<i64>,
    pub last_backup_at: Option<String>,
    #[serde(default)]
    pub paused: bool,
    /// See [`crate::state::SaveState::left_to_steam`].
    #[serde(default)]
    pub left_to_steam: bool,
    #[serde(default)]
    pub total_size_bytes: i64,
    /// `true` when the save exists on the server but this machine has no `CliState`
    /// row (a reinstall, a new PC, deleted state). The frontend marks it "no local
    /// state".
    #[serde(default)]
    pub orphan: bool,
    /// Bytes the save occupies ON THIS machine (its local folder's size). `None`
    /// for orphans and freshly created rows.
    #[serde(default)]
    pub local_size_bytes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// The user's yes to this game's config being written on a restore. See
    /// [`crate::state::SaveState::allow_device_local`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_device_local: Option<bool>,
    /// See [`crate::state::SaveState::backup_on_close`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_on_close: Option<bool>,
}

/// Args para [`add_to_tracking`].
#[derive(Debug, Clone, Deserialize)]
pub struct AddGameArgs {
    pub game_slug: String,
    pub label: Option<String>,
    /// Which slot of the title this folder goes in (see
    /// [`hoard_core::kernel::slots`]). Wins over `label`, which is derived from
    /// it.
    ///
    /// `None` = slot 1, the saved games. That is what an ordinary add means, and
    /// what the code did before slots existed.
    #[serde(default)]
    pub slot: Option<u32>,
    pub local_path: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub steam_app_id: Option<i64>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub processes: Option<Vec<String>>,
    /// This save's processes are shared with other tracked saves, so seeing them
    /// run does not say THIS one is being played. Set by adding an emulated console
    /// split per game. See [`crate::state::SaveState::shared_processes`].
    #[serde(default)]
    pub shared_processes: bool,
    /// What the user calls this folder ("Mods", "Ironman"). Goes into the label
    /// next to the number; `None` leaves the slot unnamed. See
    /// [`hoard_core::kernel::slots`].
    #[serde(default)]
    pub name: Option<String>,
    /// The user has already agreed to **move** this slot to another folder.
    /// Without it, finding the slot held by a different folder is an error (see
    /// [`occupied_slot`]) instead of a silent overwrite.
    #[serde(default)]
    pub repoint: bool,
}

/// Args para [`adopt`].
#[derive(Debug, Clone, Deserialize)]
pub struct AdoptArgs {
    pub save_id: String,
    pub game_slug: String,
    pub label: String,
    pub local_path: String,
}

/// The result of adding or adopting: the row to draw, and the `WatchedSave` the
/// frontend should attach to the live agent (or ignore when none is running).
pub struct TrackOutcome {
    pub tracked: TrackedSave,
    pub watched: WatchedSave,
}

// ---- the on-disk detection cache (shared)

/// A detection snapshot persisted next to `state.json` so the library can be drawn
/// instantly from cold without re-scanning.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedDetection {
    pub report: DetectionReport,
    #[serde(with = "time::serde::rfc3339")]
    pub scanned_at: OffsetDateTime,
}

/// Path of the detection cache (the same directory as `state.json`).
pub fn detection_cache_path() -> Result<PathBuf> {
    Ok(CliConfig::state_dir()?.join("detection.json"))
}

/// Loads the on-disk cache. `None` when it is missing, corrupt or unreadable (it
/// degrades to a cold start rather than crashing).
pub fn load_detection_from_disk() -> Option<CachedDetection> {
    let path = match detection_cache_path() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "couldn't resolve detection cache path");
            return None;
        }
    };
    if !path.exists() {
        return None;
    }
    match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<CachedDetection>(&text) {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "detection cache malformed; ignoring");
                None
            }
        },
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "couldn't read detection cache");
            None
        }
    }
}

/// Writes the cache atomically: serialise, then tmp, then `fs::rename`.
pub fn save_detection_to_disk_atomic(cached: &CachedDetection) -> Result<()> {
    let path = detection_cache_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(cached)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

// ---- what local detection knows about one slug

/// A save path detection found on THIS machine, with that particular path's
/// confidence rather than the game's rolled-up one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedPath {
    pub path: PathBuf,
    pub confidence: Confidence,
}

/// What local detection knows about a slug, so a cloud save can be linked to this
/// machine without making the user hunt for the folder by hand.
///
/// `scanned_at` is `None` when there is no detection cache. Telling that apart from
/// an empty `paths` is what lets the frontend offer a scan instead of claiming
/// "there is nothing": a user who never turned Automatic Mode on arrives here with
/// a cold cache, and a bare empty list would be a lie.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDetection {
    pub game_slug: String,
    /// Candidatas ordenadas strongest-first (mismo orden que `found_paths`).
    pub paths: Vec<DetectedPath>,
    /// The *other* games detected here, for linking by game when the cloud's slug
    /// matches none locally. See [`link_candidates`].
    #[serde(default)]
    pub candidates: Vec<LinkCandidate>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub scanned_at: Option<OffsetDateTime>,
}

/// A game detected on THIS machine, offered as a link target.
///
/// Matching by exact slug ([`detected_paths_in`]) breaks the moment two machines
/// name the game differently (the same copy installed by different routes, a Steam
/// one against a standalone), and then the user was left with the folder picker as
/// their only way out: hunting by hand for a path Hoard already knows. These are
/// the candidates for saying "it is this game" rather than "it is this folder".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkCandidate {
    pub game_slug: String,
    pub display_name: String,
    /// The game's save paths, strongest first. Never empty: a game with no folder
    /// to offer is not a candidate.
    pub paths: Vec<DetectedPath>,
    /// The likeness between the local game's name and the slug coming from the
    /// cloud: `2` the same normalised name, `1` one contains the other, `0` nothing.
    /// It orders the list and lets the frontend highlight what is almost certainly
    /// the same game.
    pub affinity: u8,
}

impl LocalDetection {
    /// The path to link when detection is unambiguous: exactly one candidate. With
    /// two or more the user has to choose, and with none there is nothing to offer.
    pub fn unambiguous(&self) -> Option<&DetectedPath> {
        match self.paths.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }
}

/// The save paths detected for `game_slug` inside an already-computed report.
///
/// Save paths only: `found_paths` never contains the install directory (that is
/// `install_dir`, and backing up the game's binary would be a bug).
pub fn detected_paths_in(report: &DetectionReport, game_slug: &str) -> Vec<DetectedPath> {
    let Some(game) = report.games.iter().find(|g| g.slug == game_slug) else {
        return Vec::new();
    };
    game.found_paths
        .iter()
        .enumerate()
        .map(|(i, path)| DetectedPath {
            path: path.clone(),
            // `path_confidences` is `default`, and a cache written by an older
            // build arrives with it empty. Falling back to the game's confidence
            // keeps the path rather than losing it over a missing field.
            confidence: game
                .path_confidences
                .get(i)
                .copied()
                .unwrap_or(game.confidence),
        })
        .collect()
}

/// Normalises a name or a slug to lowercase alphanumerics only, which is the only
/// thing comparable between "R.E.P.O.", "repo" and "R E P O".
fn normalized_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The likeness between the cloud's slug and a local game. See
/// [`LinkCandidate::affinity`].
///
/// It is checked against the display name *and* the slug: the same game can arrive
/// as `raccoin` from one machine and `Raccoin` or `rac-coin` from another, and all
/// three normalise the same. Containment demands four characters so a short name
/// does not declare itself related to half the library ("Ori" inside "Origin",
/// "GTA" inside anything with those letters in a row).
fn name_affinity(cloud_slug: &str, game: &DetectedGame) -> u8 {
    let cloud = normalized_name(cloud_slug);
    if cloud.is_empty() {
        return 0;
    }
    let mut best = 0;
    for local in [
        normalized_name(&game.display_name),
        normalized_name(&game.slug),
    ] {
        if local.is_empty() {
            continue;
        }
        let score = if local == cloud {
            2
        } else if cloud.len() >= 4
            && local.len() >= 4
            && (local.contains(&cloud) || cloud.contains(&local))
        {
            1
        } else {
            0
        };
        best = best.max(score);
    }
    best
}

/// The games detected here that the cloud-resident `game_slug` save can be attached
/// to, best likeness first.
///
/// Three groups are left out, for different reasons:
///
/// * `game_slug` itself, which already travels in [`LocalDetection::paths`] and
///   would come out duplicated.
/// * Games with no save path found: there is no folder to link, only a name.
/// * Ones pointing at a folder already tracked by another save. Linking there would
///   put two different saves backing up the same folder, which is exactly what the
///   automatic scan avoids with `paths_overlap`; offering it in a dropdown would not
///   make it any less broken.
pub fn link_candidates(
    report: &DetectionReport,
    game_slug: &str,
    tracked_paths: &[PathBuf],
) -> Vec<LinkCandidate> {
    let mut out: Vec<LinkCandidate> = report
        .games
        .iter()
        .filter(|g| g.slug != game_slug && !g.found_paths.is_empty())
        .filter(|g| {
            !tracked_paths
                .iter()
                .any(|t| crate::detection::paths_overlap(&g.found_paths[0], t))
        })
        .map(|g| LinkCandidate {
            game_slug: g.slug.clone(),
            display_name: g.display_name.clone(),
            paths: detected_paths_in(report, &g.slug),
            affinity: name_affinity(game_slug, g),
        })
        .collect();
    // Likeness first (what the user came looking for), and the rest by name: a long
    // list is scanned with the eye, not with the scrollbar.
    out.sort_by(|a, b| {
        b.affinity.cmp(&a.affinity).then_with(|| {
            a.display_name
                .to_lowercase()
                .cmp(&b.display_name.to_lowercase())
        })
    });
    out
}

/// What local detection knows about `game_slug` according to an already-loaded
/// cache. `cached` is `None` when nobody has scanned on this machine yet.
///
/// The desktop passes its in-memory cache (`AppState`) and the CLI the disk one
/// ([`load_detection_from_disk`]); the rule for what counts as a candidate lives
/// here, once.
///
/// `tracked_paths` are the folders this machine already tracks, so a folder that
/// already has an owner is not offered as a target ([`link_candidates`]).
pub fn local_detection(
    cached: Option<&CachedDetection>,
    game_slug: &str,
    tracked_paths: &[PathBuf],
) -> LocalDetection {
    LocalDetection {
        game_slug: game_slug.to_string(),
        paths: cached
            .map(|c| detected_paths_in(&c.report, game_slug))
            .unwrap_or_default(),
        candidates: cached
            .map(|c| link_candidates(&c.report, game_slug, tracked_paths))
            .unwrap_or_default(),
        scanned_at: cached.map(|c| c.scanned_at),
    }
}

// ---- hydrate (UNIFICADO: antes duplicado desktop/daemon) --------------------

/// A loose match between a Steam game's name ("Stardew Valley") and a Hoard slug
/// ("stardew-valley").
pub fn name_matches(steam_name: &str, slug: &str) -> bool {
    let a: String = steam_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let b: String = slug.chars().filter(|c| c.is_alphanumeric()).collect();
    !a.is_empty() && a == b
}

/// The process names that mark "playing" for this slug.
///
/// The main source is the manifest's `launch:` block, which carries the executable
/// for about 18k games. This used to return only the built-in catalogue, two
/// entries, and everything else depended on matching slug tokens or on a
/// correlation that is worth zero from cold; now a catalogue game's first session
/// fires "it started" without ever having been seen.
///
/// Only unambiguous executables are accepted: `hoard_manifest` keeps out of the
/// index the names several games claim (`game.exe`, `launcher.exe`, `nw.exe`,
/// `dosbox.exe`), and here the name is also required to resolve back to THIS slug.
/// Without that filter, any old `game.exe` would put a random game into "playing",
/// accruing hours.
///
/// The built-in catalogue still has the last word (Minecraft through TLauncher is
/// not in the manifest): it is always added, without duplicating.
pub fn resolve_processes(game_slug: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(entry) = ludusavi::find_by_slug(game_slug) {
        for exe in entry.launch_exes {
            let unambiguous = ludusavi::find_by_exe(exe).is_some_and(|e| e.slug == game_slug);
            if unambiguous && !out.iter().any(|p| p.eq_ignore_ascii_case(exe)) {
                out.push(exe.to_string());
            }
        }
    }
    for p in presets::builtin_processes_for(game_slug) {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(p)) {
            out.push((*p).to_string());
        }
    }
    out
}

// ---- folders the user discarded

/// Discards a folder: detection stops offering it, and everything under it.
/// Idempotent.
///
/// It is the answer to the problem ignoring-by-slug does not solve: a phase-4
/// find's name is set by correlation and changes between scans, so the same folder
/// comes back under a new slug over and over. The path does not change.
pub fn exclude_path(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        anyhow::bail!("Path can't be empty.");
    }
    let (mut state, file) = CliState::load_default()?;
    state.add_excluded_path(path.to_path_buf());
    state.save(&file)?;
    tracing::info!(path = %path.display(), "detection: folder excluded by the user");
    Ok(())
}

/// Deja de descartar exactamente esta carpeta. Mirror de [`exclude_path`].
pub fn unexclude_path(path: &Path) -> Result<()> {
    let (mut state, file) = CliState::load_default()?;
    state.remove_excluded_path(path);
    state.save(&file)?;
    Ok(())
}

/// The folders discarded on this machine, for drawing in Settings.
pub fn list_excluded_paths() -> Result<Vec<PathBuf>> {
    Ok(CliState::load_default()?.0.excluded_paths)
}

/// Removes from the report the paths the user discarded, and with them the games
/// left with none.
///
/// The subtlety that matters: a game with no paths *from the start* is NOT touched.
/// That row is deliberate, meaning "I saw the game on disk but do not know where it
/// saves", and it is the one that draws the amber alert so the user can pick a
/// folder. Deleting it would take away their only way to fix it. Only the game the
/// exclusion left with NONE of the paths it had disappears.
pub fn apply_excluded_paths(report: &mut DetectionReport, state: &CliState) {
    if state.excluded_paths.is_empty() {
        return;
    }
    report.games.retain_mut(|g| {
        let had = g.found_paths.len();
        g.found_paths.retain(|p| !state.is_path_excluded(p));
        g.path_confidences.truncate(g.found_paths.len());
        // It had paths and none survived, so out it goes. It never had any, so it
        // stays.
        had == 0 || !g.found_paths.is_empty()
    });
}

/// A synthetic `save_id` for a playtime-only slot. The prefix avoids collisions.
fn playtime_save_id(slug: &str) -> String {
    format!("playtime:{slug}")
}

/// Installed games (from any launcher) that match the playtime catalogue by slug,
/// through the install dir. The first slug match wins.
fn installed_catalog_games(os: Os) -> Vec<(&'static str, Option<PathBuf>)> {
    let mut sources: Vec<(String, PathBuf)> = Vec::new();
    for app in steam::list_installed_steam_games(os).unwrap_or_default() {
        sources.push((app.name, app.install_dir));
    }
    for app in launchers::list_installed_epic_games(os) {
        sources.push((app.name, app.install_dir));
    }
    for app in launchers::list_installed_gog_games(os) {
        sources.push((app.name, app.install_dir));
    }
    for app in launchers::list_installed_msstore_games(os) {
        sources.push((app.name, app.install_dir));
    }
    let mut out: Vec<(&'static str, Option<PathBuf>)> = Vec::new();
    let mut seen: HashSet<&'static str> = HashSet::new();
    for (name, dir) in sources {
        if let Some(g) = playtime_catalog::game_for_store_name(&name) {
            if seen.insert(g.slug) {
                out.push((g.slug, Some(dir)));
            }
        }
    }
    out
}

/// A `track_only` slot for a playtime-catalogue slug.
fn playtime_watched_save(slug: &str, install_dir: Option<PathBuf>) -> WatchedSave {
    let game = playtime_catalog::by_slug(slug);
    let display_name = game
        .map(|g| g.display_name.to_string())
        .unwrap_or_else(|| slug.to_string());
    let processes = game
        .map(|g| g.processes.iter().map(|p| p.to_string()).collect())
        .unwrap_or_default();
    WatchedSave {
        save_id: playtime_save_id(slug),
        game_slug: slug.to_string(),
        display_name,
        label: "playtime".to_string(),
        allow_device_local: None,
        local_path: PathBuf::new(),
        steam_install_dir: install_dir,
        processes,
        // A hours-only slot shares its process with nobody: its list comes from the
        // playtime catalogue, which is one game per entry.
        shared_processes: false,
        policy: SavePolicy::default(),
        known_version: None,
        set_hash: None,
        track_only: true,
    }
}

/// One row of the "Played, no backup" list. `excluded` is the user's explicit
/// opt-out from playtime tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaytimeGameInfo {
    pub slug: String,
    pub display_name: String,
    pub excluded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
}

/// Candidate entry gathered before merging and removing tracked saves.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaytimeCandidate {
    slug: String,
    display_name: String,
    steam_app_id: Option<u64>,
}

fn catalog_steam_id(slug: &str) -> Option<u64> {
    hoard_manifest::ludusavi::find_by_slug(slug)
        .and_then(|e| e.steam_app_id)
        .or_else(|| hoard_manifest::ludusavi::find_title_by_slug(slug).and_then(|t| t.steam_app_id))
}

fn prettify_slug(slug: &str) -> String {
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn resolve_playtime_meta(slug: &str) -> (String, Option<u64>) {
    if let Some(g) = playtime_catalog::by_slug(slug) {
        return (g.display_name.to_string(), catalog_steam_id(slug));
    }
    if let Some(e) = hoard_manifest::ludusavi::find_by_slug(slug) {
        return (e.display_name.to_string(), e.steam_app_id);
    }
    if let Some(t) = hoard_manifest::ludusavi::find_title_by_slug(slug) {
        return (t.display_name.to_string(), t.steam_app_id);
    }
    (prettify_slug(slug), None)
}

fn installed_playtime_candidates(os: Os) -> Vec<PlaytimeCandidate> {
    let mut sources: Vec<(String, Option<u64>)> = Vec::new();
    for app in steam::list_installed_steam_games(os).unwrap_or_default() {
        sources.push((app.name, Some(app.app_id)));
    }
    for app in launchers::list_installed_epic_games(os) {
        sources.push((app.name, None));
    }
    for app in launchers::list_installed_gog_games(os) {
        sources.push((app.name, None));
    }
    for app in launchers::list_installed_msstore_games(os) {
        sources.push((app.name, None));
    }
    let mut out = Vec::new();
    for (name, steam_id) in sources {
        if let Some(g) = playtime_catalog::game_for_store_name(&name) {
            out.push(PlaytimeCandidate {
                slug: g.slug.to_string(),
                display_name: g.display_name.to_string(),
                steam_app_id: steam_id.or_else(|| catalog_steam_id(g.slug)),
            });
            continue;
        }
        if let Some(id) = steam_id {
            // Skip runtimes and redistributables by requiring a match in the
            // game catalog or the title-only index.
            if let Some(e) = hoard_manifest::ludusavi::find_by_steam_app_id(id) {
                out.push(PlaytimeCandidate {
                    slug: e.slug.to_string(),
                    display_name: e.display_name.to_string(),
                    steam_app_id: Some(id),
                });
            } else if let Some(title) = hoard_manifest::ludusavi::title_for_app_id(id) {
                out.push(PlaytimeCandidate {
                    slug: hoard_manifest::ludusavi::slugify(title),
                    display_name: title.to_string(),
                    steam_app_id: Some(id),
                });
            }
            continue;
        }
        let slug = hoard_manifest::ludusavi::slugify(&name);
        if let Some(e) = hoard_manifest::ludusavi::find_by_slug(&slug) {
            out.push(PlaytimeCandidate {
                slug: e.slug.to_string(),
                display_name: e.display_name.to_string(),
                steam_app_id: e.steam_app_id,
            });
        } else if let Some(title) = hoard_manifest::ludusavi::title_for_canon_name(&name) {
            let s = hoard_manifest::ludusavi::slugify(title);
            let app_id = catalog_steam_id(&s);
            out.push(PlaytimeCandidate {
                slug: s,
                display_name: title.to_string(),
                steam_app_id: app_id,
            });
        } else if let Some(t) = hoard_manifest::ludusavi::find_title_by_slug(&slug) {
            out.push(PlaytimeCandidate {
                slug,
                display_name: t.display_name.to_string(),
                steam_app_id: t.steam_app_id,
            });
        }
    }
    out
}

/// The "Played, no backup" list: every installed store game known to Hoard's
/// curated list, save catalog or title-only index (not already tracked as a
/// save), plus any game with recorded local playtime hours (installed or not)
/// and any explicit opt-out so it can still be switched back on. An ignored game is
/// not here: Settings lists those, and that is where it is taken back.
///
/// Knowing what is installed sweeps the disks for Steam libraries, network
/// shares included, and that takes seconds against a NAS. The service answers
/// it; a desktop that ran it on its window's thread greyed the window out as
/// not responding (issue #67).
pub fn playtime_games() -> Result<Vec<PlaytimeGameInfo>> {
    let (cli_state, _) = CliState::load_default()?;
    let mut candidates = installed_playtime_candidates(Os::current());
    if let Ok(path) = crate::playtime::PlaytimeStore::default_path() {
        if path.is_file() {
            let summary = crate::playtime::PlaytimeStore::load(&path).summary();
            for (slug, secs) in summary.by_game {
                if secs == 0 {
                    continue;
                }
                let (display_name, steam_app_id) = resolve_playtime_meta(&slug);
                candidates.push(PlaytimeCandidate {
                    slug,
                    display_name,
                    steam_app_id,
                });
            }
        }
    }
    Ok(merge_playtime_rows(candidates, &cli_state))
}

fn merge_playtime_rows(
    candidates: impl IntoIterator<Item = PlaytimeCandidate>,
    cli_state: &CliState,
) -> Vec<PlaytimeGameInfo> {
    let tracked: HashSet<&str> = cli_state
        .saves
        .values()
        .map(|s| s.game_slug.as_str())
        .collect();
    let mut by_slug: std::collections::HashMap<String, PlaytimeGameInfo> =
        std::collections::HashMap::new();
    let excluded_rows = cli_state.playtime_excluded.iter().map(|slug| {
        let (display_name, steam_app_id) = resolve_playtime_meta(slug);
        PlaytimeCandidate {
            slug: slug.clone(),
            display_name,
            steam_app_id,
        }
    });
    for c in candidates.into_iter().chain(excluded_rows) {
        if c.slug.is_empty() || tracked.contains(c.slug.as_str()) || cli_state.is_ignored(&c.slug) {
            continue;
        }
        let excluded = cli_state.is_playtime_excluded(&c.slug);
        by_slug
            .entry(c.slug)
            .and_modify(|existing| {
                if existing.steam_app_id.is_none() {
                    existing.steam_app_id = c.steam_app_id;
                }
            })
            .or_insert_with_key(|slug| PlaytimeGameInfo {
                slug: slug.clone(),
                display_name: c.display_name,
                excluded,
                steam_app_id: c.steam_app_id,
            });
    }
    let mut out: Vec<PlaytimeGameInfo> = by_slug.into_values().collect();
    out.sort_by_key(|g| g.display_name.to_lowercase());
    out
}

#[cfg(test)]
fn playtime_game_rows<'a>(
    installed: impl IntoIterator<Item = &'a str>,
    cli_state: &CliState,
) -> Vec<PlaytimeGameInfo> {
    let candidates = installed.into_iter().filter_map(|slug| {
        let g = playtime_catalog::by_slug(slug)?;
        Some(PlaytimeCandidate {
            slug: g.slug.to_string(),
            display_name: g.display_name.to_string(),
            steam_app_id: None,
        })
    });
    let mut rows = merge_playtime_rows(candidates, cli_state);
    for r in &mut rows {
        r.steam_app_id = None;
    }
    rows
}

/// The `track_only` slots to seed: every installed catalogue game that is not
/// already tracked as a real save and that the user has not excluded or ignored.
pub fn derive_playtime_saves(
    cli_state: &CliState,
    tracked_slugs: &HashSet<String>,
) -> Vec<WatchedSave> {
    installed_catalog_games(Os::current())
        .into_iter()
        .filter_map(|(slug, dir)| {
            if tracked_slugs.contains(slug)
                || cli_state.is_playtime_excluded(slug)
                || cli_state.is_ignored(slug)
            {
                return None;
            }
            Some(playtime_watched_save(slug, dir))
        })
        .collect()
}

/// Comparison key for "the same folder on disk".
///
/// Windows is case-insensitive and the paths in `state.json` mix separators, so
/// `C:\Users\x\Documents\My Games/Fallout4/Saves` is one real directory written
/// two ways and comparing the strings would read two spellings of one folder as two
/// folders. Only normalised on Windows: a backslash is a legal character in a Unix
/// filename, and folding it there would merge folders that really are different.
fn folder_key(p: &Path) -> String {
    // Two spellings of one game's name in a shared folder are one save, on any
    // system.
    if let Some(group) = FileGroup::of(p) {
        return format!("{}/{}.*", folder_key(&group.dir), group.stem.to_lowercase());
    }
    let raw = p.to_string_lossy();
    let s = if cfg!(windows) {
        raw.replace('\\', "/").to_lowercase()
    } else {
        raw.into_owned()
    };
    match s.trim_end_matches('/') {
        "" => s,
        trimmed => trimmed.to_string(),
    }
}

/// The rows of `state.json` that deserve a watcher, one per folder.
///
/// Two rows can name the same directory under two save ids: the local one and
/// the id the server considers canonical for that `(slug, label)`. The upload
/// path already knows they are the same (it redirects the commit to the
/// canonical id rather than 404ing) but nothing upstream ever collapsed them,
/// so both got a watcher, both hashed the folder and both uploaded the same
/// bytes on every change. Seen ago-2026 on Jurassic World Evolution 3: two
/// watchers armed on one path 70 ms apart, 5.7 MB sent twice.
///
/// The key is (folder, slug, label), the tightest one that fixes that: a game
/// tracked in two different folders is a deliberate slot and stays, and two
/// different games sharing one folder stay too; collapsing those would stop
/// backing one of them up.
///
/// Which twin wins barely matters for the bytes, since the commit is redirected
/// either way; it matters for the work. A row carrying a set-hash knows what is
/// already synced, so it will not re-upload a baseline, and that is the one to
/// keep. `save_id` breaks the remaining ties so a `HashMap`'s order cannot make
/// this pick a different winner on every pass.
fn rows_one_per_folder(cli_state: &CliState) -> Vec<(&String, &SaveState)> {
    let mut rows: Vec<(&String, &SaveState)> =
        cli_state.saves.iter().filter(|(_, s)| !s.paused).collect();
    rows.sort_by(|(a_id, a), (b_id, b)| {
        (a.set_hash.is_none(), a.last_version_num.is_none(), *a_id).cmp(&(
            b.set_hash.is_none(),
            b.last_version_num.is_none(),
            *b_id,
        ))
    });

    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut kept = Vec::with_capacity(rows.len());
    for (id, s) in rows {
        let key = (
            folder_key(&s.local_path),
            s.game_slug.clone(),
            s.label.clone(),
        );
        if seen.insert(key) {
            kept.push((id, s));
        } else {
            tracing::warn!(
                save_id = %id,
                game_slug = %s.game_slug,
                label = %s.label,
                path = %s.local_path.display(),
                "state: two rows name the same folder; watching it once"
            );
        }
    }
    kept
}

/// Builds the watch list from `state.json`: real saves (enriched with their Steam
/// dir) plus playtime-only slots. It skips the paused and the archived ones. It is
/// the single source; the desktop and the daemon used to have two copies that had
/// already drifted apart.
///
/// `archived` are the save ids parked in the server-side black box. A frozen save is
/// refused at upload (403) by design, so watching one buys nothing and costs a full
/// re-hash of its folder on every reconcile plus a "Backing up..." in the feed for
/// work that was never going to happen. Treated exactly like `paused`: not watched
/// at all. An empty set is the honest answer when the server could not be asked;
/// never watch less because a request failed.
pub fn watched_saves_from_state(
    cli_state: &CliState,
    archived: &HashSet<String>,
) -> Vec<WatchedSave> {
    // Cache the Steam games once, rather than re-scanning `.acf` per save.
    let steam_apps = steam::list_installed_steam_games(Os::current()).unwrap_or_default();

    let tracked_slugs: HashSet<String> = cli_state
        .saves
        .values()
        .map(|s| s.game_slug.clone())
        .collect();
    let playtime_saves = derive_playtime_saves(cli_state, &tracked_slugs);

    let rows = rows_one_per_folder(cli_state);
    let mut out = Vec::with_capacity(rows.len() + playtime_saves.len());
    for (save_id, s) in rows {
        if archived.contains(save_id) {
            tracing::info!(
                save_id = %save_id,
                game_slug = %s.game_slug,
                "state: save is archived on the server; not watching it"
            );
            continue;
        }
        let steam_install_dir = steam_apps
            .iter()
            .find(|a| name_matches(&a.name, &s.game_slug))
            .map(|a| a.install_dir.clone())
            .or_else(|| anyps5::Game::of_save(&s.local_path).map(|g| g.dir));
        let processes = if s.processes.is_empty() {
            resolve_processes(&s.game_slug)
        } else {
            s.processes.clone()
        };
        out.push(WatchedSave {
            save_id: save_id.clone(),
            game_slug: s.game_slug.clone(),
            // No guardamos display_name en state.json; el slug hace de stand-in.
            display_name: s.game_slug.clone(),
            label: s.label.clone(),
            local_path: s.local_path.clone(),
            steam_install_dir,
            processes,
            shared_processes: s.shared_processes,
            policy: SavePolicy {
                backup_on_close: s.backup_on_close,
                ..SavePolicy::from_preset(s.preset.as_deref())
            },
            allow_device_local: s.allow_device_local,
            known_version: s.last_version_num,
            set_hash: s.set_hash.clone(),
            track_only: false,
        });
    }
    out.extend(playtime_saves);
    out
}

/// A `WatchedSave` for a freshly added or renamed save, from minimal inputs.
///
/// The Steam dir and the processes are left for the engine: it rebuilds the save
/// from `state.json` on the `Reload` every caller sends next
/// ([`watched_saves_from_state`]), and resolves both there. Resolving them here
/// cost a Steam library walk and, for the processes, loading the whole catalogue
/// (about 50 MB) in the window, which then kept it for as long as it ran.
#[allow(clippy::too_many_arguments)]
pub fn watched_save_from(
    save_id: String,
    game_slug: String,
    display_name: String,
    label: String,
    local_path: PathBuf,
    preset: Option<&str>,
    processes_override: Vec<String>,
    shared_processes: bool,
    allow_device_local: Option<bool>,
    backup_on_close: Option<bool>,
) -> WatchedSave {
    let steam_install_dir = anyps5::Game::of_save(&local_path).map(|g| g.dir);
    let processes = processes_override;
    let policy = SavePolicy {
        backup_on_close,
        ..SavePolicy::from_preset(preset)
    };
    WatchedSave {
        allow_device_local,
        save_id,
        game_slug: game_slug.clone(),
        display_name,
        label,
        local_path,
        steam_install_dir,
        processes,
        shared_processes,
        policy,
        known_version: None,
        set_hash: None,
        track_only: false,
    }
}

// ---- add / adopt / list / rename / untrack / delete ------------------------

/// SHAPE checks on a save path, without requiring it to exist.
///
/// They also apply to a restore's destination, where the folder legitimately may not
/// exist yet (a new machine). They reject what can never be a game's folder: a whole
/// profile, a system root, or Hoard's own state directory, whose backup would copy
/// itself in a loop.
pub fn validate_path_shape(local_path: &Path) -> Result<()> {
    if local_path.as_os_str().is_empty() {
        anyhow::bail!("Save folder path can't be empty.");
    }
    // A group is judged by the folder it sits in: that is what gets walked and
    // written to.
    let on_disk = filegroup::folder_of(local_path);
    if let Some(reason) = junkdirs::dangerous_sync_root(&on_disk) {
        anyhow::bail!(
            "Refusing to use {}: {reason}. Pick the game's own save folder inside it.",
            local_path.display()
        );
    }
    if let Ok(state_dir) = CliConfig::state_dir() {
        if on_disk.starts_with(&state_dir) || state_dir.starts_with(&on_disk) {
            anyhow::bail!(
                "Refusing to use {}: that's Hoard's own data folder.",
                local_path.display()
            );
        }
    }
    Ok(())
}

/// Like [`validate_path_shape`], and on top of that: the folder has to exist (it is
/// created when missing) and cannot already be tracked by another save.
///
/// The second stops two watchers and two histories over the same bytes. The
/// automatic scan already checked it on its own, but a manual add, or the CLI, could
/// still duplicate.
fn validate_folder(local_path: &Path, except_save_ids: &[&str]) -> Result<()> {
    validate_path_shape(local_path)?;
    // Half a path is read against whatever folder this process runs in, and the
    // folder would be created there.
    if !local_path.is_absolute() {
        anyhow::bail!(
            "{} isn't a full path. Write it from the start of the disk.",
            local_path.display()
        );
    }
    let on_disk = filegroup::folder_of(local_path);
    if !on_disk.exists() {
        // It does not exist yet, so a folder is assumed. A single-file save is
        // always added over a file that is already there (detection proposes it on
        // finding it), so there is no ambiguity here.
        std::fs::create_dir_all(&on_disk)
            .with_context(|| format!("Couldn't create {}", on_disk.display()))?;
    } else if !on_disk.is_dir() && !on_disk.is_file() {
        anyhow::bail!("{} isn't a folder or a file.", local_path.display());
    }
    if let Ok((state, _)) = CliState::load_default() {
        if let Some(other) = conflicting_save(&state, local_path, except_save_ids) {
            return Err(folder_taken(other, local_path));
        }
        // A save's second folder is taken too. Tracked as a game of its own it
        // would upload the same bytes twice, which is what the link is there
        // to stop.
        if let Some((owner, taken)) = crate::mirror::owner_of(&state, local_path) {
            let slug = state
                .saves
                .get(&owner)
                .map(|s| s.game_slug.as_str())
                .unwrap_or("another save");
            anyhow::bail!(
                "{} is kept as a second folder of '{slug}'. Remove it there first.",
                taken.display()
            );
        }
    }
    Ok(())
}

/// The refusal for a folder another save already covers.
fn folder_taken(other: &SaveState, local_path: &Path) -> anyhow::Error {
    // A tracked folder INSIDE the one being added gets its own line.
    // It is what a game with one folder per save leaves behind, a row
    // per slot, tracked back when the parent was not on offer, and
    // "one folder, one game" alone reads like a flat refusal there
    // instead of the two-step it is: untrack the slots, add the folder
    // that holds them.
    if other.local_path != local_path
        && crate::detection::path_is_inside(&other.local_path, local_path)
    {
        return anyhow::anyhow!(
            "'{}' already tracks {}, which is inside this folder. \
             Untrack it first, then add this one.",
            other.game_slug,
            other.local_path.display()
        );
    }
    anyhow::anyhow!(
        "'{}' already tracks {}: one folder, one game.",
        other.game_slug,
        other.local_path.display()
    )
}

/// The save, if any, that already covers `local_path` and is none of the ones being
/// repointed. Pure so it can be tested: `validate_folder` is an IO wrapper (it
/// creates the folder, reads the state off disk) and this decision is the one that
/// has been wrong in production.
///
/// `except_save_ids` is plural on purpose. An adoption relieves two entries at once:
/// the `save_id` the cloud brings and the one this machine minted locally for the
/// same (game, label). Excluding only the first, the local entry collides with
/// itself and the game gets stuck.
///
/// The identity of a tracked save is the folder, not the slug. The slug is not
/// stable between sources: the same game comes out `vrising` through the Steam appid
/// and `v-rising` through the catalogue, or `dispatch` and `dispatch-2025` depending
/// who names it. Searching by slug, two names for one game are treated as two games
/// and the "one folder, one game" rule blocks them against each other, which is
/// exactly what happened to a user in aug-2026 with three games at once.
///
/// Exact folder comparison (case-insensitive on Windows), not overlap: a folder
/// nested inside another IS the legitimate conflict the rule should keep reporting.
fn row_for_same_folder<'a>(state: &'a CliState, local_path: &Path) -> Option<&'a str> {
    state
        .saves
        .iter()
        .find(|(_, st)| same_folder(&st.local_path, local_path))
        .map(|(id, _)| id.as_str())
}

/// The same folder, with Windows casing accounted for (`C:\Users` and `c:\users`
/// are the same). It mirrors [`crate::detection::paths_overlap`]'s criterion, which
/// already lowercases on Windows for the same reason.
///
/// It delegates to [`folder_key`] so there are not two "same folder" rules in this
/// file: this one used to compare the strings as-is and therefore read
/// `...\My Games/Fallout4/Saves` and `...\My Games\Fallout4\Saves` as two
/// different places, which is a shape `state.json` really does carry.
fn same_folder(a: &Path, b: &Path) -> bool {
    folder_key(a) == folder_key(b)
}

/// The game, other than `slug`, that already claims `path`, if any. `None` means
/// the manual override is legitimate.
///
/// A manual override beats the heuristic forever: it lives in `device.json`,
/// survives uninstalling with "delete data", deleting the save state and stopping
/// tracking the game, and every scan proposes that folder again with high
/// confidence. That is why pointing one game at another's folder is not a
/// recoverable mistake: it is permanent, nearly invisible poison. It happened in
/// aug-2026 and left the folder's rightful game unable to track it.
///
/// Two arbiters, because the poison can set before anybody tracks anything: the
/// already-tracked rows, and the cached detection report.
pub fn manual_override_conflict(
    state: &CliState,
    report: Option<&DetectionReport>,
    slug: &str,
    path: &Path,
) -> Option<String> {
    if let Some((_, st)) = state.saves.iter().find(|(_, st)| {
        st.game_slug != slug && crate::detection::paths_overlap(&st.local_path, path)
    }) {
        return Some(st.game_slug.clone());
    }
    report?
        .games
        .iter()
        .find(|g| {
            g.slug != slug
                && g.found_paths
                    .iter()
                    .any(|p| crate::detection::paths_overlap(p, path))
        })
        .map(|g| g.slug.clone())
}

/// Local rows an add leaves obsolete: the ones covering the same (game, label) or
/// the same folder under an id different from the one about to be inserted.
///
/// It exists because on self-hosted the `save_id` is set by the server, not the
/// client. If its row for this (game, label) is no longer the one this machine had
/// mapped, because the server was reinstalled and handed out new ids, inserting
/// without more leaves TWO rows over the same folder.
fn superseded_rows(
    state: &CliState,
    slug: &str,
    label: &str,
    local_path: &Path,
    keep_id: &str,
) -> Vec<String> {
    state
        .saves
        .iter()
        .filter(|(id, st)| {
            let same_slot = st.game_slug == slug
                && match slots::slot_of(label) {
                    // By slot, for the same reason the cloud dedup above is:
                    // `"2"` and `"2 · Mods"` are one slot, and comparing the
                    // text leaves the other one behind as a second row.
                    Some(n) => slots::slot_of(&st.label) == Some(n),
                    None => st.label == label,
                };
            id.as_str() != keep_id && (same_slot || same_folder(&st.local_path, local_path))
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// Local rows the server does not know about, on self-hosted.
///
/// There the `save_id` is the server's: an id not on its list cannot be uploaded
/// (every snapshot against it is a 404) and the library, which draws what the server
/// lists, does not show it either, so the user can neither see it nor remove it. But
/// it still counts for "one folder, one game", so it blocks that folder from ever
/// being added again. Pruning them is the only way out short of editing files by
/// hand.
fn rows_unknown_to_server(state: &CliState, known: &HashSet<String>) -> Vec<String> {
    let mut stale: Vec<String> = state
        .saves
        .keys()
        .filter(|id| !known.contains(*id))
        .cloned()
        .collect();
    stale.sort();
    stale
}

/// The cloud's own row for a slot of this game, if it has one.
///
/// Best-effort on purpose: a manifest that won't load is not a reason to refuse
/// tracking a folder. Getting it wrong the safe way means minting an id and
/// having two rows, which `list_tracked` already prunes down; refusing the add
/// would leave the user with nothing.
async fn cloud_row_for_slot(
    client: &ApiClient,
    slug: &str,
    want: Option<u32>,
    label: &str,
) -> Option<String> {
    let manifest = match client.cloud_sync().await {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!(error = %e, "couldn't read the manifest before adding; minting a local id");
            return None;
        }
    };
    let found = manifest
        .saves
        .iter()
        .find(|e| {
            e.game_slug == slug
                && match want {
                    Some(n) => slots::slot_of(&e.label) == Some(n),
                    None => e.label == label,
                }
        })
        .map(|e| e.save_id.clone());
    if let Some(id) = &found {
        tracing::info!(save_id = %id, slug, "adopting the cloud row that already holds this slot");
    }
    found
}

/// Prefix of the error the UI turns into the "move it or add it?" dialog. The
/// shape is `slot_occupied:<label>:<free slot>:<current folder>`, with the
/// folder last because on Windows it has a `:` inside.
pub const ERR_SLOT_OCCUPIED: &str = "slot_occupied";

/// Fails when the requested slot of the game is already held by a **different**
/// folder and nobody said they wanted it moved.
///
/// Without this the add reused the (game, label) row and overwrote its
/// `local_path`: pointing at a second folder added nothing, it **moved** the
/// first one, silently and with no undo. That is what happened to a user in
/// aug-2026 with Factorio, which ended up backing up a loose desktop folder
/// while the game's real folder stopped uploading with nothing to say so.
///
/// Re-pointing is still legitimate, since a game reinstalled on another drive does
/// move its folder, so this does not forbid it: it takes it out of silence.
/// The error carries the folder that is there now and the lowest free number,
/// which is all the UI needs to ask "do I move slot 1, or is this your slot
/// 2?".
fn occupied_slot(
    state: &CliState,
    slug: &str,
    label: &str,
    local_path: &Path,
    repoint: bool,
) -> Result<()> {
    if repoint {
        return Ok(());
    }
    // By number rather than by string: now that the label carries a name, `"2"` and
    // `"2 · Mods"` are the SAME slot, and comparing the text would let a second
    // folder into slot 2 just because it is named differently.
    let want = slots::slot_of(label);
    let Some(current) = state
        .saves
        .values()
        .find(|st| {
            st.game_slug == slug
                && match want {
                    Some(n) => slots::slot_of(&st.label) == Some(n),
                    None => st.label == label,
                }
        })
        .map(|st| st.local_path.clone())
    else {
        return Ok(());
    };
    if same_folder(&current, local_path) {
        return Ok(());
    }
    let taken = state
        .saves
        .values()
        .filter(|st| st.game_slug == slug)
        .filter_map(|st| slots::slot_of(&st.label));
    anyhow::bail!(
        "{ERR_SLOT_OCCUPIED}:{label}:{}:{}",
        slots::next_free(taken),
        current.display()
    )
}

fn conflicting_save<'a>(
    state: &'a CliState,
    local_path: &Path,
    except_save_ids: &[&str],
) -> Option<&'a SaveState> {
    state
        .saves
        .iter()
        .find(|(id, st)| {
            !except_save_ids.contains(&id.as_str())
                && (crate::detection::paths_overlap(&st.local_path, local_path)
                    || same_folder(&st.local_path, local_path))
        })
        .map(|(_, st)| st)
}

/// Records that the user wants a game or folder backed up. It creates the row on the
/// server (cloud materialises it on the first upload) and writes the local mapping.
/// It returns the row plus the `WatchedSave` to attach. The CLI (`track.rs`) and the
/// desktop both call here rather than reimplementing the flow.
/// Reject a save whose slug is plumbing rather than a game: `user`, `desktop`,
/// `appdata` and friends (`GENERIC_IDENTITY_TOKENS`).
///
/// **This is the only gate that can actually prevent one.** `CliState::cleanse`
/// spots the same slugs, but it runs when the state is *loaded*: by then the
/// save exists, it has been uploaded, and the server has a row for it. Fourteen
/// such rows across thirteen accounts reached production that way, since the
/// detection was never wrong, it was always too late. Refusing at the door is
/// what keeps them out.
///
/// Deliberately uses `GameSlug::repair` and nothing else. The wider
/// `agent::is_generic_identity_token` also vetoes the components of *this*
/// machine's home directory, which is right for matching live processes and
/// wrong here: a save's identity is `(user, game_slug, label)` on the server and
/// must mean the same thing on every device. Judging it against the local
/// username would quarantine a save on one machine and wave it through on
/// another.
fn reject_degenerate_slug(slug: &str) -> Result<()> {
    match hoard_core::ids::GameSlug::repair(slug) {
        hoard_core::ids::Repair::Quarantined { reason, .. } => anyhow::bail!(
            "'{slug}' doesn't name a game ({reason}): it looks like part of a folder path. \
             Pick the game by name, or point Hoard at the save folder and let it identify it."
        ),
        _ => Ok(()),
    }
}

/// Tracks a folder somebody chose: [`add_to_tracking_detected`] plus a note of
/// the folder when detection had not put it forward, which is a save location
/// straight from the person who knows it (see [`note_hand_picked`]).
pub async fn add_to_tracking(client: &ApiClient, mut args: AddGameArgs) -> Result<TrackOutcome> {
    args.game_slug = catalog_slug(&args.game_slug, args.display_name.as_deref());
    let slug = args.game_slug.clone();
    let path = PathBuf::from(&args.local_path);
    let outcome = add_to_tracking_detected(client, args).await?;
    note_hand_picked(&slug, &path);
    let handed = CliState::load_default().and_then(|(mut state, state_path)| {
        if hand_over_to_user(&mut state, &path) {
            state.save(&state_path)?;
        }
        Ok(())
    });
    if let Err(e) = handed {
        tracing::warn!(error = %e, "couldn't record that the user chose an ai folder");
    }
    Ok(outcome)
}

/// The user tracked `path` themselves: if the AI had tracked it before, it stops
/// being the AI's, and nothing the model decides later takes it back. `true` when
/// there was a mark to drop.
fn hand_over_to_user(state: &mut CliState, path: &Path) -> bool {
    if !state.is_ai_tracked(path) {
        return false;
    }
    state.keep_ai_tracked(path);
    true
}

/// The catalogue's slug for a game named in somebody's own words, so that two
/// machines calling one game `crimsondesert` and `Crimson Desert` end up with the
/// same name. The server holds one save per (game, label) and a second machine
/// joins it on its own, but only when the names agree; otherwise each machine
/// gets its own save of the same game, twins that never sync (seen in the cloud
/// as `cd` / `crimsondesert` and `dispatch` / `dispatch-2025`). A slug the
/// catalogue already knows, an emulator's `emu-*`, and anything that matches no
/// title stay as they are.
pub fn catalog_slug(slug: &str, display_name: Option<&str>) -> String {
    if slug.starts_with("emu-") || ludusavi::find_by_slug(slug).is_some() {
        return slug.to_string();
    }
    display_name
        .and_then(ludusavi::find_by_canon_name)
        .or_else(|| ludusavi::find_by_canon_name(slug))
        .map_or(slug, |e| e.slug)
        .to_string()
}

/// If detection did not offer `path` for `slug` on this machine, the user found
/// it on their own: telemetry keeps that pair for good, next to what detection
/// offered instead, as material for the catalogue.
fn note_hand_picked(slug: &str, path: &Path) {
    let found: Vec<PathBuf> = load_detection_from_disk()
        .and_then(|c| c.report.games.into_iter().find(|g| g.slug == slug))
        .map(|g| g.found_paths)
        .unwrap_or_default();
    if found.iter().any(|p| folder_key(p) == folder_key(path)) {
        return;
    }
    crate::telemetry::manual_added(slug, path, found.first().map(PathBuf::as_path));
}

/// What the dialog says a folder picked by hand is. The first three are the kinds
/// the backup narrows down itself ([`junkdirs::FolderKind`]); the rest only earn a
/// sentence, since nothing about how the folder is copied changes for them.
///
/// The rest exist because of a round of adds on 2026-10-01 that the dialog let
/// through without a word: a folder holding one `Factorio.iso`, a Rust project
/// with its `.git` and `target/`, and two empty folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderNote {
    Install,
    Installer,
    WinePrefix,
    /// Disc images, installers or archives and nothing else: the game as it was
    /// shipped, not anything it wrote. Uploaded as they are if tracked.
    InstallMedia,
    /// A Git repository or a build tree.
    CodeProject,
    /// Nothing in it. Right for a game that has not saved yet, a slip otherwise.
    Empty,
}

impl From<junkdirs::FolderKind> for FolderNote {
    fn from(kind: junkdirs::FolderKind) -> Self {
        match kind {
            junkdirs::FolderKind::Install => FolderNote::Install,
            junkdirs::FolderKind::Installer => FolderNote::Installer,
            junkdirs::FolderKind::WinePrefix => FolderNote::WinePrefix,
        }
    }
}

/// Files the OS leaves in any folder it has shown; a folder holding only these
/// is empty.
const FOLDER_CLUTTER: &[&str] = &["desktop.ini", "thumbs.db", ".ds_store", ".directory"];

/// What ships a game rather than what it saves: disc images, console dumps and
/// installer packages.
const INSTALL_MEDIA_EXTS: &[&str] = &[
    "iso", "nrg", "mdf", "mds", "ccd", "cue", "chd", "cso", "rvz", "wbfs", "gcz", "nsp", "xci",
    "cia", "3ds", "pbp", "vpk", "dmg", "deb", "rpm", "msi", "appimage",
];

/// Shapes that are just as often a game's own saves, so they only count next to
/// a disc image or an installer. On the latest version of every save in Hoard
/// Cloud (2026-10-02), counting them on their own flagged 24 folders and 17 were
/// saves: Factorio's `.zip` (11), Disco Elysium's `.ntwtf.zip`, Wesnoth's and
/// N++'s `.gz`, Nova Roma, PC Building Simulator 2. `.bin` is a save in plenty
/// of games too, and so is an `.img` in a few old ones.
const ARCHIVE_EXTS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "xz", "zst", "bz2", "img", "bin",
];

/// Readmes, checksums and covers that come along with a download and say nothing
/// about what the folder is.
const DOWNLOAD_SIDECAR_EXTS: &[&str] = &[
    "txt", "nfo", "md", "url", "pdf", "htm", "html", "jpg", "jpeg", "png", "ico", "sfv", "md5",
    "sha1", "sha256",
];

/// A build manifest at the top of a folder: it is a code project.
const CODE_MANIFESTS: &[&str] = &[
    "cargo.toml",
    "go.mod",
    "pyproject.toml",
    "setup.py",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "cmakelists.txt",
    "meson.build",
];

/// The shapes [`advise_folder`] warns about beyond the backup's own kinds. Only
/// what sits directly in `dir` is read, and a folder that cannot be listed (still
/// being typed, or gone) says nothing.
fn shape_note(dir: &Path) -> Option<FolderNote> {
    let mut files: Vec<String> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if FOLDER_CLUTTER.contains(&name.as_str()) {
            continue;
        }
        if entry.path().is_dir() {
            dirs.push(name);
        } else {
            files.push(name);
        }
    }
    if files.is_empty() && dirs.is_empty() {
        return Some(FolderNote::Empty);
    }

    let ext = |name: &str| name.rsplit_once('.').map(|(_, e)| e.to_string());
    // `.git` is a file in a worktree and a folder everywhere else.
    let git = dirs.iter().chain(&files).any(|n| n == ".git");
    // A `package.json` alone is also an HTML5 game (RPG Maker MV ships one), so
    // it takes a lockfile or `node_modules` beside it.
    let node = files.iter().any(|n| n == "package.json")
        && (dirs.iter().any(|n| n == "node_modules")
            || files.iter().any(|n| {
                matches!(
                    n.as_str(),
                    "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock"
                )
            }));
    let manifest = files.iter().any(|n| {
        CODE_MANIFESTS.contains(&n.as_str()) || matches!(ext(n).as_deref(), Some("sln" | "csproj"))
    });
    if git || node || manifest {
        return Some(FolderNote::CodeProject);
    }

    // Install media only when that is all there is: one folder inside could hold
    // the saves.
    if dirs.iter().any(|n| !n.starts_with('.')) {
        return None;
    }
    let is_setup = |n: &str| {
        ext(n).as_deref() == Some("exe")
            && (n.starts_with("setup") || n.starts_with("install") || n.contains("installer"))
    };
    let is_media =
        |n: &str| is_setup(n) || ext(n).is_some_and(|e| INSTALL_MEDIA_EXTS.contains(&e.as_str()));
    let archives_count = files.iter().any(|n| is_media(n));
    let mut media = 0;
    for name in files.iter().filter(|n| !n.starts_with('.')) {
        let e = ext(name);
        if is_media(name)
            || (archives_count && e.as_deref().is_some_and(|e| ARCHIVE_EXTS.contains(&e)))
        {
            media += 1;
        } else if !e
            .as_deref()
            .is_some_and(|e| DOWNLOAD_SIDECAR_EXTS.contains(&e))
        {
            return None;
        }
    }
    (media > 0).then_some(FolderNote::InstallMedia)
}

/// What a folder about to be tracked by hand really is, and better folders when
/// there are any. Advisory: the dialog shows it and the add goes ahead anyway.
#[derive(Debug, Clone, Default, Serialize)]
pub struct FolderAdvice {
    /// What the folder is when it is not plainly a save folder.
    pub kind: Option<FolderNote>,
    /// The catalogue says this game saves inside the installation: the backup
    /// keeps those files and leaves the game's own out.
    pub keeps_catalog_saves: bool,
    /// Folders that look like the real saves: what detection found for the game
    /// here, the game's folders inside a prefix, an emulator's save folders.
    pub suggestions: Vec<String>,
    /// The folder holds loose saves of several games, one of these each. Tracked
    /// whole, they would be one save where any of them undoes the others.
    pub games: Vec<filegroup::LooseGame>,
}

pub fn advise_folder(path: &Path, slug: Option<&str>) -> FolderAdvice {
    let backup_kind = junkdirs::folder_kind(path);
    let mut suggestions: Vec<PathBuf> = crate::emulators::save_roots_below(path);
    if let (Some(kind), Some(slug)) = (backup_kind, slug) {
        if kind == junkdirs::FolderKind::WinePrefix {
            if let Some(entry) = ludusavi::find_by_slug(slug) {
                for user in crate::roots::prefix_windows_users(path) {
                    for tmpl in entry.paths.windows.iter().map(|p| &p.path) {
                        suggestions.extend(
                            crate::pathexpand::expand_path_in_prefix_as_user(tmpl, path, &user)
                                .into_iter()
                                .filter(|p| p.exists()),
                        );
                    }
                }
            }
        }
        if let Some(g) = load_detection_from_disk()
            .and_then(|c| c.report.games.into_iter().find(|g| g.slug == slug))
        {
            suggestions.extend(g.found_paths);
        }
    }
    let mut seen = HashSet::new();
    let suggestions = suggestions
        .into_iter()
        .filter(|p| folder_key(p) != folder_key(path))
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| seen.insert(p.clone()))
        .take(6)
        .collect();
    FolderAdvice {
        kind: backup_kind
            .map(FolderNote::from)
            .or_else(|| shape_note(path)),
        keeps_catalog_saves: matches!(backup_kind, Some(junkdirs::FolderKind::Install))
            && slug.is_some_and(|s| !crate::savefilter::install_save_patterns(s).is_empty()),
        suggestions,
        games: filegroup::loose_games(path),
    }
}

/// The add itself, for folders detection put forward. The automatic scan comes
/// through here directly: its folders are detection's by definition.
pub async fn add_to_tracking_detected(
    client: &ApiClient,
    args: AddGameArgs,
) -> Result<TrackOutcome> {
    reject_degenerate_slug(&args.game_slug)?;
    // The slot outranks the label: `label` only survives for the older
    // free-form labels (and for the CLI, which still accepts them).
    let ps5_slot = anyps5::slot_of(Path::new(&args.local_path));
    // A console's save is the player's whatever its files are called: a `config.dat`
    // in there is no setting of this PC.
    let allow_config = ps5_slot.map(|_| true);
    let label = args
        .slot
        .or(ps5_slot.filter(|_| args.label.is_none()))
        .map(|n| slots::label_for(n, args.name.as_deref()))
        .or_else(|| args.label.clone())
        .unwrap_or_else(|| slots::label_for(slots::SAVES, args.name.as_deref()));
    let pinned_processes = args.processes.clone().unwrap_or_default();
    let preset_name: Option<String> = args.preset.clone();

    let local_path = PathBuf::from(&args.local_path);
    // Re-adding the SAME (game, label) is a legitimate flow (re-track,
    // re-onboarding, a re-add by detection) and reuses the existing row further
    // down; it only has to fail when the folder belongs to ANOTHER save.
    //
    // And "the same game" is not decided by the slug alone: the same title comes out
    // `vrising` or `v-rising`, `dispatch` or `dispatch-2025`, depending on whether
    // the Steam appid, the catalogue or the launcher named it. If the FOLDER is
    // recognised as well as the (slug, label), a re-add under another name reuses the
    // row instead of crashing into it.
    if let Ok((state, _)) = CliState::load_default() {
        occupied_slot(&state, &args.game_slug, &label, &local_path, args.repoint)?;
    }
    let reusing = CliState::load_default().ok().and_then(|(state, _)| {
        state
            .saves
            .iter()
            .find(|(_, st)| st.game_slug == args.game_slug && st.label == label)
            .map(|(id, _)| id.clone())
            .or_else(|| {
                // The same folder under another name for the SAME game
                // (`vrising` vs `v-rising`) is a re-add and reuses the row.
                // Under a different slot it is not: there the user is filing an
                // already-tracked folder in a second place, and that is two
                // histories over the same bytes. Let the rule fire.
                row_for_same_folder(&state, &local_path)
                    .filter(|id| state.saves.get(*id).is_some_and(|st| st.label == label))
                    .map(str::to_string)
            })
    });
    let except: Vec<&str> = reusing.iter().map(String::as_str).collect();
    validate_folder(&local_path, &except)?;

    // Cloud has no server-side `create_save`: the row materialises on the first
    // upload (an UPSERT on (user_id, game_slug, label)). The client mints a local
    // save_id, stores the path and starts watching.
    if client.is_cloud().await {
        let (mut cli_state, path) = CliState::load_default()?;
        // Reuse the row this game already has for the slot instead of minting
        // another (re-track, re-onboarding and re-add from detection each used
        // to leave a second one).
        //
        // Matched by **slot**, not by the label string. Comparing the text meant
        // that giving a folder a name minted a brand new save: the local row
        // said `"2 - shit"`, the add composed `"2 · shit2"`, no string matched,
        // and out came a fresh uuid and a third cloud row for one folder. Two of
        // those piled up on one account in aug-2026 before anybody noticed,
        // because each looked like a normal save until you counted them.
        let want = slots::slot_of(&label);
        let local_match = cli_state
            .saves
            .iter()
            .find(|(_, st)| {
                st.game_slug == args.game_slug
                    && match want {
                        Some(n) => slots::slot_of(&st.label) == Some(n),
                        None => st.label == label,
                    }
            })
            .map(|(id, _)| id.clone());
        // Nothing local, but the cloud may still hold this slot, and if it
        // does, that row is the save, not a new one. Local state alone is not
        // enough to answer this: untracking the folder empties it, so the
        // untrack-then-add-again that people reach for after any error found no
        // row to match, minted a fresh uuid, and split one folder into a second
        // cloud save. That happened three times on one account in aug-2026,
        // each time looking like the sync had simply stopped working, because
        // the two machines were then uploading to different rows.
        let save_id = match local_match {
            Some(id) => id,
            None => cloud_row_for_slot(client, &args.game_slug, want, &label)
                .await
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        };
        cli_state.saves.insert(
            save_id.clone(),
            SaveState {
                local_path: local_path.clone(),
                game_slug: args.game_slug.clone(),
                label: label.clone(),
                last_backup_at: None,
                last_version_num: None,
                paused: false,
                left_to_steam: false,
                preset: preset_name.clone(),
                set_hash: None,
                processes: pinned_processes.clone(),
                shared_processes: args.shared_processes,
                allow_device_local: allow_config,
                backup_on_close: None,
            },
        );
        cli_state.forget_auto_declined(&local_path);
        cli_state.save(&path)?;

        let watched = watched_save_from(
            save_id.clone(),
            args.game_slug.clone(),
            args.game_slug.clone(),
            label.clone(),
            local_path.clone(),
            preset_name.as_deref(),
            pinned_processes.clone(),
            args.shared_processes,
            allow_config,
            None,
        );
        return Ok(TrackOutcome {
            tracked: TrackedSave {
                save_id,
                game_slug: args.game_slug,
                name: slots::name_of(&label).map(str::to_string),
                slot: slots::slot_of(&label),
                label,
                local_path: local_path.to_string_lossy().into_owned(),
                cloud_version_num: None,
                local_version_num: None,
                last_backup_at: None,
                paused: false,
                left_to_steam: false,
                total_size_bytes: 0,
                orphan: false,
                local_size_bytes: None,
                preset: preset_name,
                allow_device_local: allow_config,
                backup_on_close: None,
            },
            watched,
        });
    }

    // Self-hosted: crea (o re-vincula en 409) la fila server-side.
    let save = match client
        .create_save_with_meta(
            &args.game_slug,
            &label,
            args.display_name.as_deref(),
            args.steam_app_id,
        )
        .await
    {
        Ok(s) => s,
        Err(e) => {
            // 409 means the (game_slug, label) row already exists: untrack and
            // retrack. It recovers by linking the existing one so the history is
            // not lost.
            let is_conflict = e
                .downcast_ref::<crate::api::ApiError>()
                .map(|api| matches!(api, crate::api::ApiError::Conflict(_)))
                .unwrap_or(false);
            if !is_conflict {
                return Err(e);
            }
            let existing = client.list_saves(Some(&args.game_slug)).await?;
            existing
                .into_iter()
                .find(|s| s.game_slug.as_str() == args.game_slug && s.label == label)
                .context("Couldn't re-link the existing save on the server.")?
        }
    };

    let (mut cli_state, path) = CliState::load_default()?;
    // A self-hosted add is a REPLACEMENT, not an addition. The row is identified by
    // the folder and the id is set by the server: if it hands out a new one for the
    // same folder, which reinstalling the server does by rebuilding the database and
    // its ids, inserting without pruning leaves two rows over the same bytes. The old
    // one no longer exists on the server (everything it uploads 404s), does not show
    // up in the library, and still trips "one folder, one game" on every later
    // attempt: the game is stuck with no way out through the UI. It happened to a
    // self-hoster in aug-2026 with about 40 games at once after rebuilding their
    // stack.
    let new_id = save.id.to_string();
    for stale in superseded_rows(&cli_state, &args.game_slug, &label, &local_path, &new_id) {
        tracing::info!(
            save_id = %stale, slug = %args.game_slug,
            "dropping the local row this add supersedes"
        );
        cli_state.saves.remove(&stale);
    }
    cli_state.saves.insert(
        new_id,
        SaveState {
            local_path: local_path.clone(),
            game_slug: save.game_slug.to_string(),
            label: save.label.clone(),
            last_backup_at: None,
            last_version_num: None,
            paused: false,
            left_to_steam: false,
            preset: preset_name.clone(),
            set_hash: None,
            processes: pinned_processes.clone(),
            shared_processes: args.shared_processes,
            allow_device_local: allow_config,
            backup_on_close: None,
        },
    );
    cli_state.forget_auto_declined(&local_path);
    cli_state.save(&path)?;

    let watched = watched_save_from(
        save.id.to_string(),
        save.game_slug.to_string(),
        args.game_slug.clone(),
        save.label.clone(),
        local_path.clone(),
        preset_name.as_deref(),
        pinned_processes.clone(),
        args.shared_processes,
        allow_config,
        None,
    );

    Ok(TrackOutcome {
        tracked: TrackedSave {
            save_id: save.id.into_inner(),
            game_slug: save.game_slug.into_inner(),
            name: slots::name_of(&save.label).map(str::to_string),
            slot: slots::slot_of(&save.label),
            label: save.label,
            local_path: local_path.to_string_lossy().into_owned(),
            cloud_version_num: save.latest_version_num,
            // Freshly inserted into `CliState` with its cursor at zero: the
            // server's head may already exist (a re-link through a 409) but this
            // machine has no version yet.
            local_version_num: None,
            last_backup_at: None,
            paused: false,
            left_to_steam: false,
            total_size_bytes: save.total_size_bytes.unwrap_or(0),
            orphan: false,
            local_size_bytes: None,
            preset: preset_name,
            allow_device_local: allow_config,
            backup_on_close: None,
        },
        watched,
    })
}

/// Adopts (links) a cloud save from another machine: it associates a local folder on
/// THIS machine with the existing `save_id` rather than minting a new one. It leaves
/// the version cursor open so the on-add auto-restore pulls the latest snapshot. The
/// core of cross-device sync.
///
/// The folder linked can be another than the one asked for: once a save has copies,
/// they say at which level it lives ([`crate::level`]).
pub async fn adopt(client: &ApiClient, args: AdoptArgs) -> Result<TrackOutcome> {
    let home = folder_of_the_copies(client, &args).await?;
    adopt_at(args, home)
}

/// [`adopt`] on a folder that is already the right one: a restore just wrote the
/// copies there, or [`folder_of_the_copies`] settled it.
fn adopt_at(args: AdoptArgs, local_path: PathBuf) -> Result<TrackOutcome> {
    // Same door, same guard: adopting a cloud row is still how a bad slug
    // enters this machine's state.
    reject_degenerate_slug(&args.game_slug)?;
    let players = filegroup::players(&local_path);
    let allow_config = anyps5::slot_of(&local_path).map(|_| true);
    // Adopting is repointing a save that already exists in the cloud: overlapping
    // with itself is not a "one folder, one game" conflict.
    //
    // And "with itself" is TWO entries, not one. This machine may have added the game
    // on its own, through detection or a manual add, minting a local `save_id`; the
    // cloud brings its own. Same game, same folder, different ids: excluding only the
    // cloud's, the local entry blocks itself and the game is stuck forever. The
    // automatic scan fails on every pass with "'furi' already tracks ..., one folder,
    // one game" (colliding with itself), the manual "+" fails the same way, and
    // repointing the folder from the card does too: there is not one route left in
    // the UI to get out of that state. And searching by slug is not enough: the same
    // game arrives under different names depending on the source (`vrising` from the
    // Steam appid, `v-rising` from the catalogue; `dispatch` and `dispatch-2025`).
    // What identifies the row being relieved is the FOLDER, which is the rule's own
    // unit.
    let superseded = CliState::load_default().ok().and_then(|(state, _)| {
        adopt_twin(
            &state,
            &args.save_id,
            &args.game_slug,
            &args.label,
            &local_path,
        )
    });
    let except: Vec<&str> = std::iter::once(args.save_id.as_str())
        .chain(superseded.iter().map(String::as_str))
        .collect();
    validate_folder(&local_path, &except)?;

    let _writing = CliState::writing();
    let (mut cli_state, path) = CliState::load_default()?;
    // The relief is a replacement, not an addition: leaving the local entry alive
    // would leave two watchers and two histories over the same bytes, exactly what
    // the "one folder, one game" rule exists to prevent, and the panel would draw the
    // game twice, one of them with no versions and no size.
    if let Some(old) = superseded.as_deref() {
        cli_state.saves.remove(old);
    }
    cli_state.saves.insert(
        args.save_id.clone(),
        SaveState {
            local_path: local_path.clone(),
            game_slug: args.game_slug.clone(),
            label: args.label.clone(),
            last_backup_at: None,
            last_version_num: None,
            paused: false,
            left_to_steam: false,
            preset: None,
            set_hash: None,
            shared_processes: !players.is_empty(),
            processes: players.clone(),
            allow_device_local: allow_config,
            backup_on_close: None,
        },
    );
    cli_state.forget_auto_declined(&local_path);
    cli_state.save(&path)?;

    let watched = watched_save_from(
        args.save_id.clone(),
        args.game_slug.clone(),
        args.game_slug.clone(),
        args.label.clone(),
        local_path.clone(),
        None,
        players.clone(),
        !players.is_empty(),
        allow_config,
        None,
    );

    Ok(TrackOutcome {
        tracked: TrackedSave {
            save_id: args.save_id,
            game_slug: args.game_slug,
            name: slots::name_of(&args.label).map(str::to_string),
            slot: slots::slot_of(&args.label),
            label: args.label,
            local_path: local_path.to_string_lossy().into_owned(),
            cloud_version_num: None,
            local_version_num: None,
            last_backup_at: None,
            paused: false,
            left_to_steam: false,
            total_size_bytes: 0,
            orphan: false,
            local_size_bytes: None,
            preset: None,
            allow_device_local: allow_config,
            backup_on_close: None,
        },
        watched,
    })
}

/// Where a save that is one game's files in a shared folder goes when the user
/// points at `dir` on this machine. `None` when it is a folder of its own, when
/// `dir` already names the game, or when the server cannot be asked.
///
/// Without this, pointing such a save at `saves/snes` would track every game of
/// the console as this one.
pub async fn home_of_group(
    client: &ApiClient,
    save_id: &str,
    dir: &Path,
) -> Option<filegroup::GroupHome> {
    if FileGroup::of(dir).is_some() || dir.is_file() {
        return None;
    }
    group_home(&newest_version_files(client, save_id).await?, dir).await
}

/// The file names in the newest version of a save. `None` when it has no versions,
/// or when the server cannot be asked.
async fn newest_version_files(client: &ApiClient, save_id: &str) -> Option<Vec<String>> {
    let files = crate::restore::newest_files(client, save_id).await.ok()??;
    Some(files.into_iter().map(|(rel, _)| rel).collect())
}

async fn group_home(files: &[String], dir: &Path) -> Option<filegroup::GroupHome> {
    let stem = filegroup::version_stem(files.iter().map(String::as_str))?;
    let only_states = files
        .iter()
        .filter(|f| !hoard_core::kernel::fileclass::is_shared_mark(f))
        .all(|f| filegroup::is_state(f));
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let states = only_states.then(|| filegroup::saves_in(&dir).1).flatten();
        filegroup::home_in(&states.unwrap_or(dir), &stem)
    })
    .await
    .ok()
}

/// The folder a cloud save is linked to when `args.local_path` is the one that was
/// found for it: that one, the game's own files in it when it is shared, or the one
/// the copies were taken from. An error when those are from another folder and it
/// is not clear that this machine should use it.
async fn folder_of_the_copies(client: &ApiClient, args: &AdoptArgs) -> Result<PathBuf> {
    let found = PathBuf::from(&args.local_path);
    if FileGroup::of(&found).is_some() || found.is_file() {
        return Ok(found);
    }
    let Some(files) = newest_version_files(client, &args.save_id).await else {
        return Ok(found);
    };
    if let Some(home) = group_home(&files, &found).await {
        return Ok(home.path.into());
    }
    if anyps5::slot_of(&found).is_some() {
        return Ok(found);
    }
    let args = args.clone();
    tokio::task::spawn_blocking(move || {
        let to = match level::home_for(&found, &files) {
            Home::Here => return Ok(found),
            Home::Unclear(to) => return Err(WrongLevel::to_link(&found, to).into()),
            Home::There(to) => to,
        };
        // The folder was found, this one was worked out: a row already on it is
        // another game, not this one under another name.
        let (state, _) = CliState::load_default()?;
        let free = restore_twin(&state, &args.save_id, &args.game_slug, &args.label, &to).and_then(
            |twin| {
                let except: Vec<&str> = std::iter::once(args.save_id.as_str())
                    .chain(twin.as_deref())
                    .collect();
                validate_folder(&to, &except)
            },
        );
        if let Err(e) = free {
            tracing::info!(
                slug = %args.game_slug,
                error = %format!("{e:#}"),
                "the copies of this save are from a folder it can't be linked to"
            );
            return Err(WrongLevel::to_link(&found, to).into());
        }
        crate::telemetry::level_settled(&args.game_slug, &found, &to);
        Ok(to)
    })
    .await?
}

/// The games of a shared folder worth offering: the ones with a save in it, plus
/// the ones another machine keeps in the cloud whose ROM is here. Never a cloud
/// game that is not on this machine, and none already tracked.
pub fn games_to_offer(dir: &Path, tracked: &[TrackedSave]) -> Vec<filegroup::LooseGame> {
    let mut games = filegroup::loose_games(dir);
    let away: HashSet<&str> = tracked
        .iter()
        .filter(|t| t.orphan)
        .map(|t| t.game_slug.as_str())
        .collect();
    if away.iter().any(|slug| slug.starts_with("emu-")) {
        for game in filegroup::games_with_rom(dir) {
            if away.contains(game.slug.as_str()) && !games.iter().any(|g| g.slug == game.slug) {
                games.push(game);
            }
        }
    }
    games.retain(|g| {
        !tracked
            .iter()
            .any(|t| !t.orphan && same_folder(Path::new(&t.local_path), Path::new(&g.path)))
    });
    games
}

/// Tracks games that keep their saves loose in one shared folder, each as a save
/// of its own ([`filegroup::loose_games`]). A game that fails does not stop the
/// rest: its error comes back with its name.
pub async fn add_loose_games(
    client: &ApiClient,
    games: Vec<filegroup::LooseGame>,
) -> Vec<(String, Result<TrackOutcome>)> {
    let mut out = Vec::with_capacity(games.len());
    for game in games {
        let processes = filegroup::players(Path::new(&game.path));
        let added = add_to_tracking(
            client,
            AddGameArgs {
                game_slug: game.slug,
                label: None,
                slot: None,
                local_path: game.path,
                display_name: Some(game.name.clone()),
                steam_app_id: None,
                preset: None,
                shared_processes: !processes.is_empty(),
                processes: (!processes.is_empty()).then_some(processes),
                name: None,
                repoint: false,
            },
        )
        .await;
        out.push((game.name, added));
    }
    out
}

/// The row [`adopt`] relieves for `save_id`: its twin on this machine, found by
/// slot (same slug and label) or, failing that, by folder.
fn adopt_twin(
    state: &CliState,
    save_id: &str,
    game_slug: &str,
    label: &str,
    local_path: &Path,
) -> Option<String> {
    state
        .saves
        .iter()
        .find(|(id, st)| id.as_str() != save_id && st.game_slug == game_slug && st.label == label)
        .map(|(id, _)| id.clone())
        .or_else(|| {
            row_for_same_folder(state, local_path)
                .filter(|id| *id != save_id)
                .map(str::to_string)
        })
}

/// The row a restore of `save_id` into `local_path` will relieve, if any, or the
/// refusal when the folder is another game's. [`adopt`]'s rule with the twin held
/// to the same slug; [`plan_home_for_restore`] says why.
fn restore_twin(
    state: &CliState,
    save_id: &str,
    game_slug: &str,
    label: &str,
    local_path: &Path,
) -> Result<Option<String>> {
    let twin = adopt_twin(state, save_id, game_slug, label, local_path);
    if let Some(row) = twin.as_deref().and_then(|id| state.saves.get(id)) {
        if row.game_slug != game_slug {
            return Err(folder_taken(row, local_path));
        }
    }
    let except: Vec<&str> = std::iter::once(save_id).chain(twin.as_deref()).collect();
    if let Some(other) = conflicting_save(state, local_path, &except) {
        return Err(folder_taken(other, local_path));
    }
    Ok(twin)
}

/// A restore destination that passed the folder rules and is not recorded yet.
///
/// [`plan_home_for_restore`] makes it before any file lands; [`Self::commit`]
/// records it once the restore went through. Recording first was tried and is
/// wrong: a restore refused halfway (a folder that is not empty, a dropped
/// connection) left the save pointing at a folder whose files were not its own,
/// and the sync service would have backed that folder up into its history.
pub struct HomeForRestore {
    save_id: String,
    local_path: PathBuf,
    /// Set when the save is new to this machine; `None` repoints its row.
    adopt: Option<AdoptArgs>,
    /// Where the server files the save. The restore needs them before the row
    /// exists: the shields come from the slug, and the desktop's safety copy
    /// uploads under both.
    pub game_slug: String,
    pub label: String,
}

/// Checks `local_path` as the folder `save_id` will live in on this machine,
/// because a restore was pointed at it: the desktop's folder picker after
/// `NEEDS_DESTINATION`, or `hoard restore --to --remember`. Writes nothing.
///
/// The row itself is written by [`adopt`], or by [`set_local_path`] when this
/// machine already tracks the save, so a restore gets the same preset, slug guard
/// and twin-row relief as linking from the Library. The desktop used to write it
/// by hand with the shape check alone, which let a restore put a second save on a
/// folder another one already watched.
///
/// One rule is narrower here than in `adopt`. `adopt` relieves any row on the same
/// folder as a twin, because in the Library that row is this very game detected
/// under another slug (`vrising` from Steam, `v-rising` from the catalog). A
/// restore destination is typed, not detected: a row there under another slug is
/// far more likely another game, and relieving it handed that game's folder, files
/// and all, to this save (caught end to end: Factorio restored with `--remember`
/// over Stardew's folder took it over). So a twin has to share the slug; anything
/// else is the usual one-folder-one-game refusal.
pub async fn plan_home_for_restore(
    client: &ApiClient,
    save_id: &str,
    local_path: &Path,
) -> Result<HomeForRestore> {
    validate_path_shape(local_path)?;
    let home = home_of_group(client, save_id, local_path)
        .await
        .map(|home| PathBuf::from(home.path));
    let local_path = home.as_deref().unwrap_or(local_path);
    let (state, _) = CliState::load_default()?;
    if let Some(row) = state.saves.get(save_id) {
        if let Some(other) = conflicting_save(&state, local_path, &[save_id]) {
            return Err(folder_taken(other, local_path));
        }
        return Ok(HomeForRestore {
            save_id: save_id.to_string(),
            local_path: local_path.to_path_buf(),
            adopt: None,
            game_slug: row.game_slug.clone(),
            label: row.label.clone(),
        });
    }

    let (game_slug, label) = server_name_of(client, save_id).await?;
    reject_degenerate_slug(&game_slug)?;
    restore_twin(&state, save_id, &game_slug, &label, local_path)?;
    Ok(HomeForRestore {
        save_id: save_id.to_string(),
        local_path: local_path.to_path_buf(),
        adopt: Some(AdoptArgs {
            save_id: save_id.to_string(),
            game_slug: game_slug.clone(),
            label: label.clone(),
            local_path: local_path.to_string_lossy().into_owned(),
        }),
        game_slug,
        label,
    })
}

impl HomeForRestore {
    /// Where the version goes: the folder that was picked, or the game's own
    /// files in it when the save is one of several there.
    pub fn local_path(&self) -> &Path {
        &self.local_path
    }

    /// Records the folder, after the restore went through. The caller then owes the
    /// sync service a reload: the watched set changed, and the service only rereads
    /// it when told.
    ///
    /// `version` is what the restore wrote and `filter` the game's upload filter.
    /// A folder adopted with the server's head in it is recorded as holding that
    /// head: left blank, the service found a folder it had never synced and
    /// uploaded it straight back, an identical version under the next number. An
    /// older version is left to go up as the next one, which is the point of
    /// restoring it.
    pub async fn commit(
        self,
        client: &ApiClient,
        version: i64,
        filter: Option<&crate::backup::SourceFilter>,
    ) -> Result<LiveReseat> {
        match self.adopt {
            None => set_local_path(&self.save_id, &self.local_path.to_string_lossy()),
            Some(args) => {
                let mut watched = adopt_at(args, self.local_path.clone())?.watched;
                let head = crate::restore::resolve_version(client, &self.save_id, None)
                    .await
                    .ok();
                if let (Some(filter), true) = (filter, head == Some(version)) {
                    if let Ok(files) = crate::backup::walk_source(&self.local_path, filter) {
                        let set_hash = format!("{}:", crate::backup::compute_set_signature(&files));
                        record_synced(&self.save_id, version, &set_hash)?;
                        watched.known_version = Some(version);
                        watched.set_hash = Some(set_hash);
                    }
                }
                Ok(LiveReseat::Attach(Box::new(watched)))
            }
        }
    }
}

/// `save_id`'s row says it holds `version`, with `set_hash` as the folder's
/// signature, as an upload or an automatic restore would have left it.
fn record_synced(save_id: &str, version: i64, set_hash: &str) -> Result<()> {
    let _writing = CliState::writing();
    let (mut state, path) = CliState::load_default()?;
    if let Some(row) = state.saves.get_mut(save_id) {
        row.last_version_num = Some(version);
        row.set_hash = Some(set_hash.to_string());
        state.save(&path)?;
    }
    Ok(())
}

/// The `(game_slug, label)` the server files a save under. Cloud mounts no
/// `GET /v1/saves/:id`, so there it comes out of the sync manifest.
async fn server_name_of(client: &ApiClient, save_id: &str) -> Result<(String, String)> {
    if client.is_cloud().await {
        let manifest = client.cloud_sync().await?;
        let entry = manifest
            .saves
            .into_iter()
            .find(|e| e.save_id == save_id)
            .with_context(|| format!("the cloud has no save {save_id}"))?;
        return Ok((entry.game_slug, entry.label));
    }
    let save = client.get_save(save_id).await?;
    Ok((save.game_slug.into_inner(), save.label))
}

fn format_optional_time(t: Option<OffsetDateTime>) -> Option<String> {
    use time::format_description::well_known::Rfc3339;
    t.and_then(|x| x.format(&Rfc3339).ok())
}

/// Fills in each non-orphan row's `local_size_bytes` by walking its folder (metadata
/// only). Orphans are left `None`.
fn fill_local_sizes(out: &mut [TrackedSave]) {
    for t in out.iter_mut() {
        if t.orphan || t.local_path.is_empty() {
            continue;
        }
        let p = Path::new(&t.local_path);
        if filegroup::folder_of(p).is_dir() {
            t.local_size_bytes = Some(dir_size_bytes(p) as i64);
        }
    }
}

/// Prunes the rows POISONED by correlation and removes them from the state. It
/// returns their `save_id`s (the caller persists and detaches them from the live
/// agent).
///
/// A phase-4 discovery's name comes from the process correlation attributed to the
/// folder, so a bad attribution tracks the save under an app's name: the jul-2026
/// report had three different apps all pointing at one game's folder. Since each
/// name gives a different slug, pruning by (slug, label) does not see them.
///
/// Only the demonstrably junk falls: a row whose slug does not pass
/// [`crate::correlation::is_game_like`] AND whose folder is already covered by
/// another row that does look like a game. Pruning by name alone would eat real
/// games, since the blacklist matches by substring, so "Hoard" or "Reaper: Tale of a
/// Pale Swordsman" would be false positives. A poisoned row that is the ONLY one for
/// its folder stays: there is nobody to give the save back to, and renaming it or
/// letting it go is the user's decision.
fn prune_poisoned_rows(state: &mut CliState) -> Vec<String> {
    let looks_like_game = |slug: &str| crate::correlation::is_game_like(slug, None);
    let rows: Vec<(String, String, PathBuf)> = state
        .saves
        .iter()
        .map(|(id, st)| (id.clone(), st.game_slug.clone(), st.local_path.clone()))
        .collect();

    let mut poisoned: Vec<String> = Vec::new();
    for (id, slug, local) in &rows {
        if looks_like_game(slug) || local.as_os_str().is_empty() {
            continue;
        }
        let covered = rows.iter().any(|(other_id, other_slug, other_local)| {
            other_id != id
                && looks_like_game(other_slug)
                && !other_local.as_os_str().is_empty()
                && crate::detection::paths_overlap(local, other_local)
        });
        if covered {
            tracing::info!(
                save_id = %id,
                slug = %slug,
                path = %local.display(),
                "library: fila con nombre de app sobre una carpeta ya rastreada por un juego; se despega"
            );
            poisoned.push(id.clone());
        }
    }
    for id in &poisoned {
        state.saves.remove(id);
    }
    poisoned.sort();
    poisoned
}

// ---- detection and automatic mode, as the service runs them

/// A detection sweep with the user's choices applied: the games they ignored left
/// out, and the folders they discarded. `deep` is the Library's slow button, never
/// the timer.
pub async fn detect_filtered<F>(deep: bool, progress: F) -> Result<DetectionReport>
where
    F: Fn(usize, usize) + Send + Sync + 'static,
{
    let (state, _) = CliState::load_default()?;
    let os = Os::current();
    let mut report = if deep {
        crate::detection::detect_all_deep(os, &state, progress).await?
    } else {
        crate::detection::detect_all(os, &state, progress).await?
    };
    crate::ai_triage::judge::after_detection(&mut report, &state).await;
    // Ignored slugs go *after* the sweep, so the walker still uses their install
    // dirs when cross-referencing other games on the same volume.
    report.games.retain(|g| !state.is_ignored(&g.slug));
    apply_excluded_paths(&mut report, &state);
    drop_other_machines_folders(&mut report);
    Ok(report)
}

/// Stores a finished sweep as the cache the Library opens with. A disk failure
/// only costs that cache, so it is logged and the report goes on.
pub fn remember_detection(report: DetectionReport) -> CachedDetection {
    let cached = CachedDetection {
        report,
        scanned_at: OffsetDateTime::now_utc(),
    };
    if let Err(e) = save_detection_to_disk_atomic(&cached) {
        tracing::warn!(error = %e, "couldn't persist detection cache");
    }
    cached
}

/// What an automatic pass does with the games a sweep found.
#[derive(Debug, Default)]
pub struct AutoTrackPlan {
    /// High confidence, untracked here, and already a row on the server from
    /// another machine: the detected folder is bound to that row instead of
    /// forking a new branch.
    pub adopt: Vec<(TrackedSave, PathBuf)>,
    /// High confidence, untracked, and new to the server.
    pub track: Vec<DetectedGame>,
    /// Untracked and below High: the engine probes them for process-to-write
    /// correlation (ADR 0020 phase 3), so a later sweep can promote them.
    pub probe: Vec<PathBuf>,
}

/// Splits a sweep's games three ways (see [`AutoTrackPlan`]) against what this
/// machine already tracks.
pub fn plan_auto_track(
    games: Vec<DetectedGame>,
    tracked: Vec<TrackedSave>,
    state: &CliState,
) -> AutoTrackPlan {
    // Slugs THIS machine actually tracks (has a local folder for). Orphan rows
    // are cloud saves from *another* machine with no local state here, and they
    // must NOT count as tracked, or the slug looks monitored and auto-track
    // skips it (the cross-device bug: detected=1, tracked=0). They're collected
    // separately so a High detection can ADOPT them instead.
    let mut tracked_slugs: HashSet<String> = HashSet::new();
    let mut tracked_paths: Vec<PathBuf> = Vec::new();
    let mut orphans_by_slug: std::collections::HashMap<String, TrackedSave> =
        std::collections::HashMap::new();
    let (locals, orphans): (Vec<&TrackedSave>, Vec<&TrackedSave>) =
        tracked.iter().partition(|t| !t.orphan);
    let twins = twin_merges(&locals, &orphans);
    for t in tracked.iter().cloned() {
        if t.orphan {
            // Prefer the "main" label when a slug has several cloud branches;
            // otherwise keep the first seen.
            match orphans_by_slug.get(&t.game_slug) {
                Some(existing) if existing.label == "main" => {}
                _ => {
                    orphans_by_slug.insert(t.game_slug.clone(), t);
                }
            }
        } else {
            if !t.local_path.is_empty() {
                tracked_paths.push(PathBuf::from(&t.local_path));
            }
            tracked_slugs.insert(t.game_slug);
        }
    }

    // The same folders with links resolved. A folder's identity is its path as
    // written, so `~/Emulation/saves/retroarch/saves` and the Flatpak folder it
    // links to are two folders to the rest of Hoard; here they must be one, or
    // one save ends up tracked twice under two paths.
    let mut tracked_real: Vec<PathBuf> = tracked_paths
        .iter()
        .filter_map(|p| filegroup::canonicalize(p).ok())
        .collect();

    let mut plan = AutoTrackPlan::default();
    for (orphan, path) in twins {
        orphans_by_slug.retain(|_, o| o.save_id != orphan.save_id);
        plan.adopt.push((orphan, path));
    }
    for g in games {
        if let Some(ps5) = g.found_paths.first().and_then(|p| anyps5::Game::of_save(p)) {
            plan_anyps5(&mut plan, g, &ps5, &tracked, state, &mut tracked_paths);
            continue;
        }
        if tracked_slugs.contains(&g.slug) || g.found_paths.is_empty() {
            continue;
        }
        if state.is_auto_declined(&g.found_paths[0]) {
            verdict::auto_track(
                &g.slug,
                &g.found_paths[0],
                "skipped: the user took this folder out while automatic mode was on",
            );
            continue;
        }
        let real = filegroup::canonicalize(&g.found_paths[0]).ok();
        // The SAME folder already tracked under ANOTHER slug is not tracked again.
        // A phase-4 discovery's name comes out of the correlation's attribution, and
        // that attribution changes between scans (ChatGPT, then opencode, then code
        // over Planet S's folder, reported Jul 2026): without this gate, every new
        // name was a new slug and the folder ended up tracked N times. The per-slug
        // guard does not see it because the slug changes.
        let overlaps = |known: &[PathBuf], path: &Path| {
            known
                .iter()
                .any(|t| crate::detection::paths_overlap(path, t))
        };
        if overlaps(&tracked_paths, &g.found_paths[0])
            || real.as_deref().is_some_and(|r| overlaps(&tracked_real, r))
        {
            verdict::auto_track(
                &g.slug,
                &g.found_paths[0],
                "skipped: this folder is already tracked under another name",
            );
            continue;
        }
        if g.confidence == Confidence::High {
            let path = g.found_paths[0].clone();
            // A folder with not one file and no row on the server: there is nothing
            // to back up or restore yet. It is left for the next scan, minutes away.
            // The path is not reserved: if another find claims it on this same pass,
            // let it.
            if auto_track_decision(&path, orphans_by_slug.contains_key(&g.slug))
                == AutoTrack::SkipEmpty
            {
                verdict::auto_track(
                    &g.slug,
                    &path,
                    "waiting: the folder is empty and the server has nothing yet",
                );
                continue;
            }
            if let Some(orphan) = orphans_by_slug.remove(&g.slug) {
                verdict::auto_track(
                    &g.slug,
                    &path,
                    "linked to the save another machine uploaded",
                );
                plan.adopt.push((orphan, path.clone()));
            } else {
                verdict::auto_track(&g.slug, &path, "tracked");
                plan.track.push(g);
            }
            // Reserves the folder within THIS scan: two different finds over the
            // same path (the same attribution churn, only inside a single report)
            // must not track it twice.
            tracked_real.extend(real);
            tracked_paths.push(path);
        } else {
            verdict::auto_track(
                &g.slug,
                &g.found_paths[0],
                &format!(
                    "not tracked on its own: {:?} confidence, only High is; left for the user to add",
                    g.confidence
                ),
            );
            plan.probe.extend(g.found_paths.iter().cloned());
        }
    }
    plan
}

/// The part of [`plan_auto_track`] for a game AnyPS5 converted. Its two folders have a
/// slot each, so they are looked at one by one: the second can show up long after the
/// first is tracked, or be the only one, and the server's row for one is never the
/// other's.
fn plan_anyps5(
    plan: &mut AutoTrackPlan,
    game: DetectedGame,
    ps5: &anyps5::Game,
    tracked: &[TrackedSave],
    state: &CliState,
    tracked_paths: &mut Vec<PathBuf>,
) {
    for (slot, path) in ps5.save_dirs() {
        let is_this =
            |t: &&TrackedSave| t.game_slug == game.slug && slots::slot_of(&t.label) == Some(slot);
        if tracked.iter().filter(|t| !t.orphan).any(|t| is_this(&t)) {
            continue;
        }
        let orphan = tracked.iter().filter(|t| t.orphan).find(is_this);
        let has_saves = game.found_paths.contains(&path);
        if !has_saves && orphan.is_none() {
            continue;
        }
        let why_not = if state.is_auto_declined(&path) || state.is_path_excluded(&path) {
            Some("skipped: the user took this folder out")
        } else if tracked_paths
            .iter()
            .any(|t| crate::detection::paths_overlap(&path, t))
        {
            Some("skipped: this folder is already tracked under another name")
        } else if game.confidence != Confidence::High {
            Some("not tracked on its own: several people play here; left for the user to add")
        } else {
            None
        };
        if let Some(why) = why_not {
            verdict::auto_track(&game.slug, &path, why);
            continue;
        }
        tracked_paths.push(path.clone());
        if let Some(orphan) = orphan {
            verdict::auto_track(
                &game.slug,
                &path,
                "linked to the save another machine uploaded",
            );
            plan.adopt.push((orphan.clone(), path));
        } else {
            verdict::auto_track(&game.slug, &path, "tracked");
            plan.track.push(DetectedGame {
                found_paths: vec![path],
                ..game.clone()
            });
        }
    }
}

/// This machine's saves that have a twin elsewhere: the same game and slot
/// tracked by another machine under another name. Each pair is merged by the
/// machine holding the save with the higher id, which switches its folder to
/// the other one; both machines apply the same rule to the same rows, so they
/// converge without talking to each other. Nothing is deleted: the save left
/// behind keeps its history in the cloud, and the merge goes through the same
/// restore as any adoption, with conflict copies for anything the two disagree
/// on.
fn twin_merges(locals: &[&TrackedSave], orphans: &[&TrackedSave]) -> Vec<(TrackedSave, PathBuf)> {
    let mut out = Vec::new();
    for local in locals {
        if local.local_path.is_empty() {
            continue;
        }
        let identity = catalog_slug(&local.game_slug, None);
        let twin = orphans
            .iter()
            .filter(|o| {
                o.game_slug != local.game_slug
                    && o.label == local.label
                    && catalog_slug(&o.game_slug, None) == identity
            })
            .min_by(|a, b| a.save_id.cmp(&b.save_id));
        let Some(twin) = twin else { continue };
        if twin.save_id >= local.save_id {
            continue;
        }
        let path = PathBuf::from(&local.local_path);
        verdict::auto_track(
            &local.game_slug,
            &path,
            &format!(
                "joining {} (same game, tracked by another machine), the save with the lower id",
                twin.game_slug
            ),
        );
        out.push(((*twin).clone(), path));
    }
    out
}

// ---- another machine's folder, seen through its disk

/// Folders found to be another machine's own save, for as long as the service
/// runs: the next automatic pass after a restart finds them again.
static OTHER_MACHINES_FOLDERS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Links to another machine's save are made on their own only on this system's
/// disks. A folder on a network share or on a disk with another system on it is
/// most likely that machine's own folder, and linking it would leave two machines
/// syncing one physical folder. When it holds every file of the save's newest
/// version it is that folder for sure, and it leaves the suggestions as well;
/// otherwise it stays a suggestion, for the user to decide.
async fn keep_own_disk_links(
    client: &ApiClient,
    adopt: Vec<(TrackedSave, PathBuf)>,
) -> Vec<(TrackedSave, PathBuf)> {
    let mut out = Vec::with_capacity(adopt.len());
    for (orphan, path) in adopt {
        let Some(disk) = crate::roots::foreign_disk(&path) else {
            out.push((orphan, path));
            continue;
        };
        let why = if mirrors_cloud_head(client, &orphan, &path).await {
            if let Ok(mut known) = OTHER_MACHINES_FOLDERS.lock() {
                if !known.contains(&path) {
                    known.push(path.clone());
                }
            }
            format!(
                "ignored: on {}, it holds the same files as the save another machine uploaded, so it is that machine's own folder",
                disk.describe()
            )
        } else {
            format!(
                "not linked on its own: on {}; left for the user to add",
                disk.describe()
            )
        };
        crate::detection::verdict::auto_track(&orphan.game_slug, &path, &why);
    }
    out
}

/// Takes out of the suggestions the folders [`keep_own_disk_links`] found to be
/// another machine's.
fn drop_other_machines_folders(report: &mut DetectionReport) {
    let Ok(known) = OTHER_MACHINES_FOLDERS.lock() else {
        return;
    };
    if known.is_empty() {
        return;
    }
    report.games.retain_mut(|g| {
        let had = g.found_paths.len();
        g.found_paths.retain(|p| !known.contains(p));
        g.path_confidences.truncate(g.found_paths.len());
        had == 0 || !g.found_paths.is_empty()
    });
}

/// Whether `path` holds the newest version of `orphan`: every file the server
/// lists, at the size it lists. Sizes and not hashes, because a save folder can
/// weigh gigabytes (Factorio's, 1.3 GB) and a different folder does not match a
/// whole listing by chance. Any failure, a self-hosted server without the route
/// included, answers no.
async fn mirrors_cloud_head(client: &ApiClient, orphan: &TrackedSave, path: &Path) -> bool {
    let Some(version) = orphan.cloud_version_num.filter(|v| *v > 0) else {
        return false;
    };
    let Ok(manifest) = client
        .cloud_version_manifest(&orphan.save_id, version, false)
        .await
    else {
        return false;
    };
    let files: Vec<(String, i64)> = manifest
        .files
        .into_iter()
        .map(|f| (f.relative_path, f.size_bytes))
        .collect();
    let root = path.to_path_buf();
    tokio::task::spawn_blocking(move || holds_every_file(&root, &files))
        .await
        .unwrap_or(false)
}

fn holds_every_file(root: &Path, files: &[(String, i64)]) -> bool {
    !files.is_empty()
        && files.iter().all(|(rel, size)| {
            std::fs::metadata(root.join(rel))
                .is_ok_and(|m| m.is_file() && i64::try_from(m.len()).is_ok_and(|len| len == *size))
        })
}

/// How an automatic pass went.
#[derive(Debug, Default)]
pub struct AutoTrackRun {
    /// Games that started being watched, adopted or new.
    pub tracked: usize,
    /// Folders for the engine to probe.
    pub probe: Vec<PathBuf>,
    /// Rows dropped from `state.json` during the pass, the listing's self-heal
    /// duplicates and the folders the AI took back: the engine has to hear about
    /// those too.
    pub pruned: Vec<String>,
    /// What the AI did on its own, for the notices.
    pub ai_tracked: Vec<AiFolder>,
    pub ai_untracked: Vec<AiFolder>,
}

/// A save the AI started tracking, or stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiFolder {
    pub save_id: String,
    pub game_slug: String,
    pub label: String,
    pub path: PathBuf,
}

impl AiFolder {
    fn tracked(save: TrackedSave, found: PathBuf) -> Self {
        Self {
            save_id: save.save_id,
            game_slug: save.game_slug,
            label: save.label,
            path: found,
        }
    }
}

/// The size cap for a catalogue folder automatic mode tracks on its own, in
/// bytes: the user's on a self-hosted server, none on Hoard One, whose plan
/// limit per save already is one. A server not probed yet is told apart by its
/// address.
fn auto_track_cap(client: &ApiClient) -> Option<u64> {
    let cloud = client
        .probed_is_cloud()
        .unwrap_or_else(|| crate::serverclass::is_cloud_host(&client.url("")));
    if cloud {
        return None;
    }
    let mb = crate::prefs::Prefs::load_default()
        .map(|(p, _)| p.auto_track_max_folder_mb)
        .unwrap_or_else(|_| crate::prefs::Prefs::default().auto_track_max_folder_mb);
    Some(mb.saturating_mul(1024 * 1024))
}

/// Whether the folder holds more than `cap` bytes, counting only until it knows.
/// A tree too big to finish counts as over: the cap decides whether a folder is
/// tracked without asking, and not knowing is a reason to ask.
fn folder_exceeds(root: &Path, cap: u64) -> bool {
    const MAX_ENTRIES: usize = 200_000;
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return true;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                if total > cap {
                    return true;
                }
            }
        }
    }
    false
}

/// Carries out an automatic pass over `games`: adopts the server's rows, tracks
/// the new ones and hands back the folders to probe. `phase(done, total)` runs
/// before each game. One game failing does not stop the rest: a single 422/409 on
/// an old server must not leave the other nine untracked. The caller tells the
/// engine afterwards, once, that `state.json` changed.
pub async fn run_auto_track(
    client: &ApiClient,
    games: Vec<DetectedGame>,
    phase: impl Fn(usize, usize),
) -> Result<AutoTrackRun> {
    let (tracked, pruned) = list_tracked(client).await?;
    let (state, _) = CliState::load_default()?;
    let ai_found: HashSet<PathBuf> = games
        .iter()
        .flat_map(|g| g.found_paths.iter().zip(&g.path_reasons))
        .filter(|(_, r)| r.starts_with(crate::ai_triage::judge::AI_REASON_PREFIX))
        .map(|(p, _)| p.clone())
        .collect();
    let mut plan = plan_auto_track(games, tracked, &state);
    // A second folder of a save is detected like any other folder with saves in
    // it, and it is already spoken for.
    let taken = crate::mirror::claimed_folders();
    if !taken.is_empty() {
        let free = |p: &Path| !taken.iter().any(|t| crate::detection::paths_overlap(p, t));
        plan.track.retain(|g| free(&g.found_paths[0]));
        plan.adopt.retain(|(_, p)| free(p));
        plan.probe.retain(|p| free(p));
    }
    plan.adopt = keep_own_disk_links(client, plan.adopt).await;
    if let Some(cap) = auto_track_cap(client) {
        plan.track.retain(|g| {
            let path = &g.found_paths[0];
            if g.catalog_exact.contains(path)
                && !crate::learned::learn_mode(path)
                && folder_exceeds(path, cap)
            {
                crate::detection::verdict::auto_track(
                    &g.slug,
                    path,
                    "not tracked on its own: bigger than the self-hosted cap (auto_track_max_folder_mb); left for the user to add",
                );
                return false;
            }
            true
        });
    }
    let total = plan.adopt.len() + plan.track.len();
    let mut run = AutoTrackRun {
        tracked: 0,
        probe: plan.probe,
        pruned,
        ..AutoTrackRun::default()
    };
    let mut done = 0;

    for (orphan, path) in plan.adopt {
        phase(done, total);
        done += 1;
        if level::is_left_to_user(&orphan.save_id, orphan.cloud_version_num, &path) {
            continue;
        }
        let found = ai_found.contains(&path).then(|| path.clone());
        let args = AdoptArgs {
            save_id: orphan.save_id.clone(),
            game_slug: orphan.game_slug.clone(),
            label: orphan.label.clone(),
            local_path: path.to_string_lossy().into_owned(),
        };
        let linked = match folder_of_the_copies(client, &args).await {
            // Removed or discarded by the user, and only the folder beside or
            // inside it was found now.
            Ok(home)
                if home != path
                    && FileGroup::of(&home).is_none()
                    && (state.is_path_excluded(&home) || state.is_auto_declined(&home)) =>
            {
                Err(WrongLevel::to_link(&path, home).into())
            }
            Ok(home) => adopt_at(args, home),
            Err(e) => Err(e),
        };
        match linked {
            Ok(outcome) => {
                run.tracked += 1;
                run.ai_tracked
                    .extend(found.map(|p| AiFolder::tracked(outcome.tracked, p)));
            }
            Err(e) if e.is::<WrongLevel>() => {
                crate::detection::verdict::auto_track(
                    &orphan.game_slug,
                    &path,
                    &format!("not linked on its own: {e}"),
                );
                level::leave_to_user(&orphan.save_id, orphan.cloud_version_num, &path);
            }
            // "server save", not "cloud": an orphan is a save the server knows
            // and this machine has not mapped, and that happens on self-hosted
            // just the same. Saying "cloud" here sent one diagnosis down the
            // wrong road in Aug 2026, with the log seeming to prove the user was
            // on Cloud when they were self-hosting.
            Err(e) => tracing::warn!(
                slug = %orphan.game_slug,
                error = %e,
                "automatic scan: couldn't adopt server-side save"
            ),
        }
    }

    for game in plan.track {
        phase(done, total);
        done += 1;
        let args = AddGameArgs {
            name: None,
            slot: None,
            repoint: false,
            game_slug: game.slug.clone(),
            label: None,
            local_path: game.found_paths[0].to_string_lossy().into_owned(),
            display_name: Some(game.display_name),
            steam_app_id: game.steam_app_id.map(|v| v as i64),
            // Auto-detected real games: derive preset/processes from the slug.
            preset: None,
            processes: None,
            // A detected game is one entry per game: its process is not shared with
            // anything else tracked.
            shared_processes: false,
        };
        let found = ai_found
            .contains(&game.found_paths[0])
            .then(|| game.found_paths[0].clone());
        match add_to_tracking_detected(client, args).await {
            Ok(outcome) => {
                run.tracked += 1;
                run.ai_tracked
                    .extend(found.map(|p| AiFolder::tracked(outcome.tracked, p)));
            }
            Err(e) => {
                tracing::warn!(slug = %game.slug, error = %e, "automatic scan: couldn't track game")
            }
        }
    }
    ai_after_auto_track(&mut run).await;
    Ok(run)
}

/// The AI's half of an automatic pass: marks what it just tracked as its own, and
/// takes back those of its own folders it no longer reads as saves.
async fn ai_after_auto_track(run: &mut AutoTrackRun) {
    if !run.ai_tracked.is_empty() {
        let marked = CliState::load_default().and_then(|(mut state, path)| {
            for save in &run.ai_tracked {
                // Where the copies say, the folder is not the AI's to take back.
                let as_found = state
                    .saves
                    .get(&save.save_id)
                    .is_none_or(|s| s.local_path == save.path);
                if as_found {
                    state.mark_ai_tracked(save.path.clone());
                }
            }
            state.save(&path)
        });
        if let Err(e) = marked {
            tracing::warn!(error = %e, "ai detector: couldn't mark the folders it tracked");
        }
    }
    let taken = tokio::task::spawn_blocking(|| {
        let (state, _) = CliState::load_default()?;
        let mut taken = Vec::new();
        for (id, path) in crate::ai_triage::judge::untrack_candidates(&state) {
            let Some(save) = state.saves.get(&id) else {
                continue;
            };
            let folder = AiFolder {
                save_id: id,
                game_slug: save.game_slug.clone(),
                label: save.label.clone(),
                path,
            };
            if crate::ai_triage::judge::take_back(&folder.save_id, &folder.path)? {
                taken.push(folder);
            }
        }
        anyhow::Ok(taken)
    })
    .await;
    match taken {
        Ok(Ok(taken)) => {
            run.pruned.extend(taken.iter().map(|f| f.save_id.clone()));
            run.ai_untracked = taken;
        }
        Ok(Err(e)) => tracing::warn!(error = %e, "ai detector: couldn't take back a folder"),
        Err(e) => tracing::warn!(error = %e, "ai detector: take-back task failed"),
    }
}

/// "Add from folder": the games inside ONE folder the user chose. It backs the
/// Library's three explicit-folder flows (the "scan folder" button, "track this
/// game with another folder" and "no save folder yet"), so pointing Hoard at a
/// place always answers the same way.
///
/// It never touches the catalogue sweep or Steam and never lands in the cache: it
/// is a one-off lookup the UI shows as "found <Game> here, track it?". The walk
/// ([`crate::detection::discover_in_folder`]) skips the periodic sweep's precision
/// gate on purpose, since the user pointing at the folder is the evidence, so a
/// save with a proprietary extension comes back like any other. Folders a tracked
/// save already covers are left out, so only new candidates show.
///
/// Synchronous filesystem work bounded by its own timeout: run it off the async
/// runtime.
pub fn scan_folder(root: &Path) -> Result<Vec<DetectedGame>> {
    anyhow::ensure!(root.is_dir(), "{} isn't a folder.", root.display());
    let (state, _) = CliState::load_default()?;
    let known: HashSet<PathBuf> = state.saves.values().map(|s| s.local_path.clone()).collect();
    // Correlation store, best-effort (empty if absent), the same as the sweep, so a
    // folder the agent has seen a game write to grades higher.
    let store = crate::correlation::CorrelationStore::default_path()
        .ok()
        .map(|p| crate::correlation::CorrelationStore::load(&p))
        .unwrap_or_default();
    let games: Vec<DetectedGame> = crate::detection::discover_in_folder(root, &store, &known)
        .into_iter()
        .map(|a| DetectedGame {
            slug: a.slug,
            display_name: a.display_name,
            found_paths: vec![a.path],
            path_confidences: vec![a.confidence],
            path_reasons: vec![a.reason],
            confidence: a.confidence,
            source: crate::detection::DetectionSource::FilesystemHeuristic,
            // Set only when the attribution landed on a catalogue entry: it is
            // what gives the modal's row a cover.
            steam_app_id: a.steam_app_id,
            install_dir: None,
            // The user pointed at the folder: the path is exactly what is there.
            needs_folder: false,
            // A loose folder resolves no catalogue entry, so there is no note to give.
            steam_cloud: false,
            catalog_exact: Vec::new(),
        })
        .collect();
    Ok(games)
}

/// What to do with a folder just detected on an automatic add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoTrack {
    /// Darla de alta ahora.
    Track,
    /// Not yet: there is not one file inside and the server has nothing for this
    /// game either, so there is nothing to back up and nothing to restore.
    SkipEmpty,
}

/// Decides whether a detected folder gets added on its own.
///
/// Tracking an empty folder backs nothing up: the engine looks at it, finds no bytes
/// and warns "nothing to back up and this save has never had a snapshot" on every
/// pass (72 times in three days in one self-hoster's log, aug-2026, over Goldberg
/// folders the game never used). Nothing is lost by waiting: the automatic scan comes
/// round again every few minutes and adds it the moment the game writes its first
/// file, which is also the first instant there was anything to keep.
///
/// The exception that matters: if the server already has that save, because another
/// machine uploaded it, the empty folder is exactly the good case, a new machine
/// waiting for a restore, and it gets added anyway.
///
/// When in doubt, add: a read error, a permission, an enormous tree, anything that
/// stops the question being answered counts as "it has content". This filter can only
/// remove noise, never watching.
pub fn auto_track_decision(path: &Path, has_server_row: bool) -> AutoTrack {
    if has_server_row || dir_has_any_file(path) {
        AutoTrack::Track
    } else {
        AutoTrack::SkipEmpty
    }
}

/// Is there at least one file in the tree? A bounded walk that stops at the first
/// one, and fail-open: when it cannot answer (permissions, a tree bigger than the
/// caps) it returns `true`.
fn dir_has_any_file(root: &Path) -> bool {
    const MAX_ENTRIES: usize = 512;
    const MAX_DEPTH: usize = 6;

    if root.is_file() {
        return true;
    }
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return true; // no se puede mirar ⇒ no se decide en contra
        };
        for entry in entries {
            let Ok(entry) = entry else { return true };
            seen += 1;
            if seen > MAX_ENTRIES {
                return true;
            }
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => {
                    if depth < MAX_DEPTH {
                        pending.push((entry.path(), depth + 1));
                    } else {
                        return true; // deeper than we look
                    }
                }
                Ok(_) => return true, // fichero (o symlink): hay contenido
                Err(_) => return true,
            }
        }
    }
    false
}

/// A row exactly as the server lists it, reduced to what reconciliation decides on.
/// It exists so the decision can be tested without a server.
#[derive(Debug, Clone)]
pub struct ServerRow {
    pub id: String,
    pub game_slug: String,
    pub label: String,
}

/// [`reconcile_with_server`]'s decision, with no IO: for each local row the server
/// does not know, the id to repoint it at, or `None` to drop it.
fn reconcile_plan(state: &CliState, server: &[ServerRow]) -> Vec<(String, Option<String>)> {
    let known: HashSet<String> = server.iter().map(|r| r.id.clone()).collect();
    let by_key: std::collections::HashMap<(&str, &str), &str> = server
        .iter()
        .map(|r| ((r.game_slug.as_str(), r.label.as_str()), r.id.as_str()))
        .collect();
    rows_unknown_to_server(state, &known)
        .into_iter()
        .filter_map(|id| {
            let row = state.saves.get(&id)?;
            let reissued = by_key
                .get(&(row.game_slug.as_str(), row.label.as_str()))
                .map(|s| s.to_string());
            Some((id, reissued))
        })
        .collect()
}

/// What [`reconcile_with_server`] did. For the log only: the state is already on disk
/// by the time this returns.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reconciliation {
    /// Rows repointed at the `save_id` the server now has for that same (game,
    /// label).
    pub relinked: usize,
    /// Filas tiradas: el servidor no sabe nada de ese juego.
    pub dropped: usize,
}

impl Reconciliation {
    pub fn changed(&self) -> bool {
        self.relinked > 0 || self.dropped > 0
    }
}

/// Heals the local state against what the server says it has. Self-hosted only; on
/// Cloud the `save_id` is minted by the client and cannot be orphaned this way, and
/// its duplicates are already pruned by `list_tracked` using the manifest.
///
/// Rebuilding the server (losing the database, migrating the stack, starting over)
/// hands out new ids for the same games. The local rows are left pointing at ids
/// that no longer exist: every upload returns 404 and retries in a loop (1,353
/// attempts in three days in the aug-2026 case), the game is not drawn in the
/// library, and on top of that it blocks its folder. Reconciling when the engine
/// starts means updating the app repairs the machine on its own, with the user
/// deleting nothing by hand.
///
/// Repoint rather than delete whenever it can: if the server has a row for the same
/// (game, label), the local row keeps its folder and its settings and only changes
/// id. The version cursor and the `set_hash` are reset because they belong to the
/// old server: the new one starts at zero, and with the `set_hash` in place the
/// first upload would be skipped as "bytes unchanged".
/// Re-keys local Cloud rows whose `save_id` drifted from the server's canonical
/// id for the same `(game_slug, label)`. Happens when another device created
/// the row first or `state.json` was rebuilt: `cas_init` resolves by
/// `(slug, label)` so uploads keep working, but the local id is absent from the
/// manifest, causing duplicate orphan rows and blind lookups. Returns the old
/// local ids that were replaced so callers can detach them from a live engine.
fn relink_cloud_ids(cli_state: &mut CliState, manifest: &crate::api::CloudManifest) -> Vec<String> {
    let mut by_key: std::collections::HashMap<(&str, &str), &str> =
        std::collections::HashMap::new();
    for entry in &manifest.saves {
        by_key.insert(
            (entry.game_slug.as_str(), entry.label.as_str()),
            entry.save_id.as_str(),
        );
    }
    let mut local_ids: Vec<String> = cli_state.saves.keys().cloned().collect();
    local_ids.sort();
    let mut relinked: Vec<(String, String)> = Vec::new();
    for local_id in local_ids {
        if manifest.saves.iter().any(|e| e.save_id == local_id) {
            continue;
        }
        let Some(st) = cli_state.saves.get(&local_id) else {
            continue;
        };
        let Some(&canonical_id) = by_key.get(&(st.game_slug.as_str(), st.label.as_str())) else {
            continue;
        };
        if canonical_id == local_id || cli_state.saves.contains_key(canonical_id) {
            continue;
        }
        relinked.push((local_id, canonical_id.to_string()));
    }
    let mut replaced = Vec::with_capacity(relinked.len());
    for (old_id, new_id) in relinked {
        if cli_state.saves.contains_key(&new_id) {
            continue;
        }
        if let Some(st) = cli_state.saves.remove(&old_id) {
            tracing::info!(
                old = %old_id,
                new = %new_id,
                slug = %st.game_slug,
                label = %st.label,
                "state: re-linked diverged cloud save_id to canonical manifest id"
            );
            cli_state.saves.insert(new_id, st);
            replaced.push(old_id);
        }
    }
    replaced
}

pub async fn reconcile_with_server(client: &ApiClient) -> Result<Reconciliation> {
    if client.is_cloud().await {
        let manifest = client.cloud_sync().await?;
        let (mut state, path) = CliState::load_default()?;
        let replaced = relink_cloud_ids(&mut state, &manifest);
        let out = Reconciliation {
            relinked: replaced.len(),
            dropped: 0,
        };
        if out.changed() {
            state.save(&path)?;
        }
        return Ok(out);
    }
    let server = client.list_saves(None).await?;
    let (mut state, path) = CliState::load_default()?;

    let rows: Vec<ServerRow> = server
        .iter()
        .map(|s| ServerRow {
            id: s.id.to_string(),
            game_slug: s.game_slug.to_string(),
            label: s.label.clone(),
        })
        .collect();

    let mut out = Reconciliation::default();
    for (id, reissued) in reconcile_plan(&state, &rows) {
        let Some(row) = state.saves.get(&id).cloned() else {
            continue;
        };
        let slug = row.game_slug.clone();
        state.saves.remove(&id);
        match reissued {
            // The server has the same game under another id, so the row is
            // relieved. If the new id was already mapped (the add's twin), this
            // overwrites once and the old one disappears just the same.
            Some(new_id) => {
                state.saves.insert(
                    new_id.clone(),
                    SaveState {
                        last_version_num: None,
                        set_hash: None,
                        ..row
                    },
                );
                tracing::info!(
                    old = %id, new = %new_id, slug = %slug,
                    "state: re-linked a save the server re-issued"
                );
                out.relinked += 1;
            }
            None => {
                tracing::info!(
                    save_id = %id, slug = %slug,
                    "state: dropped a save the server doesn't have"
                );
                out.dropped += 1;
            }
        }
    }
    if out.changed() {
        state.save(&path)?;
    }
    Ok(out)
}

/// Human-readable title for a slug: the catalogue's name when known, else the
/// slug turned into words.
pub fn display_name_for_slug(slug: &str) -> String {
    if let Some(game) = crate::catalog::game(slug) {
        return game.display_name;
    }
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---- the server, when it answers

/// How long a listing waits for the server before it shows what is on disk.
/// The folders are here; the server only adds versions and other machines'
/// rows. With the client's own 60 s the Library sat empty for a minute on a
/// network that dropped packets (Windows, 05-12-2026).
const SERVER_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// After the server did not answer, how long listings stop asking it, so each
/// page does not wait its own five seconds again.
const SERVER_QUIET: std::time::Duration = std::time::Duration::from_secs(30);
/// The least a 429 leaves the server alone, whatever wait it names.
const BUSY_MIN: std::time::Duration = std::time::Duration::from_secs(1);

struct LastAnswer {
    /// The last manifest the cloud sent, for the listings it does not answer,
    /// with the session it belongs to.
    manifest: Option<(String, crate::api::CloudManifest)>,
    failed_at: Option<std::time::Instant>,
    /// Until when the server asked to be left alone (a 429). It answered, so
    /// its last word stands meanwhile and the window is not told it is waiting
    /// for the connection. Hopping between sections fast, each visit to the
    /// Collection asked for the manifest, the budget said "again in 2 s", and
    /// that was taken as no answer: 30 s of "waiting for the connection" with
    /// the server right there (Windows, 12-12-2026).
    busy_until: Option<std::time::Instant>,
}

static LAST_ANSWER: std::sync::Mutex<LastAnswer> = std::sync::Mutex::new(LastAnswer {
    manifest: None,
    failed_at: None,
    busy_until: None,
});

fn last_answer() -> std::sync::MutexGuard<'static, LastAnswer> {
    LAST_ANSWER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The server's answer within [`SERVER_WAIT`], or `None` when it failed, took
/// longer, or failed a moment ago.
async fn from_server<T>(
    what: &str,
    ask: impl std::future::Future<Output = Result<T>>,
) -> Option<T> {
    {
        let last = last_answer();
        let quiet = last.failed_at.is_some_and(|t| t.elapsed() < SERVER_QUIET);
        let busy = last
            .busy_until
            .is_some_and(|t| std::time::Instant::now() < t);
        if quiet || busy {
            return None;
        }
    }
    let err = match tokio::time::timeout(SERVER_WAIT, ask).await {
        Ok(Ok(v)) => {
            let mut last = last_answer();
            last.failed_at = None;
            last.busy_until = None;
            return Some(v);
        }
        Ok(Err(e)) => {
            if let Some(wait) = retry_after(&e) {
                tracing::info!(
                    what,
                    wait_s = wait.as_secs(),
                    "library: the server asked to slow down; listing with its last word"
                );
                let mut last = last_answer();
                last.failed_at = None;
                last.busy_until =
                    Some(std::time::Instant::now() + wait.clamp(BUSY_MIN, SERVER_QUIET));
                return None;
            }
            format!("{e:#}")
        }
        Err(_) => format!("no answer in {} s", SERVER_WAIT.as_secs()),
    };
    tracing::warn!(what, error = %err, "library: listing what is on disk without the server");
    last_answer().failed_at = Some(std::time::Instant::now());
    None
}

/// The wait a 429 names, anywhere in the error's chain.
fn retry_after(e: &anyhow::Error) -> Option<std::time::Duration> {
    e.chain()
        .find_map(|c| c.downcast_ref::<crate::api::ApiError>())
        .and_then(|api| match api {
            crate::api::ApiError::RateLimited {
                retry_after_seconds,
                ..
            } => Some(std::time::Duration::from_secs(u64::from(
                *retry_after_seconds,
            ))),
            _ => None,
        })
}

/// Cloud or self-hosted, without the network when the probe cannot answer:
/// the session in use says which.
async fn is_cloud(client: &ApiClient) -> bool {
    if let Some(known) = client.probed_is_cloud() {
        return known;
    }
    let session = crate::state::current_context_id().starts_with("cloud-");
    let probed = from_server("health", async { Ok(client.server_mode().await) }).await;
    match probed.flatten() {
        Some(mode) => mode == "cloud",
        None => session,
    }
}

/// The last manifest of the session in use, if the cloud sent one.
fn last_manifest() -> Option<crate::api::CloudManifest> {
    let ctx = crate::state::current_context_id();
    last_answer()
        .manifest
        .clone()
        .filter(|(c, _)| *c == ctx)
        .map(|(_, m)| m)
}

/// The rows on this machine. With a manifest, versions, sizes and the last
/// backup are the cloud's; without one, the last backup is this machine's.
fn rows_here(
    cli_state: &CliState,
    manifest: Option<&crate::api::CloudManifest>,
) -> Vec<TrackedSave> {
    cli_state
        .saves
        .iter()
        .map(|(id, st)| {
            let entry = manifest.and_then(|m| m.saves.iter().find(|e| &e.save_id == id));
            TrackedSave {
                save_id: id.clone(),
                game_slug: st.game_slug.clone(),
                name: slots::name_of(&st.label).map(str::to_string),
                slot: slots::slot_of(&st.label),
                label: st.label.clone(),
                local_path: st.local_path.to_string_lossy().into_owned(),
                cloud_version_num: entry.map(|e| e.latest_version_num),
                local_version_num: st.last_version_num,
                // Manifest `updated_at` bumps on every committed upload, so it
                // doubles as "last backup" for cloud rows (the panel sorts on it).
                last_backup_at: match manifest {
                    Some(_) => entry.map(|e| e.updated_at.clone()),
                    None => format_optional_time(st.last_backup_at),
                },
                paused: st.paused,
                left_to_steam: st.left_to_steam,
                total_size_bytes: entry.map(|e| e.latest_size_bytes).unwrap_or(0),
                orphan: false,
                local_size_bytes: None,
                preset: st.preset.clone(),
                allow_device_local: st.allow_device_local,
                backup_on_close: st.backup_on_close,
            }
        })
        .collect()
}

/// What [`list_tracked`] shows without the server, for when there is not even
/// a client to ask with: signed in, but the token could not be renewed
/// offline. Changes nothing.
pub fn list_local() -> Result<Vec<TrackedSave>> {
    let (cli_state, _) = CliState::load_default()?;
    let mut out = rows_here(&cli_state, last_manifest().as_ref());
    fill_local_sizes(&mut out);
    Ok(out)
}

/// [`list_local`] without the folder sizes: what the window draws the moment
/// it opens, before anything else has answered. Walking every folder to size
/// it is the one slow step on this road, and the full listing brings the sizes
/// a moment later.
pub fn list_local_unsized() -> Result<Vec<TrackedSave>> {
    let (cli_state, _) = CliState::load_default()?;
    Ok(rows_here(&cli_state, last_manifest().as_ref()))
}

/// Whether the last listing that asked the server got its answer. `false` from
/// one it left unanswered until one it answers: the window then says it is
/// waiting for the connection, instead of drawing the games that live only in
/// the cloud as gone.
pub fn server_answered() -> bool {
    let last = last_answer();
    if last.failed_at.is_some() {
        return false;
    }
    // Busy, it is there: what it last said stands, if it said anything to this
    // session. With nothing yet, the cloud's own games would be missing, so the
    // window waits, as it would for a server not answering.
    last.busy_until.is_none()
        || last
            .manifest
            .as_ref()
            .is_some_and(|(ctx, _)| *ctx == crate::state::current_context_id())
}

/// Lists the saves Hoard tracks for the signed-in user. The server decides
/// `latest_version_num`; the local path comes from `CliState`. It also returns the
/// "losing" `save_id`s that were pruned (duplicates or poisoned ones) so the
/// frontend can detach them from the live agent.
///
/// Without an answer from the server in a few seconds it lists what is on disk,
/// with what the cloud said last, and changes nothing: pruning and relabelling
/// need the server's word of now.
pub async fn list_tracked(client: &ApiClient) -> Result<(Vec<TrackedSave>, Vec<String>)> {
    let mut detached: Vec<String> = Vec::new();

    if is_cloud(client).await {
        let fresh = from_server("cloud manifest", client.cloud_sync()).await;
        if let Some(m) = &fresh {
            last_answer().manifest = Some((crate::state::current_context_id(), m.clone()));
        }
        let (mut cli_state, path) = CliState::load_default()?;

        if let Some(manifest) = &fresh {
            // Self-healing duplicate rows: cloud forces one per (slug, label). The
            // winner is the one with an uploaded version (in the manifest), then the one
            // with a local folder.
            let score = |id: &str, local: &Path| -> u8 {
                let in_manifest = manifest.saves.iter().any(|e| e.save_id == id) as u8;
                let exists = local.exists() as u8;
                in_manifest * 2 + exists
            };
            // Walked in id ORDER: a HashMap's is not, so on a tie every listing pruned
            // a different row and the churn never ended. With a fixed order the lowest
            // id always wins.
            let mut rows: Vec<(String, String, String, PathBuf)> = cli_state
                .saves
                .iter()
                .map(|(id, st)| {
                    (
                        id.clone(),
                        st.game_slug.clone(),
                        st.label.clone(),
                        st.local_path.clone(),
                    )
                })
                .collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));

            let mut winners: std::collections::HashMap<(String, String), (String, u8)> =
                std::collections::HashMap::new();
            let mut losers: Vec<String> = Vec::new();
            for (id, slug, label, local) in &rows {
                let key = (slug.clone(), label.clone());
                let s = score(id, local);
                match winners.get(&key) {
                    None => {
                        winners.insert(key, (id.clone(), s));
                    }
                    Some((cur_id, cur_s)) => {
                        if s > *cur_s {
                            losers.push(cur_id.clone());
                            winners.insert(key, (id.clone(), s));
                        } else {
                            losers.push(id.clone());
                        }
                    }
                }
            }
            for id in &losers {
                cli_state.saves.remove(id);
            }
            losers.extend(prune_poisoned_rows(&mut cli_state));
            losers.extend(relink_cloud_ids(&mut cli_state, manifest));
            if !losers.is_empty() {
                cli_state.save(&path)?;
                detached = losers;
            }

            // The server's label wins over the local copy. A rename travels through the
            // row, so a machine that keeps its old copy uploads under the old label, the
            // server UPSERTs on (user, slug, label) and the save forks in two, one row
            // per machine, each with half the history. Renaming was rare enough for this
            // to stay hidden; naming a folder makes it routine.
            let mut relabelled = false;
            for (id, st) in cli_state.saves.iter_mut() {
                let Some(entry) = manifest.saves.iter().find(|e| &e.save_id == id) else {
                    continue;
                };
                if st.label != entry.label {
                    tracing::info!(
                        save_id = %id, from = %st.label, to = %entry.label,
                        "adopting the server's label for this save"
                    );
                    st.label = entry.label.clone();
                    relabelled = true;
                }
            }
            if relabelled {
                cli_state.save(&path)?;
            }
        }

        let manifest = fresh.or_else(last_manifest);
        let mut out = rows_here(&cli_state, manifest.as_ref());

        // Cross-device visibility: a save uploaded from ANOTHER machine lives in the
        // manifest with no local row here. Emit it as an orphan so the user can adopt
        // or restore it.
        for entry in manifest.iter().flat_map(|m| &m.saves) {
            if cli_state.saves.contains_key(&entry.save_id) {
                continue;
            }
            out.push(TrackedSave {
                save_id: entry.save_id.clone(),
                game_slug: entry.game_slug.clone(),
                name: slots::name_of(&entry.label).map(str::to_string),
                slot: slots::slot_of(&entry.label),
                label: entry.label.clone(),
                local_path: String::new(),
                cloud_version_num: Some(entry.latest_version_num),
                local_version_num: None,
                last_backup_at: Some(entry.updated_at.clone()),
                total_size_bytes: entry.latest_size_bytes,
                paused: false,
                left_to_steam: false,
                orphan: true,
                local_size_bytes: None,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
            });
        }
        fill_local_sizes(&mut out);
        return Ok((out, detached));
    }

    // Self-hosted: the server lists every row; we enrich with CliState.
    let listed = from_server("saves", client.list_saves(None)).await;
    let (mut cli_state, state_path) = CliState::load_default()?;
    let Some(saves) = listed else {
        let mut out = rows_here(&cli_state, None);
        fill_local_sizes(&mut out);
        return Ok((out, detached));
    };
    // Pruning by (slug, label) is cloud-only (the manifest is its arbiter), but
    // pruning poisoned rows needs no cloud: its arbiters are the name and the folder.
    // A self-hoster suffers the same attribution churn.
    let mut pruned = prune_poisoned_rows(&mut cli_state);
    // And the pruning cloud did with its manifest, here with the server's list: an id
    // that is not on it is worthless, since it cannot be uploaded (404) and is not
    // drawn, and it still blocks its folder. The library is the only place that row
    // can disappear on its own.
    let known: HashSet<String> = saves.iter().map(|s| s.id.to_string()).collect();
    let unknown = rows_unknown_to_server(&cli_state, &known);
    if !unknown.is_empty() {
        tracing::warn!(
            count = unknown.len(),
            "pruning tracked rows the server doesn't know about"
        );
    }
    for id in &unknown {
        cli_state.saves.remove(id);
    }
    pruned.extend(unknown);
    if !pruned.is_empty() {
        cli_state.save(&state_path)?;
        detached = pruned;
    }
    let mut out = Vec::with_capacity(saves.len());
    for s in saves {
        match cli_state.saves.get(s.id.as_str()) {
            Some(st) => out.push(TrackedSave {
                save_id: s.id.into_inner(),
                game_slug: s.game_slug.into_inner(),
                name: slots::name_of(&s.label).map(str::to_string),
                slot: slots::slot_of(&s.label),
                label: s.label,
                local_path: st.local_path.to_string_lossy().into_owned(),
                cloud_version_num: s.latest_version_num,
                local_version_num: st.last_version_num,
                last_backup_at: format_optional_time(Some(s.updated_at)),
                paused: st.paused,
                left_to_steam: st.left_to_steam,
                total_size_bytes: s.total_size_bytes.unwrap_or(0),
                orphan: false,
                local_size_bytes: None,
                preset: st.preset.clone(),
                allow_device_local: st.allow_device_local,
                backup_on_close: st.backup_on_close,
            }),
            None => out.push(TrackedSave {
                save_id: s.id.into_inner(),
                game_slug: s.game_slug.into_inner(),
                name: slots::name_of(&s.label).map(str::to_string),
                slot: slots::slot_of(&s.label),
                label: s.label,
                local_path: String::new(),
                cloud_version_num: s.latest_version_num,
                local_version_num: None,
                last_backup_at: format_optional_time(Some(s.updated_at)),
                paused: false,
                left_to_steam: false,
                total_size_bytes: s.total_size_bytes.unwrap_or(0),
                orphan: true,
                local_size_bytes: None,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
            }),
        }
    }
    fill_local_sizes(&mut out);
    Ok((out, detached))
}

/// Renames a save's label on the server and in the local state. A 409 (another save
/// of the same game already uses that label) comes up as `ApiError::Conflict` so the
/// frontend can show the localised message. It returns the row plus the
/// `WatchedSave` to re-attach (the label is part of the upload key), or `None` when
/// there is no local path.
/// Name (or un-name) a folder without touching its number.
///
/// The number is what pairs this folder with the same one on the other
/// machines, so it is never up for editing as text: this recomposes the label
/// around the slot the save already has. Letting the user type the whole label
/// is what made naming a slot `"2 - Mods"` silently drop it out of slot 2.
pub async fn set_slot_name(
    client: &ApiClient,
    save_id: &str,
    name: Option<&str>,
) -> Result<(TrackedSave, Option<WatchedSave>)> {
    let current = local_label(save_id)?;
    let label = match slots::slot_of(&current) {
        // A free-form label from before slots existed has no number to preserve;
        // naming it is still just a rename.
        None => slots::sanitise_name(name.unwrap_or_default()),
        Some(slot) => slots::label_for(slot, name),
    };
    if label.trim().is_empty() {
        anyhow::bail!("Name can't be empty on a save that has no slot number.");
    }
    rename_label(client, save_id, &label).await
}

/// The error the UI turns into "that number is already in use". It carries the number
/// so it can offer linking to it instead: on the machine that owns it that is a
/// different folder; in the cloud, it is the folder to pair with.
pub const ERR_SLOT_TAKEN: &str = "slot_taken";

/// Move a folder to another number, keeping whatever name it has.
///
/// Renumbering is how a folder that came out as 3 on the second machine gets
/// paired with the 2 on the first. It only works while the target number is
/// free: if the other machine already has a 2, the row for it already exists in
/// the cloud and *that* row is the one to join: a rename would only collide
/// with it (409 on `UNIQUE(user_id, game_slug, label)`), and joining it means
/// adopting its history, not renaming into its name.
pub async fn renumber(
    client: &ApiClient,
    save_id: &str,
    slot: u32,
) -> Result<(TrackedSave, Option<WatchedSave>)> {
    let current = local_label(save_id)?;
    if slots::slot_of(&current) == Some(slot) {
        anyhow::bail!("That folder is already number {slot}.");
    }
    let label = slots::label_for(slot, slots::name_of(&current));
    match rename_label(client, save_id, &label).await {
        Err(e) if is_conflict(&e) => anyhow::bail!("{ERR_SLOT_TAKEN}:{slot}"),
        other => other,
    }
}

fn local_label(save_id: &str) -> Result<String> {
    let (state, _) = CliState::load_default()?;
    state
        .saves
        .get(save_id)
        .map(|st| st.label.clone())
        .context("This save isn't tracked on this machine; link a local folder before renaming it.")
}

fn is_conflict(e: &anyhow::Error) -> bool {
    e.downcast_ref::<crate::api::ApiError>()
        .is_some_and(|api| matches!(api, crate::api::ApiError::Conflict(_)))
}

pub async fn rename_label(
    client: &ApiClient,
    save_id: &str,
    new_label: &str,
) -> Result<(TrackedSave, Option<WatchedSave>)> {
    let trimmed = new_label.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Label can't be empty.");
    }
    let updated = client.rename_save_label(save_id, trimmed).await?;

    let (mut cli_state, path) = CliState::load_default()?;
    let (
        local_path_string,
        preset,
        processes,
        shared_processes,
        local_cursor,
        allow_device_local,
        backup_on_close,
    ) = if let Some(entry) = cli_state.saves.get_mut(save_id) {
        entry.label = updated.label.clone();
        (
            entry.local_path.to_string_lossy().into_owned(),
            entry.preset.clone(),
            entry.processes.clone(),
            entry.shared_processes,
            entry.last_version_num,
            entry.allow_device_local,
            entry.backup_on_close,
        )
    } else {
        (String::new(), None, Vec::new(), false, None, None, None)
    };
    cli_state.save(&path)?;

    let watched = (!local_path_string.is_empty()).then(|| {
        watched_save_from(
            updated.id.to_string(),
            updated.game_slug.to_string(),
            updated.game_slug.to_string(),
            updated.label.clone(),
            PathBuf::from(&local_path_string),
            preset.as_deref(),
            processes,
            shared_processes,
            allow_device_local,
            backup_on_close,
        )
    });

    Ok((
        TrackedSave {
            save_id: updated.id.into_inner(),
            game_slug: updated.game_slug.into_inner(),
            name: slots::name_of(&updated.label).map(str::to_string),
            slot: slots::slot_of(&updated.label),
            label: updated.label,
            local_path: local_path_string,
            cloud_version_num: updated.latest_version_num,
            local_version_num: local_cursor,
            last_backup_at: None,
            paused: false,
            left_to_steam: false,
            total_size_bytes: updated.total_size_bytes.unwrap_or(0),
            orphan: false,
            local_size_bytes: None,
            preset,
            allow_device_local,
            backup_on_close,
        },
        watched,
    ))
}

/// Stops tracking a save: it deletes the local row and leaves the server's data
/// intact. The frontend detaches the save from the live agent.
pub fn untrack(save_id: &str) -> Result<()> {
    let (mut cli_state, path) = CliState::load_default()?;
    let dropped = cli_state.saves.remove(save_id);
    if let Some(save) = &dropped {
        decline_if_automatic(&mut cli_state, &save.local_path);
    }
    cli_state.save(&path)?;
    // A contradiction: the pipeline proposed this folder and the user threw it out.
    if let Some(save) = dropped {
        crate::telemetry::untracked(&save.game_slug, &save.local_path);
    }
    Ok(())
}

/// Blacklist a game **and stop tracking it here**, in one state write.
///
/// Blacklisting used to be detection-only: the slug was filtered out of every
/// future scan while the save it named went on being watched, synced and
/// counted as playing. That reads as a bug from the outside: a user whose
/// library had a bogus game blacklisted it, saw nothing change, and had no way
/// to tell that the row doing the damage was a *tracked* one, not a detected
/// one. So the blacklist now means what people take it to mean: this game is
/// not to be watched on this machine. Its hours stop too ([`CliState::uncounted`]);
/// the ones it already has stay in the statistics.
///
/// Server data is untouched, exactly like [`untrack`]: the snapshots stay, the
/// row can be re-tracked from the Library, and [`unignore_slug`] puts the game
/// back in front of detection. Returns the ids that stopped being tracked so
/// the caller can detach them from the live engine.
pub fn ignore_slug(slug: &str) -> Result<Vec<String>> {
    let slug = slug.trim();
    if slug.is_empty() {
        anyhow::bail!("slug is empty");
    }
    let (mut cli_state, path) = CliState::load_default()?;
    let dropped = ignore_slug_in_state(&mut cli_state, slug);
    cli_state.save(&path)?;

    for (_, save) in &dropped {
        // Same denial `untrack` records: the pipeline proposed this folder and
        // the user threw it out.
        crate::telemetry::untracked(&save.game_slug, &save.local_path);
    }
    Ok(dropped.into_iter().map(|(id, _)| id).collect())
}

/// The state mutation behind [`ignore_slug`], split out so it can be tested
/// without a state file on disk. Returns the rows it dropped.
fn ignore_slug_in_state(
    cli_state: &mut CliState,
    slug: &str,
) -> Vec<(String, crate::state::SaveState)> {
    cli_state.add_ignored_slug(slug.to_string());

    let dropped: Vec<(String, crate::state::SaveState)> = cli_state
        .saves
        .iter()
        .filter(|(_, save)| save.game_slug == slug)
        .map(|(id, save)| (id.clone(), save.clone()))
        .collect();
    for (id, _) in &dropped {
        cli_state.saves.remove(id);
    }
    // The override is what would bounce a re-add straight back to the folder
    // the user just rejected, so it goes with the row.
    if !dropped.is_empty() {
        cli_state.clear_manual_path(slug);
    }
    dropped
}

/// Undo [`ignore_slug`]: the next scan offers the game again. The saves it
/// untracked are **not** restored, since re-tracking is the user's call, and the
/// Library offers the game as soon as detection sees it.
pub fn unignore_slug(slug: &str) -> Result<()> {
    let slug = slug.trim();
    if slug.is_empty() {
        anyhow::bail!("slug is empty");
    }
    let (mut cli_state, path) = CliState::load_default()?;
    cli_state.remove_ignored_slug(slug);
    cli_state.save(&path)?;
    Ok(())
}

/// A hard delete: it removes the row and every snapshot from the server AND purges
/// the local state, the `manual_paths` override included, so a re-add does not bounce
/// back to the bad folder. The frontend detaches the save from the live agent.
pub async fn delete_completely(client: &ApiClient, save_id: &str) -> Result<()> {
    client.delete_save(save_id).await?;
    let (mut cli_state, path) = CliState::load_default()?;
    if let Some(save) = cli_state.saves.remove(save_id) {
        cli_state.clear_manual_path(&save.game_slug);
        decline_if_automatic(&mut cli_state, &save.local_path);
    }
    cli_state.save(&path)?;
    Ok(())
}

/// With automatic mode on, a folder the user takes out stays out: the next pass
/// would otherwise track it again (see [`CliState::auto_declined`]). With it off
/// nothing adds games on its own, so there is nothing to hold back.
fn decline_if_automatic(cli_state: &mut CliState, local_path: &Path) {
    if local_path.as_os_str().is_empty() {
        return;
    }
    if crate::prefs::Prefs::load_default().is_ok_and(|(prefs, _)| prefs.automatic_mode) {
        tracing::info!(
            path = %local_path.display(),
            "automatic mode will not add this folder again on its own"
        );
        cli_state.decline_auto_track(local_path.to_path_buf());
    }
}

// ---- ajustes por-save (pausa / preset / ruta) ------------------------------

/// What the frontend should do with the LIVE agent after a settings change. The
/// business logic (mutating the state) has already been done by the function; the
/// desktop translates this into an attach or detach on its in-process agent. The CLI
/// ignores it: a daemon in another process picks the change up on its next start.
pub enum LiveReseat {
    /// Deja de vigilar este `save_id`.
    Detach(String),
    /// Start watching with this `WatchedSave` (with no detach first).
    Attach(Box<WatchedSave>),
    /// Detach `save_id` and re-attach it with the fresh `WatchedSave`.
    Reseat(String, Box<WatchedSave>),
    /// Nothing to do (a paused save, say: the agent is not watching it anyway).
    Noop,
}

/// Builds a fresh `WatchedSave` from a `SaveState` snapshot (a reseat after editing
/// settings). It carries the persisted process pins over so a re-attached emulator
/// keeps its detection without waiting for a restart.
fn watched_from_snapshot(save_id: String, s: &SaveState) -> WatchedSave {
    watched_save_from(
        save_id,
        s.game_slug.clone(),
        s.game_slug.clone(),
        s.label.clone(),
        s.local_path.clone(),
        s.preset.as_deref(),
        s.processes.clone(),
        s.shared_processes,
        s.allow_device_local,
        s.backup_on_close,
    )
}

/// Pauses or resumes watching a save. A paused one stays in the list but the agent
/// does not touch it (reorganising files, modding without noisy backups).
pub fn set_paused(save_id: &str, paused: bool) -> Result<LiveReseat> {
    let (mut cli_state, path) = CliState::load_default()?;
    crate::steam_saves::pressed_by_hand(&mut cli_state, save_id, paused);
    let entry = cli_state
        .saves
        .get_mut(save_id)
        // Cloud-only rows reach this with an id that is not in `state.json`
        // (see `set_allow_device_local`): nothing to pause here, and the
        // message says what to do instead of naming an internal fact.
        .context(
            "This save isn't tracked on this machine; link a local folder before pausing it.",
        )?;
    entry.paused = paused;
    let snapshot = entry.clone();
    cli_state.save(&path)?;

    Ok(if paused {
        LiveReseat::Detach(save_id.to_string())
    } else {
        LiveReseat::Attach(Box::new(watched_from_snapshot(
            save_id.to_string(),
            &snapshot,
        )))
    })
}

/// When this save backs up: once its game closes (`Some(true)`), each time the
/// game saves (`Some(false)`), or as the global setting says (`None`).
pub fn set_backup_on_close(save_id: &str, on_close: Option<bool>) -> Result<LiveReseat> {
    let (mut cli_state, path) = CliState::load_default()?;
    let entry = cli_state.saves.get_mut(save_id).context(
        "This save isn't tracked on this machine; link a local folder before choosing when it backs up.",
    )?;
    entry.backup_on_close = on_close;
    let snapshot = entry.clone();
    cli_state.save(&path)?;

    Ok(if snapshot.paused {
        LiveReseat::Noop
    } else {
        LiveReseat::Reseat(
            save_id.to_string(),
            Box::new(watched_from_snapshot(save_id.to_string(), &snapshot)),
        )
    })
}

/// Pins, or clears, a save's sync preset. `None` or `"standard"` clears the override
/// back to the global defaults. It reseats the agent so the new policy (interval,
/// debounce, restore) applies at once, unless it is paused.
pub fn set_preset(save_id: &str, preset: Option<String>) -> Result<LiveReseat> {
    // Normalise: empty or "standard" means no override.
    let preset = preset.filter(|p| !p.is_empty() && p != presets::PRESET_STANDARD);
    if let Some(p) = &preset {
        if !presets::ALL_PRESETS.contains(&p.as_str()) {
            anyhow::bail!("Unknown preset '{p}'.");
        }
    }

    let (mut cli_state, path) = CliState::load_default()?;
    let entry = cli_state.saves.get_mut(save_id).context(
        "This save isn't tracked on this machine; link a local folder before setting a preset.",
    )?;
    entry.preset = preset;
    let snapshot = entry.clone();
    cli_state.save(&path)?;

    Ok(if snapshot.paused {
        LiveReseat::Noop
    } else {
        LiveReseat::Reseat(
            save_id.to_string(),
            Box::new(watched_from_snapshot(save_id.to_string(), &snapshot)),
        )
    })
}

/// Decides, for this game, whether a restore writes its config
/// (`FileClass::DeviceLocal`) or lets it through.
///
/// `None` puts the save back to "undecided": it is not written and the restore dialog
/// asks again every time. See [`crate::state::SaveState::allow_device_local`].
/// Writes the decision onto every row of `slug` and returns one **live**
/// (non-paused) row to reseat, if there is one.
///
/// Split out of [`set_allow_device_local`] because that one enters through
/// `CliState::load_default()`, which reads the user's real paths and takes no
/// override: without this seam there is no way to test the per-game spread.
///
/// A paused save is not in the agent, so there is nothing to reseat: it
/// re-reads the state when it resumes, same as `set_preset`. One live row is
/// enough to make the engine reload all of them.
fn spread_allow_device_local(
    cli_state: &mut CliState,
    slug: &str,
    allow: Option<bool>,
) -> Option<(String, SaveState)> {
    let ids: Vec<String> = cli_state
        .saves
        .iter()
        .filter(|(_, s)| s.game_slug == slug)
        .map(|(id, _)| id.clone())
        .collect();

    let mut live: Option<(String, SaveState)> = None;
    for id in &ids {
        let Some(entry) = cli_state.saves.get_mut(id) else {
            continue;
        };
        entry.allow_device_local = allow;
        if !entry.paused && live.is_none() {
            live = Some((id.clone(), entry.clone()));
        }
    }
    live
}

pub fn set_allow_device_local(save_id: &str, allow: Option<bool>) -> Result<LiveReseat> {
    let (mut cli_state, path) = CliState::load_default()?;
    let slug = cli_state
        .saves
        .get(save_id)
        // A cloud-only row reaches this point with an id that is not in
        // `state.json`. That is not user error: this machine simply has no
        // folder to apply the decision to, and the message says so.
        .context(
            "This game isn't tracked on this machine; link a local folder before choosing this.",
        )?
        .game_slug
        .clone();

    // The decision belongs to **the game**, not the folder. The question it
    // answers (does this game's config carry this monitor's resolution, or does
    // it carry the save inside?) has one answer per title, so a game with two
    // tracked folders cannot have two. Answering it on one and leaving the other
    // asking would be the same old trap: the user believes they already said it,
    // and the second folder's automatic restore writes them nothing.
    //
    // It is still stored **row by row** rather than in a per-slug table, because
    // the slug is NOT stable identity (the same game arrives as `vrising` from
    // Steam and `v-rising` from the catalog); the folder is. The slug is only
    // used here to group at the moment of the click.
    let live = spread_allow_device_local(&mut cli_state, &slug, allow);
    cli_state.save(&path)?;

    Ok(match live {
        Some((id, snapshot)) => {
            LiveReseat::Reseat(id.clone(), Box::new(watched_from_snapshot(id, &snapshot)))
        }
        None => LiveReseat::Noop,
    })
}

/// Replaces what the "File types" panel ticked for one tracked folder on this
/// machine ([`crate::filerules`]) and returns the row to reseat, so the next
/// backup follows at once.
///
/// A game set to "restore settings: yes" before the panel existed is shown with
/// its config ticked, and saving the panel moves that answer into the rule:
/// from then on a type crosses only where both machines ticked it. Only this
/// folder's row lets go of it.
pub fn set_file_rules(
    save_id: &str,
    rules: hoard_core::kernel::fileclass::FileRules,
) -> Result<LiveReseat> {
    let (mut cli_state, path) = CliState::load_default()?;
    let entry = cli_state.saves.get_mut(save_id).context(
        "This game isn't tracked on this machine; link a local folder before choosing this.",
    )?;
    crate::filerules::set(Path::new(&entry.local_path), rules)?;
    if entry.allow_device_local == Some(true) {
        entry.allow_device_local = None;
    }
    let snapshot = entry.clone();
    cli_state.save(&path)?;
    Ok(if snapshot.paused {
        LiveReseat::Noop
    } else {
        LiveReseat::Reseat(
            save_id.to_string(),
            Box::new(watched_from_snapshot(save_id.to_string(), &snapshot)),
        )
    })
}

/// Changes a save's local path (the user moved the folder: reinstalled on another
/// disk, went from Steam to GOG). It creates the folder when missing and reseats the
/// watcher on the new location.
pub fn set_local_path(save_id: &str, new_path: &str) -> Result<LiveReseat> {
    let path_buf = PathBuf::from(new_path.trim());
    if path_buf.as_os_str().is_empty() {
        anyhow::bail!("Path can't be empty.");
    }
    let (mut cli_state, path) = CliState::load_default()?;
    // Moving a game that shares its folder moves its files, not the folder: a
    // plain folder here keeps the name, or the save would swallow its new
    // neighbours.
    let path_buf = match cli_state
        .saves
        .get(save_id)
        .and_then(|s| FileGroup::of(&s.local_path))
    {
        Some(group) if FileGroup::of(&path_buf).is_none() && !path_buf.is_file() => FileGroup {
            dir: path_buf,
            ..group
        }
        .path(),
        _ => path_buf,
    };
    validate_folder(&path_buf, &[save_id])?;

    let entry = cli_state
        .saves
        .get_mut(save_id)
        // A cloud-only row has no entry to repoint. Restoring a version, or
        // linking it from the Library, is what creates one, so say that
        // rather than reporting the absence as if it were an error.
        .context(
            "This save isn't tracked on this machine; restore a version or link it from the Library to give it a folder here.",
        )?;
    let previous = std::mem::replace(&mut entry.local_path, path_buf);
    let snapshot = entry.clone();
    cli_state.save(&path)?;

    // From where to where: the contradiction that teaches the most, because it
    // carries the right answer as well as the mistake. It only counts when the path
    // really changed.
    if previous != snapshot.local_path {
        crate::telemetry::repointed(&snapshot.game_slug, &previous, &snapshot.local_path);
        crate::mirror::forget_signatures(save_id);
    }

    // Always detach; only re-attach when it is not paused.
    Ok(if snapshot.paused {
        LiveReseat::Detach(save_id.to_string())
    } else {
        LiveReseat::Reseat(
            save_id.to_string(),
            Box::new(watched_from_snapshot(save_id.to_string(), &snapshot)),
        )
    })
}

/// Whether `save` can leave its folder for `home` with nobody asked.
fn can_follow(state: &CliState, save: &WatchedSave, home: &Path) -> bool {
    let from = &save.local_path;
    // The user may have pointed it elsewhere while the version was downloading.
    let Some(row) = state
        .saves
        .get(&save.save_id)
        .filter(|r| r.local_path == *from)
    else {
        return false;
    };
    // Widening the save keeps all it covered. Narrowing it does not, and what this
    // machine uploaded from the wider one would leave the history.
    let narrower = crate::detection::path_is_inside(home, from);
    let synced = row.last_version_num.is_some() || row.last_backup_at.is_some();
    !(narrower && synced)
        && FileGroup::of(from).is_none()
        && !from.is_file()
        && anyps5::slot_of(from).is_none()
        && !state.is_path_excluded(home)
        && !state.is_auto_declined(home)
}

/// Points a save at the folder its copies were taken from, when it was linked to
/// one above or below and has been refusing them since. `None` when it is to stay
/// where it is.
///
/// Nobody corrected anything here, so unlike [`set_local_path`] it does not tell the
/// AI that the folder it was at is no save: `Anno 1800/accounts` is one.
pub(crate) fn follow_the_copies(save: &WatchedSave, home: &Path) -> Result<Option<WatchedSave>> {
    let _writing = CliState::writing();
    let (mut state, path) = CliState::load_default()?;
    let save_id = save.save_id.as_str();
    let from = &save.local_path;
    if !can_follow(&state, save, home) {
        return Ok(None);
    }
    validate_folder(home, &[save_id])?;
    let Some(row) = state.saves.get_mut(save_id) else {
        return Ok(None);
    };
    row.local_path = home.to_path_buf();
    let snapshot = row.clone();
    state.save(&path)?;
    crate::telemetry::level_settled(&snapshot.game_slug, from, home);
    crate::mirror::forget_signatures(save_id);
    Ok(Some(watched_from_snapshot(save_id.to_string(), &snapshot)))
}

#[cfg(test)]
mod tests {
    use super::{
        apply_excluded_paths, auto_track_decision, can_follow, conflicting_save, detected_paths_in,
        folder_key, local_detection, manual_override_conflict, occupied_slot, prune_poisoned_rows,
        reconcile_plan, resolve_processes, restore_twin, row_for_same_folder, rows_one_per_folder,
        rows_unknown_to_server, spread_allow_device_local, superseded_rows,
        watched_saves_from_state, AutoTrack, CachedDetection, ServerRow, ERR_SLOT_OCCUPIED,
    };
    use crate::detection::{
        Confidence, DetectedGame, DetectionReport, DetectionSource, DetectionStats,
    };
    use crate::state::{CliState, SaveState};
    use std::path::{Path, PathBuf};
    use time::OffsetDateTime;

    fn save_state(slug: &str, path: &str) -> SaveState {
        SaveState {
            local_path: PathBuf::from(path),
            game_slug: slug.to_string(),
            label: "main".to_string(),
            last_backup_at: None,
            last_version_num: None,
            paused: false,
            left_to_steam: false,
            preset: None,
            allow_device_local: None,
            backup_on_close: None,
            set_hash: None,
            processes: Vec::new(),
            shared_processes: false,
        }
    }

    /// Up, a save linked one level off is moved to where its copies are from. Down,
    /// only when this machine never uploaded from the wider folder.
    #[test]
    fn a_save_follows_its_copies_without_losing_any() {
        let mut state = CliState::default();
        let (game, accounts) = (
            Path::new("/d/Anno 1800"),
            Path::new("/d/Anno 1800/accounts"),
        );
        let row = |at: &Path, version: Option<i64>| SaveState {
            last_version_num: version,
            ..save_state("anno-1800", &at.to_string_lossy())
        };
        let mut can = |at: &Path, version: Option<i64>, to: &Path| {
            let row = row(at, version);
            let save = super::watched_from_snapshot("a".into(), &row);
            state.saves.insert("a".into(), row);
            can_follow(&state, &save, to)
        };
        assert!(can(accounts, None, game));
        assert!(can(accounts, Some(4), game));
        assert!(can(game, None, accounts));
        assert!(!can(game, Some(4), accounts));

        // Pointed elsewhere by the user meanwhile, or a folder they said no to.
        let save = super::watched_from_snapshot("a".into(), &row(accounts, None));
        assert!(!can_follow(&state, &save, game));
        state.saves.insert("a".into(), row(accounts, None));
        assert!(can_follow(&state, &save, game));
        state.add_excluded_path(game.to_path_buf());
        assert!(!can_follow(&state, &save, game));
    }

    /// Two games of one shared folder are two saves; the folder whole, with one
    /// of them tracked, is a clash (issue #125).
    #[test]
    fn games_of_one_folder_live_side_by_side() {
        let mut state = CliState::default();
        state
            .saves
            .insert("a".into(), save_state("emu-snes-mario", "/s/snes/Mario.*"));
        let clash = |p: &str| conflicting_save(&state, Path::new(p), &[]).is_some();
        assert!(!clash("/s/snes/Mario Kart.*"));
        assert!(clash("/s/snes/mario.*"));
        assert!(clash("/s/snes"));
        assert!(!clash("/s/nes/Mario.*"));
    }

    /// A restore pointed at a folder another game tracks must be refused, not
    /// treated as that game's twin. Caught end to end: Factorio restored with
    /// `--remember` over Stardew's folder took the row, and the folder with
    /// Stardew's files in it, because `adopt` relieves any row on the same folder.
    #[test]
    fn a_restore_only_relieves_a_twin_of_the_same_game() {
        let mut state = CliState::default();
        let saves = "/home/u/.config/StardewValley/Saves";
        state
            .saves
            .insert("local-stardew".into(), save_state("stardew-valley", saves));

        let other_game = restore_twin(
            &state,
            "cloud-factorio",
            "factorio",
            "default",
            Path::new(saves),
        );
        assert!(
            format!("{:#}", other_game.unwrap_err()).contains("one folder, one game"),
            "another game's folder is refused"
        );

        let same_game = restore_twin(
            &state,
            "cloud-stardew",
            "stardew-valley",
            "default",
            Path::new(saves),
        );
        assert_eq!(
            same_game.unwrap().as_deref(),
            Some("local-stardew"),
            "the same game under a local id is the twin the restore replaces"
        );

        let parent = restore_twin(
            &state,
            "cloud-factorio",
            "factorio",
            "default",
            Path::new("/home/u/.config/StardewValley"),
        );
        assert!(
            format!("{:#}", parent.unwrap_err()).contains("inside this folder"),
            "a folder holding another game's tracked folder is refused too"
        );

        let elsewhere = restore_twin(
            &state,
            "cloud-factorio",
            "factorio",
            "default",
            Path::new("/home/u/factorio"),
        );
        assert_eq!(elsewhere.unwrap(), None, "a free folder relieves nothing");
    }

    // ---- one folder, one watcher --------------------------------------

    /// The bug this exists for (ago-2026, Jurassic World Evolution 3): the same
    /// folder tracked under two save ids, the local one and the id the server
    /// calls canonical for that `(slug, label)`, armed two watchers 70 ms
    /// apart and uploaded the same 5.7 MB twice on every change. The commit
    /// path already redirected both to the canonical id, so nothing looked
    /// broken on the server; the cost was all on the client.
    #[test]
    fn one_folder_gets_one_row_even_under_two_save_ids() {
        let mut state = CliState::default();
        let path = "/home/u/Saved Games/Jurassic World Evolution 3/76561197960287930/Saves";
        state.saves.insert(
            "34fb6027".into(),
            save_state("jurassic-world-evolution-3", path),
        );
        let mut local = save_state("jurassic-world-evolution-3", path);
        local.set_hash = Some("abc:def".into());
        local.last_version_num = Some(1);
        state.saves.insert("b3ebb909".into(), local);

        let kept = rows_one_per_folder(&state);
        assert_eq!(kept.len(), 1, "one folder must not produce two watchers");
        // The row carrying a set-hash wins: it knows what is already synced, so
        // keeping it avoids re-uploading a baseline that is already up there.
        assert_eq!(kept[0].0, "b3ebb909");
    }

    /// The other half of the same rule: a game deliberately tracked in two
    /// different folders is a slot, not a duplicate. This is what the fix must
    /// not break: the report that found the bug came from a machine that has
    /// exactly this (Factorio in `Desktop/saves` and in `AppData/Factorio`).
    #[test]
    fn the_same_game_in_two_folders_keeps_both_rows() {
        let mut state = CliState::default();
        let mut a = save_state("factorio", "/home/u/Desktop/saves");
        a.label = "2".into();
        state.saves.insert("row-a".into(), a);
        state.saves.insert(
            "row-b".into(),
            save_state("factorio", "/home/u/.factorio/saves"),
        );

        assert_eq!(rows_one_per_folder(&state).len(), 2);
    }

    /// And two *different* games that share one folder both keep their row.
    /// Collapsing on the path alone would have stopped backing one of them up,
    /// which is a worse bug than the one being fixed.
    #[test]
    fn two_games_sharing_a_folder_keep_both_rows() {
        let mut state = CliState::default();
        state.saves.insert(
            "row-a".into(),
            save_state("game-one", "/home/u/shared/saves"),
        );
        state.saves.insert(
            "row-b".into(),
            save_state("game-two", "/home/u/shared/saves"),
        );

        assert_eq!(rows_one_per_folder(&state).len(), 2);
    }

    /// A `HashMap`'s iteration order is not stable, so without an explicit
    /// ordering the surviving twin would differ between two passes over the
    /// same file, and the engine would drop and re-arm a different watcher on
    /// every reload. Ordering by `save_id` after the set-hash preference makes
    /// the answer the same every time.
    #[test]
    fn the_surviving_twin_is_the_same_on_every_pass() {
        let path = "/home/u/saves";
        let winner = |ids: [&str; 3]| {
            let mut state = CliState::default();
            for id in ids {
                state.saves.insert(id.to_string(), save_state("g", path));
            }
            let kept = rows_one_per_folder(&state);
            assert_eq!(kept.len(), 1);
            kept[0].0.clone()
        };
        assert_eq!(winner(["ccc", "aaa", "bbb"]), "aaa");
        assert_eq!(winner(["aaa", "bbb", "ccc"]), "aaa");
    }

    /// A paused row is not watched, so it must not be the twin that survives:
    /// otherwise pausing one of two rows on a folder would stop the folder
    /// being backed up at all.
    #[test]
    fn a_paused_twin_never_wins_over_a_live_one() {
        let mut state = CliState::default();
        let path = "/home/u/saves";
        let mut paused = save_state("g", path);
        paused.paused = true;
        paused.set_hash = Some("abc:def".into());
        state.saves.insert("aaa".into(), paused);
        state.saves.insert("zzz".into(), save_state("g", path));

        let kept = rows_one_per_folder(&state);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].0, "zzz");
    }

    /// `state.json` really does carry both separators in one path; the rows
    /// this machine wrote include `C:\Users\u\Documents\My Games/Fallout4/Saves`.
    /// On Windows that is one directory spelled two ways and must key the same.
    #[test]
    fn mixed_separators_name_the_same_folder_on_windows() {
        let a = Path::new(r"C:\Users\u\Documents\My Games\Fallout4\Saves");
        let b = Path::new(r"C:\Users\u\Documents\My Games/Fallout4/Saves");
        if cfg!(windows) {
            assert_eq!(folder_key(a), folder_key(b));
        } else {
            // On Unix a backslash is a legal filename character, so these are
            // genuinely two different names and folding them would be wrong.
            assert_ne!(folder_key(a), folder_key(b));
        }
    }

    // ---- archived saves are not watched --------------------------------

    /// A save parked in the server-side black box refuses every upload with a
    /// 403 by design. Watching one bought nothing and cost a full re-hash of
    /// its folder on every reconcile (30 of them in two days on the machine
    /// that reported this) plus a "Backing up…" in the feed that never
    /// resolved, because the archived branch is the one terminal outcome that
    /// emits no event. Treated like `paused`: not watched at all.
    #[test]
    fn an_archived_save_is_not_watched() {
        let mut state = CliState::default();
        state.saves.insert(
            "frozen".into(),
            save_state("fallout-4", "/home/u/fallout4/Saves"),
        );
        state.saves.insert(
            "live".into(),
            save_state("stellaris", "/home/u/stellaris/save games"),
        );

        let archived = std::collections::HashSet::from(["frozen".to_string()]);
        let watched = watched_saves_from_state(&state, &archived);
        assert!(watched.iter().all(|w| w.save_id != "frozen"));
        assert!(watched.iter().any(|w| w.save_id == "live"));
    }

    /// The engine asks the server which saves are frozen, and that question can
    /// go unanswered: no network, a self-hosted server with no black box, a
    /// version that predates the endpoint. All of those mean "I don't know of
    /// any", never "watch nothing": of the two possible mistakes, watching too
    /// much is the cheap one, since a frozen save that slips through is stopped
    /// by the same 403 as before.
    #[test]
    fn an_unanswered_archive_query_watches_everything() {
        let mut state = CliState::default();
        state.saves.insert(
            "a".into(),
            save_state("fallout-4", "/home/u/fallout4/Saves"),
        );

        let watched = watched_saves_from_state(&state, &std::collections::HashSet::new());
        assert!(watched.iter().any(|w| w.save_id == "a"));
    }

    /// Blacklisting is what a user reaches for when a bogus game appears, and
    /// until aug-2026 it only filtered future scans: the row already tracked
    /// under that slug went on being watched, so the user saw nothing change
    /// (report: a phantom game that kept claiming to be running). Now it
    /// untracks too, and takes the manual override with it, or a re-add would
    /// bounce straight back to the rejected folder.
    #[test]
    fn blacklisting_a_slug_also_stops_tracking_it() {
        let mut state = CliState::default();
        state.saves.insert(
            "row-1".into(),
            save_state("storage", "/home/u/Emulation/storage"),
        );
        state
            .saves
            .insert("row-2".into(), save_state("stardew-valley", "/home/u/sv"));
        state.set_manual_path("storage", PathBuf::from("/home/u/Emulation/storage"));

        let dropped = super::ignore_slug_in_state(&mut state, "storage");

        assert_eq!(dropped.len(), 1, "only the blacklisted slug's row goes");
        assert_eq!(dropped[0].0, "row-1");
        assert!(state.is_ignored("storage"));
        assert!(!state.saves.contains_key("row-1"));
        assert!(
            state.saves.contains_key("row-2"),
            "another game's row is untouched"
        );
        assert!(
            !state.manual_paths.contains_key("storage"),
            "the override goes with the row"
        );

        // Idempotent: blacklisting again finds nothing left to untrack.
        assert!(super::ignore_slug_in_state(&mut state, "storage").is_empty());
    }

    /// A slug with nothing tracked under it keeps the old behaviour exactly:
    /// blacklist the name, touch no row, and leave any override alone (it
    /// belongs to a folder the user picked, not to a row we just dropped).
    #[test]
    fn blacklisting_an_untracked_slug_only_blacklists() {
        let mut state = CliState::default();
        state
            .saves
            .insert("row-1".into(), save_state("stardew-valley", "/home/u/sv"));
        state.set_manual_path("some-game", PathBuf::from("/home/u/some-game"));

        assert!(super::ignore_slug_in_state(&mut state, "some-game").is_empty());
        assert!(state.is_ignored("some-game"));
        assert_eq!(state.saves.len(), 1);
        assert!(state.manual_paths.contains_key("some-game"));
    }

    /// The aug-2026 Factorio incident, as a test.
    ///
    /// The user pointed at a loose desktop folder for a game already tracked at
    /// its real save folder. The add reused the (game, "main") row, overwrote
    /// its path, and left the real folder silently unsynced. Now the same move
    /// is an error carrying everything the UI needs to ask what was meant.
    #[test]
    fn a_second_folder_never_moves_the_slot_in_silence() {
        let real = "/home/rl261/.factorio/saves";
        let desktop = "/home/rl261/Desktop/saves";
        let mut state = CliState::default();
        state
            .saves
            .insert("factorio-1".into(), save_state("factorio", real));

        let err = occupied_slot(&state, "factorio", "main", Path::new(desktop), false)
            .expect_err("slot 1 is held by another folder");
        let msg = err.to_string();
        assert!(msg.starts_with(ERR_SLOT_OCCUPIED), "{msg}");
        assert!(
            msg.ends_with(real),
            "carries the folder that is there now: {msg}"
        );
        assert!(msg.contains(":2:"), "offers the lowest free number: {msg}");

        // Saying yes to the move is what makes it go through.
        occupied_slot(&state, "factorio", "main", Path::new(desktop), true)
            .expect("an explicit re-point is still allowed");
    }

    /// Naming a folder must not mint a second save for it. The local row said
    /// `"2 - shit"`, the add composed `"2 · shit2"`, and matching on the text
    /// meant no row matched, so out came a fresh uuid and a third cloud row for
    /// one folder, aug-2026.
    #[test]
    fn a_renamed_slot_is_still_the_same_slot() {
        let mut state = CliState::default();
        let mut row = save_state("factorio", "/home/rl261/Desktop/sx");
        row.label = "2 - shit".into();
        state.saves.insert("existente".into(), row);

        // Same slot under a different name: no clash, it is that folder.
        occupied_slot(
            &state,
            "factorio",
            "2 · shit2",
            Path::new("/home/rl261/Desktop/sx"),
            false,
        )
        .expect("renaming slot 2 is not a second folder");

        // And a genuinely different folder on that slot still gets stopped.
        let err = occupied_slot(
            &state,
            "factorio",
            "2 · otra",
            Path::new("/home/rl261/Desktop/otra"),
            false,
        )
        .expect_err("slot 2 is taken by another folder");
        assert!(err.to_string().starts_with(ERR_SLOT_OCCUPIED));
    }

    /// Re-adding the very same folder is a re-track, not a move: it must not
    /// stop to ask anything.
    #[test]
    fn re_adding_the_same_folder_is_not_a_clash() {
        let real = "/home/rl261/.factorio/saves";
        let mut state = CliState::default();
        state
            .saves
            .insert("factorio-1".into(), save_state("factorio", real));

        occupied_slot(&state, "factorio", "main", Path::new(real), false)
            .expect("same folder, same slot");
        // And an empty slot has nothing to clash with.
        occupied_slot(&state, "factorio", "2", Path::new("/tmp/config"), false)
            .expect("slot 2 is free");
    }

    /// A detection report with one game in one folder.
    fn report_with(slug: &str, path: &str) -> DetectionReport {
        DetectionReport {
            games: vec![DetectedGame {
                slug: slug.to_string(),
                display_name: slug.to_string(),
                found_paths: vec![PathBuf::from(path)],
                confidence: Confidence::High,
                path_confidences: vec![Confidence::High],
                path_reasons: vec![String::new()],
                source: DetectionSource::FilesystemHeuristic,
                steam_app_id: None,
                install_dir: None,
                needs_folder: false,
                steam_cloud: false,
                catalog_exact: Vec::new(),
            }],
            catalog_size: 0,
            steam_apps_found: 0,
            scanned_at_ms: 0,
            stats: DetectionStats::default(),
            mirror_warnings: Vec::new(),
            link_warnings: Vec::new(),
            folder_warnings: Vec::new(),
            learn_warnings: Vec::new(),
        }
    }

    /// The aug-2026 report (a game on Windows plus a Steam Deck): the machine
    /// already had the game added under a local id and the cloud brought its own.
    /// Adopting excluded only the cloud's id, so the local entry collided with
    /// itself and raised "already tracks ..., one folder, one game". The automatic
    /// scan retried it every pass, the manual "+" did the same, and repointing the
    /// folder too: not one way out through the UI.
    #[test]
    fn adopting_a_cloud_save_doesnt_collide_with_this_machines_own_row() {
        let folder = r"C:\Users\angel\AppData\LocalLow\TheGameBakers\Furi";
        let mut state = CliState::default();
        state
            .saves
            .insert("local-minted-id".into(), save_state("furi", folder));

        // Excluding only the cloud's id: the local row gets in the way.
        let blocked = conflicting_save(&state, &PathBuf::from(folder), &["cloud-id"]);
        assert_eq!(
            blocked.map(|s| s.game_slug.as_str()),
            Some("furi"),
            "reproduce el bug: sin relevar la fila local, choca consigo misma"
        );

        // Excluding both, which is what `adopt` does now, the adoption goes
        // through.
        assert!(
            conflicting_save(
                &state,
                &PathBuf::from(folder),
                &["cloud-id", "local-minted-id"]
            )
            .is_none(),
            "el mismo juego en la misma carpeta no es un conflicto consigo mismo"
        );

        // And the rule that really matters still stands: ANOTHER game over the same
        // folder is still rejected.
        state
            .saves
            .insert("otro".into(), save_state("skyrim", folder));
        assert_eq!(
            conflicting_save(
                &state,
                &PathBuf::from(folder),
                &["cloud-id", "local-minted-id"]
            )
            .map(|s| s.game_slug.as_str()),
            Some("skyrim"),
            "\"one folder, one game\" still protects against different games"
        );
    }

    /// The aug-2026 self-hosted report: they rebuilt the server from scratch and
    /// from then on the scan failed for about 40 games with "already tracks it",
    /// always against the SAME slug and the SAME folder, meaning against its own
    /// twin. The id is set by the server and the new database handed out different
    /// ones; the add inserted the new one without removing the old.
    #[test]
    fn a_self_hosted_add_supersedes_the_row_it_replaces() {
        let folder = r"D:\SteamUnlock\userdata\866681748\3768760\remote";
        let mut state = CliState::default();
        state.saves.insert(
            "id-de-la-base-vieja".into(),
            save_state("007-first-light", folder),
        );

        assert_eq!(
            superseded_rows(
                &state,
                "007-first-light",
                "main",
                &PathBuf::from(folder),
                "id-de-la-base-nueva"
            ),
            vec!["id-de-la-base-vieja".to_string()],
            "la fila vieja se releva; si no, bloquea su propia carpeta para siempre"
        );

        // And it takes nobody else with it: another game, another folder.
        state.saves.insert(
            "otro".into(),
            save_state("thymesia", r"C:\Users\angel\AppData\Roaming\FLT\1343240"),
        );
        let relevadas = superseded_rows(
            &state,
            "007-first-light",
            "main",
            &PathBuf::from(folder),
            "id-de-la-base-nueva",
        );
        assert_eq!(relevadas, vec!["id-de-la-base-vieja".to_string()]);

        // An identical re-add (same id): there is nothing to relieve.
        assert!(superseded_rows(
            &state,
            "007-first-light",
            "main",
            &PathBuf::from(folder),
            "id-de-la-base-vieja"
        )
        .is_empty());
    }

    #[test]
    fn half_a_path_is_refused_and_creates_nothing() {
        for typed in ["hoard-half-a-path/Saves", "~/hoard-half-a-path"] {
            let err = super::validate_folder(Path::new(typed), &[]).unwrap_err();
            assert!(err.to_string().contains("isn't a full path"), "{err}");
            assert!(!Path::new(typed).exists());
        }
    }

    /// The aug-2026 case on the author's own machine: one game ended up pointed at
    /// another game's save folder, so the first watched somebody else's bytes and
    /// the second could not track its own. The manual override is not deleted by
    /// uninstalling with "delete data": it lives in `device.json`.
    #[test]
    fn a_manual_override_cant_steal_another_games_folder() {
        // POSIX paths even though the real case was on Windows: on a Linux runner a
        // path with `\` is ONE component, so the nesting, which is what is being
        // tested, would not exist. The rule is the same on both.
        let madre = "/home/u/Saved Games/Surviving Mars Relaunched";
        let hija = "/home/u/Saved Games/Surviving Mars Relaunched/76561197960271";
        let state = CliState::default();
        let report = report_with("surviving-mars-relaunched", hija);

        assert_eq!(
            manual_override_conflict(
                &state,
                Some(&report),
                "horizon-forbidden-west",
                &PathBuf::from(madre)
            )
            .as_deref(),
            Some("surviving-mars-relaunched"),
            "la carpeta madre contiene los saves de otro juego: no es de Horizon"
        );

        // Repointing the game at ITS own folder is still legitimate, which is what
        // the override is for, and so is a folder nobody claims.
        assert!(manual_override_conflict(
            &state,
            Some(&report),
            "surviving-mars-relaunched",
            &PathBuf::from(madre)
        )
        .is_none());
        assert!(manual_override_conflict(
            &state,
            Some(&report),
            "horizon-forbidden-west",
            &PathBuf::from("/home/u/Saved Games/Horizon Forbidden West")
        )
        .is_none());
    }

    /// The other arbiter: an already-tracked row, with no need for a detection cache
    /// (freshly deleted, a first start).
    #[test]
    fn a_manual_override_respects_whats_already_tracked() {
        let folder = "/home/u/Saved Games/Planet S/saves";
        let mut state = CliState::default();
        state
            .saves
            .insert("id".into(), save_state("planet-s", folder));

        assert_eq!(
            manual_override_conflict(&state, None, "otro-juego", &PathBuf::from(folder)).as_deref(),
            Some("planet-s")
        );
        assert!(
            manual_override_conflict(&state, None, "planet-s", &PathBuf::from(folder)).is_none(),
            "reapuntar el mismo juego no choca consigo mismo"
        );
    }

    #[test]
    fn a_folder_mirrors_a_version_only_with_every_file_at_its_size() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("slot1")).unwrap();
        std::fs::write(tmp.path().join("slot1/world.zip"), vec![0u8; 300]).unwrap();
        std::fs::write(tmp.path().join("settings.ini"), b"vsync=1").unwrap();
        let listing = |files: &[(&str, i64)]| -> Vec<(String, i64)> {
            files.iter().map(|(p, s)| (p.to_string(), *s)).collect()
        };

        assert!(super::holds_every_file(
            tmp.path(),
            &listing(&[("slot1/world.zip", 300), ("settings.ini", 7)])
        ));
        // A file the cloud left out (a log the filter skips) does not matter.
        assert!(super::holds_every_file(
            tmp.path(),
            &listing(&[("slot1/world.zip", 300)])
        ));
        // One size off, one file missing, or nothing listed: not the same folder.
        assert!(!super::holds_every_file(
            tmp.path(),
            &listing(&[("slot1/world.zip", 301)])
        ));
        assert!(!super::holds_every_file(
            tmp.path(),
            &listing(&[("slot1/world.zip", 300), ("slot2/world.zip", 300)])
        ));
        assert!(!super::holds_every_file(tmp.path(), &[]));
    }

    /// The automatic add waits until there is something to keep. The four cases it
    /// decides, over real folders.
    #[test]
    fn empty_folders_wait_but_nothing_else_does() {
        let tmp = tempfile::tempdir().unwrap();

        // 1. Completely empty: wait.
        let vacia = tmp.path().join("magicka-2");
        std::fs::create_dir_all(&vacia).unwrap();
        assert_eq!(auto_track_decision(&vacia, false), AutoTrack::SkipEmpty);

        // 2. Empty but the server already has the game: it is a new machine waiting
        //    to restore. It gets added anyway, the case that must NOT be broken by
        //    removing noise.
        assert_eq!(auto_track_decision(&vacia, true), AutoTrack::Track);

        // 3. With a file inside: it gets added.
        let conmigo = tmp.path().join("celeste");
        std::fs::create_dir_all(&conmigo).unwrap();
        std::fs::write(conmigo.join("save0.celeste"), b"x").unwrap();
        assert_eq!(auto_track_decision(&conmigo, false), AutoTrack::Track);

        // 4. The file is in a subdirectory, which is Goldberg's real shape
        //    (`<appid>/remote/...`): it counts just the same.
        let anidada = tmp.path().join("962130");
        std::fs::create_dir_all(anidada.join("remote")).unwrap();
        std::fs::write(anidada.join("remote/profile.dat"), b"x").unwrap();
        assert_eq!(auto_track_decision(&anidada, false), AutoTrack::Track);

        // 5. Only empty subfolders: still nothing to keep.
        let hueca = tmp.path().join("hueca");
        std::fs::create_dir_all(hueca.join("remote")).unwrap();
        assert_eq!(auto_track_decision(&hueca, false), AutoTrack::SkipEmpty);

        // 6. And what makes waiting not the same as losing: the moment the game
        //    writes, the next scan adds it. Nothing durable is deferred, it is
        //    re-decided every pass.
        std::fs::write(vacia.join("Player.sav"), b"x").unwrap();
        assert_eq!(auto_track_decision(&vacia, false), AutoTrack::Track);
    }

    /// When in doubt, add. A folder that does not even exist cannot be read, and
    /// that `Err` must not turn into "do not watch it".
    #[test]
    fn an_unreadable_folder_is_never_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let fantasma = tmp.path().join("no-existe");
        assert_eq!(auto_track_decision(&fantasma, false), AutoTrack::Track);
        // A single-file save is not an empty folder either.
        // A single-file save is not an empty folder either.
        let suelto = tmp.path().join("partida.sav");
        std::fs::write(&suelto, b"x").unwrap();
        assert_eq!(auto_track_decision(&suelto, false), AutoTrack::Track);
    }

    /// The automatic repair: when the engine starts, which means when the app
    /// updates, the rows with ids the server no longer knows are repointed at the
    /// row that server has today for the same (game, label), and only the ones with
    /// no equivalent are dropped. The real case: somebody rebuilt their server and
    /// one game ended up with TWO dead ids over the same folder.
    #[test]
    fn a_reissued_server_row_relinks_instead_of_dropping() {
        let furi = "/home/angel/AppData/LocalLow/TheGameBakers/Furi";
        let mut state = CliState::default();
        state
            .saves
            .insert("furi-viejo".into(), save_state("furi", furi));
        state
            .saves
            .insert("furi-gemelo".into(), save_state("furi", furi));
        state
            .saves
            .insert("007-viejo".into(), save_state("007-first-light", "/d/007"));

        let server = vec![ServerRow {
            id: "furi-nuevo".into(),
            game_slug: "furi".into(),
            label: "main".into(),
        }];

        let plan = reconcile_plan(&state, &server);
        assert_eq!(
            plan,
            vec![
                ("007-viejo".to_string(), None),
                ("furi-gemelo".to_string(), Some("furi-nuevo".to_string())),
                ("furi-viejo".to_string(), Some("furi-nuevo".to_string())),
            ],
            "las dos filas de furi convergen en el id nuevo; 007 no existe en el servidor y se tira"
        );

        // Nothing to do when the server knows what is there.
        let server = vec![ServerRow {
            id: "furi-viejo".into(),
            game_slug: "furi".into(),
            label: "main".into(),
        }];
        let mut solo_furi = CliState::default();
        solo_furi
            .saves
            .insert("furi-viejo".into(), save_state("furi", furi));
        assert!(reconcile_plan(&solo_furi, &server).is_empty());
    }

    /// The way out on its own: on self-hosted the server is the registry, so a row
    /// with an id it does not know can only 404 on upload and is not drawn in the
    /// library, and it still blocks its folder. It gets pruned on listing.
    #[test]
    fn rows_the_server_never_heard_of_are_pruned() {
        let mut state = CliState::default();
        state
            .saves
            .insert("viva".into(), save_state("thymesia", "/games/thymesia"));
        state
            .saves
            .insert("fantasma".into(), save_state("furi", "/games/furi"));

        let known: std::collections::HashSet<String> = ["viva".to_string()].into_iter().collect();
        assert_eq!(
            rows_unknown_to_server(&state, &known),
            vec!["fantasma".to_string()]
        );

        // A server with everything: nothing is touched.
        let known: std::collections::HashSet<String> = ["viva".to_string(), "fantasma".to_string()]
            .into_iter()
            .collect();
        assert!(rows_unknown_to_server(&state, &known).is_empty());
    }

    /// The other two from the same report, which the slug-based fix did NOT cover:
    /// the same game arrives under different names depending on the source and the
    /// "one folder, one game" rule treated them as different games.
    ///
    ///   slug=dispatch  against row `dispatch-2025`  (...\Dispatch\Saved\SaveGames)
    ///   slug=v-rising  against row `vrising`        (...\VRising\Saves)
    ///
    /// A tracked save's identity is the folder, not what it is called.
    #[test]
    fn the_same_folder_is_the_same_save_however_the_slug_is_spelled() {
        let dispatch = r"C:\Users\angel\AppData\Local\Dispatch\Saved\SaveGames";
        let vrising = r"C:\Users\angel\AppData\LocalLow\Stunlock Studios\VRising\Saves";
        let mut state = CliState::default();
        state
            .saves
            .insert("row-dispatch".into(), save_state("dispatch-2025", dispatch));
        state
            .saves
            .insert("row-vrising".into(), save_state("vrising", vrising));

        assert_eq!(
            row_for_same_folder(&state, &PathBuf::from(dispatch)),
            Some("row-dispatch"),
            "the folder identifies the row even when the slug carries the year"
        );
        assert_eq!(
            row_for_same_folder(&state, &PathBuf::from(vrising)),
            Some("row-vrising"),
            "…y aunque el slug lleve o no el guion"
        );

        // Relieving that row, the add under the new name no longer collides.
        assert!(
            conflicting_save(&state, &PathBuf::from(dispatch), &["row-dispatch"]).is_none(),
            "reusar la fila de la misma carpeta desbloquea el alta"
        );

        // But a NESTED folder is still the legitimate conflict: there is no row to
        // reuse there, there are two different scopes and it has to be reported.
        //
        // With a POSIX path on purpose: `paths_overlap` compares by COMPONENT, and
        // on a Linux runner a path with backslashes is a single component, so two
        // Windows paths would never nest here. It does not matter in production
        // (those paths only exist on Windows, where they do nest) but the test has
        // to exercise real nesting rather than an artefact of the host.
        let base = "/home/u/.local/share/Dispatch/Saved/SaveGames";
        let mut posix = CliState::default();
        posix
            .saves
            .insert("row-dispatch".into(), save_state("dispatch-2025", base));
        let nested = PathBuf::from(format!("{base}/Slot1"));
        assert!(
            row_for_same_folder(&posix, &nested).is_none(),
            "anidada no es la misma carpeta"
        );
        assert!(
            conflicting_save(&posix, &nested, &[]).is_some(),
            "and it is still reported as an overlap"
        );
    }

    #[test]
    fn prune_poisoned_rows_drops_app_named_rows_sharing_a_tracked_folder() {
        // The jul-2026 report: three different apps all tracked over one game's
        // folder because the correlation's attribution changed between scans and
        // each name gave a new slug.
        let folder = "/home/u/Documentos/Saved Games/PlanetS";
        let mut state = CliState::default();
        state
            .saves
            .insert("a-planet".into(), save_state("planet-s", folder));
        state
            .saves
            .insert("b-chatgpt".into(), save_state("chatgpt", folder));
        state
            .saves
            .insert("c-opencode".into(), save_state("opencode", folder));
        state
            .saves
            .insert("d-code".into(), save_state("code", folder));

        let pruned = prune_poisoned_rows(&mut state);

        assert_eq!(pruned, vec!["b-chatgpt", "c-opencode", "d-code"]);
        assert_eq!(state.saves.len(), 1);
        assert!(state.saves.contains_key("a-planet"));
    }

    #[test]
    fn prune_poisoned_rows_keeps_rows_no_real_game_covers() {
        // With no game covering the folder nothing is pruned: the blacklist matches
        // by substring, so pruning by name alone would eat the game "Hoard".
        let mut state = CliState::default();
        state.saves.insert(
            "a".into(),
            save_state("chatgpt", "/home/u/Saved Games/PlanetS"),
        );
        state
            .saves
            .insert("b".into(), save_state("hoard", "/home/u/Saved Games/Hoard"));

        assert!(prune_poisoned_rows(&mut state).is_empty());
        assert_eq!(state.saves.len(), 2);
    }

    /// The question this answers ("does this game's config carry the monitor's
    /// resolution, or the save itself?") has one answer per title, so a game
    /// tracked in two folders must not end up with two. Answering it on one
    /// folder and leaving the other asking is how the user believes they said
    /// it while the second folder's automatic restore keeps writing nothing.
    #[test]
    fn allowing_config_covers_every_folder_of_that_game_only() {
        let mut state = CliState::default();
        state.saves.insert(
            "a".into(),
            save_state("factorio", "/home/u/.factorio/saves"),
        );
        state
            .saves
            .insert("b".into(), save_state("factorio", "/home/u/Desktop/saves"));
        state
            .saves
            .insert("c".into(), save_state("stardew-valley", "/home/u/sdv"));

        let live = spread_allow_device_local(&mut state, "factorio", Some(true));

        assert_eq!(state.saves["a"].allow_device_local, Some(true));
        assert_eq!(
            state.saves["b"].allow_device_local,
            Some(true),
            "la otra carpeta del mismo juego"
        );
        assert_eq!(
            state.saves["c"].allow_device_local, None,
            "otro juego, intacto"
        );
        let (id, _) = live.expect("hay filas vivas que reasentar");
        assert!(id == "a" || id == "b");
    }

    /// A paused save is not in the agent, so it must not be picked as the row to
    /// reseat, but it still has to receive the flag, or resuming it would
    /// silently drop the decision.
    #[test]
    fn allowing_config_still_writes_paused_rows_but_reseats_a_live_one() {
        let mut state = CliState::default();
        let mut paused = save_state("factorio", "/home/u/.factorio/saves");
        paused.paused = true;
        state.saves.insert("paused".into(), paused);
        state.saves.insert(
            "live".into(),
            save_state("factorio", "/home/u/Desktop/saves"),
        );

        let live = spread_allow_device_local(&mut state, "factorio", Some(true));

        assert_eq!(state.saves["paused"].allow_device_local, Some(true));
        assert_eq!(live.map(|(id, _)| id).as_deref(), Some("live"));
    }

    /// Every row paused = nothing to reseat, and `set_allow_device_local` turns
    /// that into `LiveReseat::Noop` instead of waking the engine for nothing.
    #[test]
    fn allowing_config_on_an_all_paused_game_has_nothing_to_reseat() {
        let mut state = CliState::default();
        let mut paused = save_state("factorio", "/home/u/.factorio/saves");
        paused.paused = true;
        state.saves.insert("only".into(), paused);

        assert!(spread_allow_device_local(&mut state, "factorio", Some(true)).is_none());
        assert_eq!(state.saves["only"].allow_device_local, Some(true));
    }

    #[test]
    fn prune_poisoned_rows_covers_nested_folders_too() {
        // The poisoned row can hang off the game's (the phase-4 walk emits
        // subfolders) rather than only matching exactly.
        let mut state = CliState::default();
        state
            .saves
            .insert("a".into(), save_state("planet-s", "/home/u/Saves/PlanetS"));
        state.saves.insert(
            "b".into(),
            save_state("chatgpt", "/home/u/Saves/PlanetS/profile1"),
        );

        assert_eq!(prune_poisoned_rows(&mut state), vec!["b"]);
    }

    fn game(
        slug: &str,
        paths: &[&str],
        per_path: &[Confidence],
        rolled: Confidence,
    ) -> DetectedGame {
        DetectedGame {
            slug: slug.to_string(),
            display_name: slug.to_string(),
            found_paths: paths.iter().map(PathBuf::from).collect(),
            confidence: rolled,
            path_confidences: per_path.to_vec(),
            path_reasons: vec![String::new(); per_path.len()],
            source: DetectionSource::FilesystemHeuristic,
            steam_app_id: None,
            install_dir: None,
            needs_folder: false,
            steam_cloud: false,
            catalog_exact: Vec::new(),
        }
    }

    fn report(games: Vec<DetectedGame>) -> DetectionReport {
        DetectionReport {
            games,
            catalog_size: 0,
            steam_apps_found: 0,
            scanned_at_ms: 0,
            stats: DetectionStats::default(),
            mirror_warnings: Vec::new(),
            link_warnings: Vec::new(),
            folder_warnings: Vec::new(),
            learn_warnings: Vec::new(),
        }
    }

    fn cached(games: Vec<DetectedGame>) -> CachedDetection {
        CachedDetection {
            report: report(games),
            scanned_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn pairs_each_path_with_its_own_confidence() {
        let r = report(vec![game(
            "stardew-valley",
            &["/saves/sdv", "/steam/cloud/sdv"],
            &[Confidence::High, Confidence::Low],
            Confidence::High,
        )]);
        let paths = detected_paths_in(&r, "stardew-valley");
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].path, PathBuf::from("/saves/sdv"));
        assert_eq!(paths[0].confidence, Confidence::High);
        // Steam Cloud's nearly empty stub does NOT inherit the game's High.
        assert_eq!(paths[1].confidence, Confidence::Low);
    }

    #[test]
    fn falls_back_to_rolled_up_confidence_on_old_caches() {
        // A cache written by a build with no `path_confidences`: the path is kept
        // with the game's confidence rather than lost.
        let r = report(vec![game(
            "hollow-knight",
            &["/saves/hk"],
            &[],
            Confidence::Medium,
        )]);
        let paths = detected_paths_in(&r, "hollow-knight");
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].confidence, Confidence::Medium);
    }

    #[test]
    fn unknown_slug_yields_nothing() {
        let r = report(vec![game(
            "celeste",
            &["/saves/celeste"],
            &[],
            Confidence::High,
        )]);
        assert!(detected_paths_in(&r, "hades").is_empty());
    }

    #[test]
    fn unambiguous_only_when_exactly_one_path() {
        let one = cached(vec![game(
            "celeste",
            &["/saves/celeste"],
            &[],
            Confidence::High,
        )]);
        let d = local_detection(Some(&one), "celeste", &[]);
        assert_eq!(
            d.unambiguous().unwrap().path,
            PathBuf::from("/saves/celeste")
        );

        let two = cached(vec![game(
            "celeste",
            &["/a", "/b"],
            &[Confidence::High, Confidence::Medium],
            Confidence::High,
        )]);
        // Two candidates: the user chooses, and the card offers no shortcut.
        assert!(local_detection(Some(&two), "celeste", &[])
            .unambiguous()
            .is_none());

        let none = cached(vec![game("celeste", &[], &[], Confidence::High)]);
        assert!(local_detection(Some(&none), "celeste", &[])
            .unambiguous()
            .is_none());
    }

    /// The same helper as [`game`] but with its own display name: the likeness is
    /// measured against the name, not only against the slug.
    fn named(slug: &str, display: &str, paths: &[&str]) -> DetectedGame {
        DetectedGame {
            display_name: display.to_string(),
            ..game(slug, paths, &[Confidence::High; 1], Confidence::High)
        }
    }

    /// The jul-2026 report's case: the same copy of a game tracked on two machines
    /// that name it differently. The cloud's slug matches none locally, and before
    /// this the only way out was the folder picker, hunting by hand for a path
    /// detection already had.
    #[test]
    fn offers_other_detected_games_when_the_slug_doesnt_match() {
        let c = cached(vec![
            named("raccoin-gog", "Raccoin", &["/home/u/.local/share/raccoin"]),
            named("celeste", "Celeste", &["/saves/celeste"]),
        ]);
        let d = local_detection(Some(&c), "raccoin", &[]);
        // Nothing under that exact slug...
        assert!(d.paths.is_empty());
        // ...but a game with the same name does, and it goes first.
        assert_eq!(d.candidates.len(), 2);
        assert_eq!(d.candidates[0].game_slug, "raccoin-gog");
        assert_eq!(d.candidates[0].affinity, 2);
        assert_eq!(
            d.candidates[0].paths[0].path,
            PathBuf::from("/home/u/.local/share/raccoin")
        );
        assert_eq!(d.candidates[1].affinity, 0);
    }

    /// A folder another save already tracks is not offered: two saves over one
    /// folder is exactly what the automatic scan avoids.
    #[test]
    fn candidates_skip_already_tracked_folders() {
        let c = cached(vec![
            named("celeste", "Celeste", &["/saves/celeste"]),
            named("hades", "Hades", &["/saves/hades"]),
        ]);
        let d = local_detection(Some(&c), "raccoin", &[PathBuf::from("/saves/celeste")]);
        assert_eq!(d.candidates.len(), 1);
        assert_eq!(d.candidates[0].game_slug, "hades");
    }

    /// With no folder to offer there is no candidate, and the slug itself is not
    /// duplicated: that one already comes out in `paths`.
    #[test]
    fn candidates_exclude_pathless_games_and_the_slug_itself() {
        let c = cached(vec![
            game("celeste", &["/saves/celeste"], &[], Confidence::High),
            game("hades", &[], &[], Confidence::High),
        ]);
        let d = local_detection(Some(&c), "celeste", &[]);
        assert_eq!(d.paths.len(), 1);
        assert!(d.candidates.is_empty());
    }

    /// Containment demands four characters, or a short name declares itself related
    /// to half the library, but EQUALITY does not measure length: "Ori" is "ori"
    /// however short it is.
    #[test]
    fn short_names_match_exactly_but_never_by_containment() {
        let c = cached(vec![
            named("origin-story", "Origin Story", &["/saves/origin"]),
            named("ori-and-the-blind-forest", "Ori", &["/saves/ori"]),
        ]);
        let d = local_detection(Some(&c), "ori", &[]);
        assert_eq!(d.candidates[0].display_name, "Ori");
        assert_eq!(d.candidates[0].affinity, 2);
        // "ori" inside "originstory" does NOT count: under four characters,
        // containment matches far too much.
        assert_eq!(d.candidates[1].display_name, "Origin Story");
        assert_eq!(d.candidates[1].affinity, 0);
    }

    #[test]
    fn never_scanned_is_distinct_from_scanned_and_empty() {
        // No cache: we do not know, so the frontend offers to scan.
        let cold = local_detection(None, "celeste", &[]);
        assert!(cold.scanned_at.is_none());
        assert!(cold.paths.is_empty());

        // With a cache but without the slug: we do know, and the answer is "nothing".
        let scanned = local_detection(Some(&cached(vec![])), "celeste", &[]);
        assert!(scanned.scanned_at.is_some());
        assert!(scanned.paths.is_empty());
    }

    /// The manifest declares the executable for about 18k games; before it was
    /// wired in, this returned an empty list for everything but two games, and a
    /// game's first session never fired "it started".
    #[test]
    fn processes_come_from_the_manifest_launch_block() {
        let procs = resolve_processes("stardew-valley");
        assert!(
            procs.iter().any(|p| p.contains("stardew")),
            "expected the manifest executable, got {procs:?}"
        );
    }

    /// The built-in catalogue is not lost when the manifest is added, and it does
    /// not duplicate.
    #[test]
    fn builtin_processes_survive_and_dont_duplicate() {
        let procs = resolve_processes("factorio");
        assert!(procs.iter().any(|p| p == "factorio.exe"));
        assert!(procs.iter().any(|p| p == "factorio"));
        let mut sorted = procs.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), procs.len(), "duplicados en {procs:?}");
    }

    /// A slug that is not in the catalogue does not invent processes.
    #[test]
    fn an_unknown_slug_yields_no_processes() {
        assert!(resolve_processes("not-a-real-game-slug-xyzzy").is_empty());
    }

    fn excl_game(slug: &str, paths: &[&str]) -> DetectedGame {
        DetectedGame {
            slug: slug.into(),
            display_name: slug.into(),
            found_paths: paths.iter().map(PathBuf::from).collect(),
            path_confidences: vec![Confidence::High; paths.len()],
            path_reasons: vec![String::new(); paths.len()],
            confidence: Confidence::High,
            source: DetectionSource::FilesystemHeuristic,
            steam_app_id: None,
            install_dir: None,
            needs_folder: false,
            steam_cloud: false,
            catalog_exact: Vec::new(),
        }
    }

    fn report_of(games: Vec<DetectedGame>) -> DetectionReport {
        DetectionReport {
            games,
            catalog_size: 0,
            steam_apps_found: 0,
            scanned_at_ms: 0,
            stats: Default::default(),
            mirror_warnings: Vec::new(),
            link_warnings: Vec::new(),
            folder_warnings: Vec::new(),
            learn_warnings: Vec::new(),
        }
    }

    /// A regression (Windows, 2026-07-30): the exclusion filter also deleted the
    /// rows that NEVER had paths, which are exactly the amber "pick a folder"
    /// alert. The user lost the only way to fix those games.
    #[test]
    fn excluding_paths_never_removes_a_pick_a_folder_row() {
        let mut state = CliState::default();
        state.add_excluded_path(PathBuf::from("/junk"));
        let mut report = report_of(vec![
            excl_game("sin-rutas", &[]),                 // amber alert: it stays
            excl_game("todo-descartado", &["/junk/x"]),  // loses everything: out
            excl_game("parcial", &["/junk/y", "/real"]), // keeps the good one
            excl_game("intacto", &["/real/z"]),
        ]);
        apply_excluded_paths(&mut report, &state);

        let slugs: Vec<&str> = report.games.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(slugs, ["sin-rutas", "parcial", "intacto"]);
        let parcial = &report.games[1];
        assert_eq!(parcial.found_paths, vec![PathBuf::from("/real")]);
        assert_eq!(parcial.path_confidences.len(), 1);
    }

    /// With no exclusions the report is not touched at all.
    #[test]
    fn no_exclusions_is_a_no_op() {
        let before = report_of(vec![excl_game("a", &[]), excl_game("b", &["/x"])]);
        let mut after = report_of(vec![excl_game("a", &[]), excl_game("b", &["/x"])]);
        apply_excluded_paths(&mut after, &CliState::default());
        assert_eq!(after.games.len(), before.games.len());
        assert_eq!(after.games[1].found_paths, before.games[1].found_paths);
    }
}

#[cfg(test)]
mod slug_gate_tests {
    use super::reject_degenerate_slug;

    /// The fourteen junk saves that reached production were named like this.
    #[test]
    fn plumbing_never_gets_tracked() {
        for bad in [
            "user",
            "users",
            "desktop",
            "appdata",
            "roaming",
            "documents",
        ] {
            assert!(
                reject_degenerate_slug(bad).is_err(),
                "'{bad}' should never be trackable as a game"
            );
        }
    }

    #[test]
    fn real_games_pass() {
        for good in [
            "stardew-valley",
            "factorio",
            "the-witcher-3-wild-hunt",
            "hearts-of-iron-iv",
        ] {
            assert!(reject_degenerate_slug(good).is_ok(), "'{good}' is a game");
        }
    }

    /// The verdict cannot depend on this machine: a save's identity is the same on
    /// every machine on the account. `insider` is the development machine's account
    /// name and still has to pass, because on the laptop next to it that would be a
    /// perfectly valid game.
    #[test]
    fn the_local_username_is_not_a_verdict() {
        assert!(reject_degenerate_slug("insider").is_ok());
    }

    /// The message has to say what to do, not only no.
    #[test]
    fn the_error_tells_the_user_what_to_do() {
        let err = reject_degenerate_slug("user").expect_err("rejected");
        let msg = err.to_string();
        assert!(msg.contains("user"), "names the offending slug: {msg}");
        assert!(msg.contains("folder"), "points at the folder flow: {msg}");
    }
}

#[cfg(test)]
mod twin_tests {
    use super::*;

    /// `LAST_ANSWER` is one for the whole process: these tests take turns.
    static ANSWER_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn forget_answers() {
        let mut last = last_answer();
        last.failed_at = None;
        last.busy_until = None;
        last.manifest = None;
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_that_does_not_answer_is_left_alone_a_while() {
        let _turn = ANSWER_TESTS.lock().await;
        forget_answers();
        let hangs = from_server("test", std::future::pending::<Result<u8>>()).await;
        assert_eq!(hangs, None);
        // Within the quiet spell it is not even asked.
        let asked = std::sync::atomic::AtomicBool::new(false);
        let quiet = from_server("test", async {
            asked.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(1u8)
        })
        .await;
        assert_eq!(quiet, None);
        assert!(!asked.load(std::sync::atomic::Ordering::SeqCst));
        last_answer().failed_at = None;
        assert_eq!(from_server("test", async { Ok(2u8) }).await, Some(2));
    }

    /// A 429 is the server there and busy: left alone for the wait it names,
    /// not the quiet spell of one that does not answer, and its last word
    /// still counts as an answer.
    #[tokio::test]
    async fn a_busy_server_is_waited_for_as_it_asks_and_still_answered() {
        let _turn = ANSWER_TESTS.lock().await;
        forget_answers();
        let busy = || async {
            Err::<u8, _>(anyhow::Error::new(crate::api::ApiError::RateLimited {
                kind: crate::api::RateLimitKind::Budget,
                retry_after_seconds: 2,
                body: String::new(),
            }))
        };
        assert_eq!(from_server("test", busy()).await, None);
        {
            let last = last_answer();
            assert!(last.failed_at.is_none(), "a 429 is not a server gone");
            let left = last
                .busy_until
                .expect("left alone a while")
                .saturating_duration_since(std::time::Instant::now());
            assert!(left <= std::time::Duration::from_secs(2), "{left:?}");
            assert!(left > std::time::Duration::from_secs(1), "{left:?}");
        }
        // Not asked again while it is busy.
        let asked = std::sync::atomic::AtomicBool::new(false);
        let during = from_server("test", async {
            asked.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(1u8)
        })
        .await;
        assert_eq!(during, None);
        assert!(!asked.load(std::sync::atomic::Ordering::SeqCst));
        // With nothing heard from it yet, the window waits; with its last word
        // for this session, that is the answer.
        assert!(!server_answered());
        last_answer().manifest = Some((
            crate::state::current_context_id(),
            crate::api::CloudManifest {
                generated_at: String::new(),
                saves: Vec::new(),
            },
        ));
        assert!(server_answered());
        // Once the wait is over it is asked, and the busy spell ends.
        last_answer().busy_until = Some(std::time::Instant::now());
        assert_eq!(from_server("test", async { Ok(3u8) }).await, Some(3));
        assert!(last_answer().busy_until.is_none());
        forget_answers();
    }

    /// Offline, a row keeps this machine's last backup; with the cloud's word,
    /// versions, size and time are the cloud's.
    #[test]
    fn rows_here_take_the_cloud_only_when_it_spoke() {
        let mut state = crate::state::CliState::default();
        let at = time::macros::datetime!(2026-12-01 10:00 UTC);
        state.saves.insert(
            "a".into(),
            crate::state::SaveState {
                local_path: PathBuf::from("/saves/a"),
                game_slug: "factorio".into(),
                label: "main".into(),
                last_backup_at: Some(at),
                last_version_num: Some(7),
                paused: false,
                left_to_steam: false,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
                set_hash: None,
                processes: Vec::new(),
                shared_processes: false,
            },
        );
        let alone = rows_here(&state, None);
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].local_version_num, Some(7));
        assert_eq!(alone[0].cloud_version_num, None);
        assert_eq!(
            alone[0].last_backup_at.as_deref(),
            Some("2026-12-01T10:00:00Z")
        );

        let manifest = crate::api::CloudManifest {
            generated_at: String::new(),
            saves: vec![crate::api::CloudManifestEntry {
                save_id: "a".into(),
                game_slug: "factorio".into(),
                label: "main".into(),
                latest_version_num: 9,
                latest_parent_version: None,
                latest_size_bytes: 2048,
                latest_file_count: 1,
                latest_sha256: String::new(),
                updated_at: "2026-12-02T00:00:00Z".into(),
            }],
        };
        let heard = rows_here(&state, Some(&manifest));
        assert_eq!(heard[0].cloud_version_num, Some(9));
        assert_eq!(heard[0].total_size_bytes, 2048);
        assert_eq!(
            heard[0].last_backup_at.as_deref(),
            Some("2026-12-02T00:00:00Z")
        );
    }

    fn tracked_save(id: &str, slug: &str, path: &str, orphan: bool) -> TrackedSave {
        TrackedSave {
            save_id: id.into(),
            game_slug: slug.into(),
            name: None,
            slot: None,
            label: "main".into(),
            local_path: path.into(),
            cloud_version_num: Some(3),
            local_version_num: None,
            last_backup_at: None,
            paused: false,
            left_to_steam: false,
            total_size_bytes: 0,
            orphan,
            local_size_bytes: None,
            preset: None,
            allow_device_local: None,
            backup_on_close: None,
        }
    }

    #[test]
    fn catalog_slug_names_a_game_the_way_the_catalogue_does() {
        assert_eq!(catalog_slug("crimsondesert", None), "crimson-desert");
        assert_eq!(
            catalog_slug("my-game", Some("Crimson Desert")),
            "crimson-desert"
        );
        assert_eq!(catalog_slug("crimson-desert", None), "crimson-desert");
        assert_eq!(
            catalog_slug("emu-retroarch", Some("RetroArch")),
            "emu-retroarch"
        );
        assert_eq!(
            catalog_slug("zz-nothing-like-it", None),
            "zz-nothing-like-it"
        );
    }

    #[test]
    fn twins_merge_into_the_lower_id_on_both_machines() {
        let mine = tracked_save("b-222", "crimsondesert", "/home/u/CD/save", false);
        let theirs = tracked_save("a-111", "crimson-desert", "", true);
        // Here the other machine's save has the lower id: switch to it.
        let merges = twin_merges(&[&mine], &[&theirs]);
        assert_eq!(merges.len(), 1);
        assert_eq!(merges[0].0.save_id, "a-111");
        assert_eq!(merges[0].1, PathBuf::from("/home/u/CD/save"));
        // On the other machine the roles swap, and it stays put.
        let mine_there = tracked_save("a-111", "crimson-desert", "/home/v/CD/save", false);
        let theirs_there = tracked_save("b-222", "crimsondesert", "", true);
        assert!(twin_merges(&[&mine_there], &[&theirs_there]).is_empty());
        // Different games never merge.
        let other = tracked_save("a-000", "elden-ring", "", true);
        assert!(twin_merges(&[&mine], &[&other]).is_empty());
    }
}

#[cfg(test)]
mod auto_declined_tests {
    use super::*;
    use crate::detection::DetectionSource;

    fn high(slug: &str, path: &Path) -> DetectedGame {
        DetectedGame {
            slug: slug.into(),
            display_name: slug.into(),
            found_paths: vec![path.to_path_buf()],
            confidence: Confidence::High,
            path_confidences: vec![Confidence::High],
            path_reasons: vec![String::new()],
            source: DetectionSource::FilesystemHeuristic,
            steam_app_id: None,
            install_dir: None,
            needs_folder: false,
            steam_cloud: false,
            catalog_exact: Vec::new(),
        }
    }

    fn orphan(id: &str, slug: &str) -> TrackedSave {
        TrackedSave {
            save_id: id.into(),
            game_slug: slug.into(),
            name: None,
            slot: None,
            label: "main".into(),
            local_path: String::new(),
            cloud_version_num: Some(1),
            local_version_num: None,
            last_backup_at: None,
            paused: false,
            left_to_steam: false,
            total_size_bytes: 0,
            orphan: true,
            local_size_bytes: None,
            preset: None,
            allow_device_local: None,
            backup_on_close: None,
        }
    }

    /// A folder the AI tracked and the user then tracked themselves (after the AI
    /// took it back, or on top of it) is the user's: the model may still warn about
    /// it, never untrack it.
    #[test]
    fn a_folder_the_user_tracks_stops_being_the_ais() {
        let mut state = CliState::default();
        let ai = PathBuf::from("/saves/Factorio");
        state.mark_ai_tracked(ai.clone());
        assert!(!hand_over_to_user(&mut state, Path::new("/saves/Other")));
        assert!(state.is_ai_tracked(&ai));
        assert!(hand_over_to_user(&mut state, &ai));
        assert!(!state.is_ai_tracked(&ai));
        assert!(
            !hand_over_to_user(&mut state, &ai),
            "nothing left to hand over"
        );
    }

    /// What two machines with the same converted game do on their own, first game and
    /// all: each folder pairs with its own row on the server, never with the other's.
    #[test]
    fn a_converted_ps5_games_folders_are_tracked_each_in_its_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Astro Bot");
        crate::anyps5::tests::convert(&dir, "ASTRO BOT");
        let put = |rel: &str| {
            let file = dir.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"x").unwrap();
        };
        let (saves, memory) = (dir.join("_sd"), dir.join("_sd_mem"));
        let found = || {
            let game = crate::anyps5::Game::at(&dir).unwrap();
            let mut g = high(&game.slug, &memory);
            g.found_paths = game.saves();
            g
        };
        let row = |id: &str, label: &str, at: Option<&Path>| {
            let mut row = orphan(id, "emu-ps5-astro-bot");
            row.label = label.into();
            row.orphan = at.is_none();
            row.local_path = at.map(|p| p.display().to_string()).unwrap_or_default();
            row
        };
        let state = CliState::default();
        let tracked = |plan: &AutoTrackPlan| -> Vec<PathBuf> {
            plan.track
                .iter()
                .map(|g| g.found_paths[0].clone())
                .collect()
        };
        let adopted = |plan: AutoTrackPlan| -> Vec<(String, PathBuf)> {
            let ids = plan.adopt.into_iter().map(|(o, p)| (o.save_id, p));
            ids.collect()
        };

        put("_sd_mem/u1/slot0.bin");
        let plan = plan_auto_track(vec![found()], vec![], &state);
        assert_eq!(tracked(&plan), std::slice::from_ref(&memory));

        // The first folder shows up later, with the second already tracked.
        put("_sd/SAVE0/data.bin");
        let plan = plan_auto_track(vec![found()], vec![row("m", "2", Some(&memory))], &state);
        assert_eq!(tracked(&plan), std::slice::from_ref(&saves));
        assert!(plan.adopt.is_empty());

        // Another machine only uploaded the second: the first is new, not that one.
        let plan = plan_auto_track(vec![found()], vec![row("m", "2", None)], &state);
        assert_eq!(tracked(&plan), std::slice::from_ref(&saves));
        assert_eq!(adopted(plan), [("m".to_string(), memory.clone())]);

        // Taken out by the user: it stays out, and the other goes on.
        let mut without = CliState::default();
        without.decline_auto_track(memory.clone());
        let plan = plan_auto_track(vec![found()], vec![], &without);
        assert_eq!(tracked(&plan), std::slice::from_ref(&saves));

        // Never saved here, and the server has it: the folder is where it goes.
        std::fs::remove_dir_all(&saves).unwrap();
        let rows = vec![row("s", "main", None), row("m", "2", Some(&memory))];
        let plan = plan_auto_track(vec![found()], rows, &state);
        assert_eq!(adopted(plan), [("s".to_string(), saves)]);
    }

    #[test]
    fn a_converted_ps5_game_is_watched_by_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Astro Bot");
        crate::anyps5::tests::convert(&dir, "ASTRO BOT");
        let saves = dir.join("_sd");
        std::fs::create_dir_all(&saves).unwrap();
        let slug = "emu-ps5-astro-bot".to_string();
        let watched = watched_save_from(
            "id".into(),
            slug.clone(),
            slug,
            "main".into(),
            saves,
            None,
            Vec::new(),
            false,
            None,
            None,
        );
        assert_eq!(watched.steam_install_dir, Some(dir));
    }

    #[test]
    fn a_folder_taken_out_is_neither_tracked_nor_linked_again() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("slot.sav"), b"x").unwrap();
            dir
        };
        let kept = folder("Kept");
        let removed = folder("Removed/SaveGames");
        let in_cloud = folder("InCloud");

        let mut state = CliState::default();
        state.decline_auto_track(tmp.path().join("Removed"));
        state.decline_auto_track(in_cloud.clone());

        let plan = plan_auto_track(
            vec![
                high("kept", &kept),
                high("removed", &removed),
                high("in-cloud", &in_cloud),
            ],
            // Still on the server after the untrack: without the decline it would
            // be linked straight back.
            vec![orphan("a-1", "in-cloud")],
            &state,
        );
        let tracked: Vec<&str> = plan.track.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(tracked, vec!["kept"]);
        assert!(plan.adopt.is_empty());
        assert!(plan.probe.is_empty());
    }
}

#[cfg(test)]
mod folder_note_tests {
    use super::*;

    fn folder(files: &[&str], dirs: &[&str]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for f in files {
            std::fs::write(tmp.path().join(f), b"x").unwrap();
        }
        for d in dirs {
            std::fs::create_dir_all(tmp.path().join(d)).unwrap();
        }
        tmp
    }

    /// Three of the adds of 2026-10-01 that the dialog let through without a word.
    #[test]
    fn what_went_through_unnamed_has_a_name() {
        let iso = folder(&["Factorio.iso"], &[]);
        assert_eq!(shape_note(iso.path()), Some(FolderNote::InstallMedia));
        let rust = folder(&["Cargo.toml", "Cargo.lock"], &[".git", "src", "target"]);
        assert_eq!(shape_note(rust.path()), Some(FolderNote::CodeProject));
        let empty = folder(&[], &[]);
        assert_eq!(shape_note(empty.path()), Some(FolderNote::Empty));
    }

    #[test]
    fn what_the_os_leaves_behind_does_not_fill_a_folder() {
        let tmp = folder(&["desktop.ini", "Thumbs.db"], &[]);
        assert_eq!(shape_note(tmp.path()), Some(FolderNote::Empty));
    }

    #[test]
    fn a_bin_is_a_save_unless_a_cue_or_an_installer_sits_beside_it() {
        let save = folder(&["savegame.bin"], &[]);
        assert_eq!(shape_note(save.path()), None);
        let disc = folder(&["game.cue", "game.bin"], &[]);
        assert_eq!(shape_note(disc.path()), Some(FolderNote::InstallMedia));
        let gog = folder(&["setup_factorio_2.0.exe", "setup_factorio_2.0-1.bin"], &[]);
        assert_eq!(shape_note(gog.path()), Some(FolderNote::InstallMedia));
    }

    /// Factorio's saves are `.zip`, Wesnoth's `.gz`, Disco Elysium's a `.zip`
    /// with a `.jpg` beside it: an archive is a save until a disc image or an
    /// installer sits next to it.
    #[test]
    fn archives_alone_are_saves() {
        let factorio = folder(&["_autosave1.zip", "my base.zip"], &[]);
        assert_eq!(shape_note(factorio.path()), None);
        let disco = folder(&["autosave.ntwtf.zip", "autosave.jpg"], &[]);
        assert_eq!(shape_note(disco.path()), None);
        let wesnoth = folder(&["tutorial-auto-save1.gz"], &[]);
        assert_eq!(shape_note(wesnoth.path()), None);
        let download = folder(&["game.iso", "extras.zip", "readme.txt"], &[]);
        assert_eq!(shape_note(download.path()), Some(FolderNote::InstallMedia));
    }

    #[test]
    fn anything_else_beside_the_media_could_be_the_save() {
        let with_save = folder(&["game.iso", "slot1.sav"], &[]);
        assert_eq!(shape_note(with_save.path()), None);
        let with_folder = folder(&["game.iso"], &["saves"]);
        assert_eq!(shape_note(with_folder.path()), None);
        let with_readme = folder(&["game.iso", "readme.txt"], &[]);
        assert_eq!(
            shape_note(with_readme.path()),
            Some(FolderNote::InstallMedia)
        );
    }

    /// RPG Maker MV and other HTML5 games ship a `package.json` of their own.
    #[test]
    fn a_package_json_alone_is_not_a_code_project() {
        let game = folder(&["package.json", "Game.exe"], &["www"]);
        assert_eq!(shape_note(game.path()), None);
        let node = folder(&["package.json", "pnpm-lock.yaml"], &[]);
        assert_eq!(shape_note(node.path()), Some(FolderNote::CodeProject));
    }

    #[test]
    fn a_save_folder_says_nothing() {
        let tmp = folder(&["slot1.sav", "settings.ini"], &[]);
        assert_eq!(shape_note(tmp.path()), None);
    }

    #[test]
    fn the_backup_kinds_come_first() {
        let prefix = folder(&["system.reg", "user.reg"], &["drive_c", "dosdevices"]);
        assert_eq!(
            advise_folder(prefix.path(), None).kind,
            Some(FolderNote::WinePrefix)
        );
    }

    /// The self-hosted cap counts until it knows, and a folder under it is
    /// tracked as before.
    #[test]
    fn folder_exceeds_counts_until_it_knows() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Game");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.sav"), vec![0u8; 600]).unwrap();
        std::fs::write(dir.join("sub").join("b.sav"), vec![0u8; 600]).unwrap();
        assert!(folder_exceeds(&dir, 1000));
        assert!(!folder_exceeds(&dir, 1200));
    }
}

#[cfg(test)]
mod playtime_list_tests {
    use super::{merge_playtime_rows, playtime_game_rows, PlaytimeCandidate, PlaytimeGameInfo};
    use crate::state::{CliState, SaveState};
    use std::path::PathBuf;

    fn row(slug: &str, display_name: &str, excluded: bool) -> PlaytimeGameInfo {
        PlaytimeGameInfo {
            slug: slug.into(),
            display_name: display_name.into(),
            excluded,
            steam_app_id: None,
        }
    }

    #[test]
    fn the_list_is_installed_untracked_games_plus_opt_outs_no_longer_installed() {
        let mut state = CliState::default();
        // Rust is tracked as a real save: its hours count through that slot.
        state.saves.insert(
            "s1".into(),
            SaveState {
                local_path: PathBuf::from("/saves/rust"),
                game_slug: "rust".into(),
                label: "main".into(),
                last_backup_at: None,
                last_version_num: None,
                paused: false,
                left_to_steam: false,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
                set_hash: None,
                processes: Vec::new(),
                shared_processes: false,
            },
        );
        state.exclude_playtime("valorant".into());
        state.exclude_playtime("league-of-legends".into());

        let rows = playtime_game_rows(
            [
                "fortnite",
                "valorant",
                "rust",
                "not-in-the-catalogue",
                "fortnite",
            ],
            &state,
        );

        assert_eq!(
            rows,
            vec![
                row("fortnite", "Fortnite", false),
                row("league-of-legends", "League of Legends", true),
                row("valorant", "VALORANT", true),
            ]
        );
    }

    /// Installed, with hours or switched off, an ignored game is in none of them, and
    /// taking it back brings it as it was.
    #[test]
    fn an_ignored_game_leaves_the_list_and_stops_counting() {
        let mut state = CliState::default();
        state.exclude_playtime("valorant".into());
        for slug in ["fortnite", "valorant"] {
            state.add_ignored_slug(slug.into());
        }
        let installed = ["fortnite", "valorant", "rust"];
        let slugs = |state: &CliState| -> Vec<String> {
            playtime_game_rows(installed, state)
                .into_iter()
                .map(|r| r.slug)
                .collect()
        };
        assert_eq!(slugs(&state), ["rust"]);
        let uncounted = state.uncounted();
        assert!(uncounted.contains("fortnite") && uncounted.contains("valorant"));
        assert!(!uncounted.contains("rust"));

        for slug in ["fortnite", "valorant"] {
            state.remove_ignored_slug(slug);
        }
        assert_eq!(slugs(&state), ["fortnite", "rust", "valorant"]);
        assert!(!state.uncounted().contains("fortnite"));
        assert!(state.uncounted().contains("valorant"));
    }

    #[test]
    fn an_ignored_game_added_by_hand_counts_again() {
        let mut state = CliState::default();
        state.add_ignored_slug("rust".into());
        assert!(state.uncounted().contains("rust"));
        let save = serde_json::json!({
            "local_path": "/saves/rust", "game_slug": "rust", "label": "main"
        });
        state
            .saves
            .insert("s1".into(), serde_json::from_value(save).unwrap());
        assert!(!state.uncounted().contains("rust"));
        state.exclude_playtime("rust".into());
        assert!(state.uncounted().contains("rust"));
    }

    #[test]
    fn merge_playtime_rows_keeps_uninstalled_and_title_index_games_as_not_excluded() {
        let state = CliState::default();
        let rows = merge_playtime_rows(
            [
                PlaytimeCandidate {
                    slug: "war-selection".into(),
                    display_name: "War Selection".into(),
                    steam_app_id: Some(1022450),
                },
                PlaytimeCandidate {
                    slug: "war-selection".into(),
                    display_name: "War Selection".into(),
                    steam_app_id: None,
                },
                PlaytimeCandidate {
                    slug: "rust".into(),
                    display_name: "Rust".into(),
                    steam_app_id: Some(252490),
                },
            ],
            &state,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].slug, "rust");
        assert!(!rows[0].excluded);
        assert_eq!(rows[0].steam_app_id, Some(252490));
        assert_eq!(rows[1].slug, "war-selection");
        assert!(!rows[1].excluded);
        assert_eq!(rows[1].steam_app_id, Some(1022450));
    }

    /// It crosses the service's socket as JSON and lands in the UI's
    /// `PlaytimeGameInfo` type, field for field.
    #[test]
    fn a_row_keeps_the_field_names_the_ui_reads() {
        let json = serde_json::to_value(row("fortnite", "Fortnite", false)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "slug": "fortnite", "display_name": "Fortnite", "excluded": false })
        );
    }

    #[test]
    fn relink_cloud_ids_rekeys_diverged_row_and_keeps_new_local_rows() {
        use super::relink_cloud_ids;
        use crate::api::{CloudManifest, CloudManifestEntry};

        let mut state = CliState::default();
        state.saves.insert(
            "local-diverged".into(),
            SaveState {
                local_path: PathBuf::from("/saves/factorio"),
                game_slug: "factorio".into(),
                label: "main".into(),
                last_backup_at: None,
                last_version_num: Some(42),
                paused: false,
                left_to_steam: false,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
                set_hash: Some("cheap:content".into()),
                processes: vec!["factorio".into()],
                shared_processes: false,
            },
        );
        state.saves.insert(
            "brand-new-local".into(),
            SaveState {
                local_path: PathBuf::from("/saves/hades"),
                game_slug: "hades".into(),
                label: "main".into(),
                last_backup_at: None,
                last_version_num: None,
                paused: false,
                left_to_steam: false,
                preset: None,
                allow_device_local: None,
                backup_on_close: None,
                set_hash: None,
                processes: Vec::new(),
                shared_processes: false,
            },
        );

        let manifest = CloudManifest {
            generated_at: "2026-12-02T00:00:00Z".into(),
            saves: vec![CloudManifestEntry {
                save_id: "cloud-canonical".into(),
                game_slug: "factorio".into(),
                label: "main".into(),
                latest_version_num: 42,
                latest_parent_version: None,
                latest_size_bytes: 1024,
                latest_file_count: 1,
                latest_sha256: String::new(),
                updated_at: "2026-12-02T00:00:00Z".into(),
            }],
        };

        let replaced = relink_cloud_ids(&mut state, &manifest);
        assert_eq!(replaced, vec!["local-diverged".to_string()]);
        assert!(!state.saves.contains_key("local-diverged"));
        let canonical = state.saves.get("cloud-canonical").expect("relinked");
        assert_eq!(canonical.last_version_num, Some(42));
        assert_eq!(canonical.set_hash.as_deref(), Some("cheap:content"));
        assert!(
            state.saves.contains_key("brand-new-local"),
            "unuploaded local cloud row must not be dropped"
        );
    }
}
