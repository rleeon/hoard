//! The saves model at work next to the heuristic detector, in the mode the AI
//! channel sets.
//!
//! Both modes do the same thing: after each detection pass the model walks the
//! machine, and with "Send diagnostics" on, reports where it and the heuristic
//! disagree and what it thinks of each tracked folder. The walk is the model's only
//! word on a folder; nothing reads it any other way, so the two modes cannot
//! disagree about one. What differs is who listens:
//!
//! - `judge`: nobody. The heuristic still decides everything, and the walk only runs
//!   when there is someone to report to.
//! - `detector`: automatic mode. The model's folders replace the heuristic's save
//!   candidates in the report it tracks from. It may later take back only what it
//!   tracked itself (`CliState::ai_tracked`); on anything else, a folder the user
//!   chose included, it can only raise an alert.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::ai::channel::SavesMode;
use crate::ai::report;
use crate::detection::{
    path_is_inside, paths_overlap, Confidence, DetectedGame, DetectionReport, DetectionSource,
};
use crate::filegroup::{self, FileGroup};
use crate::state::{CliState, SaveState};

use super::explore::{
    explore_machine, title_of, ExploreFinding, ExploreOutcome, SeenFolder, UNNAMED,
};
use super::features::canonicalize_path;
use super::model::Decision;

/// Detection runs every ten minutes and a burst of heavy processes asks for more,
/// while save folders change slowly: a judge reuses a walk this recent.
const JUDGE_REUSE: Duration = Duration::from_secs(15 * 60);
/// What automatic mode tracks has to reflect the disk, so the detector's walk is
/// only shared by passes a moment apart.
const DETECTOR_REUSE: Duration = Duration::from_secs(2 * 60);
/// Folders the AI may stop tracking in one pass. More than this at once says the
/// model, not the disk, changed: none goes, and all of them become alerts.
const MAX_UNTRACKS_PER_PASS: usize = 3;
/// Disagreement rows per judge pass, well inside one telemetry batch.
const MAX_JUDGE_ROWS: usize = 60;
const JUDGE_SEEN_FILENAME: &str = "ai-judge-seen.json";

struct Walk {
    at: Instant,
    /// What the user had excluded then: with another list the walk is another.
    excluded: Vec<PathBuf>,
    outcome: Arc<ExploreOutcome>,
}

static LAST: Mutex<Option<Walk>> = Mutex::new(None);

/// The latest walk if it is recent enough, a new one otherwise. Blocking.
fn walk(max_age: Duration, excluded: &[PathBuf]) -> Arc<ExploreOutcome> {
    if let Ok(last) = LAST.lock() {
        if let Some(w) = last
            .as_ref()
            .filter(|w| w.at.elapsed() < max_age && w.excluded == excluded)
        {
            return Arc::clone(&w.outcome);
        }
    }
    let model = super::active_model();
    let outcome = Arc::new(explore_machine(&model, excluded));
    tracing::info!(
        findings = outcome.findings.len(),
        visited = outcome.visited,
        roots = outcome.roots,
        took_ms = outcome.took_ms,
        build = model.build_id,
        "ai explore: walked this machine"
    );
    if let Ok(mut last) = LAST.lock() {
        *last = Some(Walk {
            at: Instant::now(),
            excluded: excluded.to_vec(),
            outcome: Arc::clone(&outcome),
        });
    }
    outcome
}

fn p_of(f: &ExploreFinding) -> f32 {
    f.p_full.unwrap_or(f.p_route)
}

/// Runs at the end of every detection pass (`library::detect_filtered`), before the
/// ignored and excluded filters, so they apply to the model's folders as well.
pub async fn after_detection(report: &mut DetectionReport, state: &CliState) {
    let mode = super::mode();
    if mode == SavesMode::Off {
        return;
    }
    // Out before the comparison too: a folder the model may not look into is not
    // one it missed.
    crate::library::apply_excluded_paths(report, state);
    let excluded = state.excluded_paths.clone();
    let reporting = super::diagnostics_enabled() && super::has_shipping_session();
    let games = report.games.clone();
    let tracked: Vec<PathBuf> = state.saves.values().map(|s| s.local_path.clone()).collect();
    if mode == SavesMode::Judge {
        if reporting || report::sharing() {
            // Never in the way of the scan: the comparison goes out on its own.
            tokio::task::spawn_blocking(move || {
                let walked = walk(JUDGE_REUSE, &excluded);
                if reporting {
                    report_walk(mode, &games, &tracked, &walked);
                }
                share_walk(mode, &games, tracked, walked);
            });
        }
        return;
    }
    match tokio::task::spawn_blocking(move || walk(DETECTOR_REUSE, &excluded)).await {
        Ok(outcome) => {
            if reporting || report::sharing() {
                let walked = Arc::clone(&outcome);
                tokio::task::spawn_blocking(move || {
                    if reporting {
                        report_walk(mode, &games, &tracked, &walked);
                    }
                    share_walk(mode, &games, tracked, walked);
                });
            }
            let kept: Vec<PathBuf> = state.saves.values().map(|s| s.local_path.clone()).collect();
            // It reads the shared folders, so it stays off the async threads too.
            let mut settled = report.clone();
            let settled = tokio::task::spawn_blocking(move || {
                replace_candidates(&mut settled, &outcome, &kept);
                settled
            });
            match settled.await {
                Ok(settled) => *report = settled,
                Err(e) => {
                    tracing::warn!(error = %e, "ai detector: keeping the heuristic's games")
                }
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "ai detector: walk failed; keeping the heuristic's games")
        }
    }
}

/// What the latest walk said about `path`, without walking again: the model's word
/// for a correction the user just made. `None` when no walk reached it.
pub(crate) fn last_verdict(path: &Path) -> Option<SeenFolder> {
    let last = LAST.lock().ok()?;
    verdict_on(&last.as_ref()?.outcome, path).cloned()
}

// ---- the report

/// Hands the walk to [`report`], with what the heuristic had found by itself.
fn share_walk(
    mode: SavesMode,
    games: &[DetectedGame],
    tracked: Vec<PathBuf>,
    outcome: Arc<ExploreOutcome>,
) {
    let hoard = games
        .iter()
        .filter(|g| !g.needs_folder)
        .flat_map(|g| g.found_paths.iter().map(|p| (g.slug.clone(), p.clone())))
        .collect();
    let build = super::active_model().build_id;
    report::walk(outcome, hoard, tracked, build, mode.as_str());
}

/// Compares one walk with the heuristic's games and the tracked folders. The
/// heuristic's games are the ones it found before the detector replaced them.
fn report_walk(
    mode: SavesMode,
    games: &[DetectedGame],
    tracked: &[PathBuf],
    outcome: &ExploreOutcome,
) {
    let model = super::active_model();
    let mode_str = match mode {
        SavesMode::Detector => "detector",
        _ => "judge",
    };
    // Compared with links resolved, or one folder reached two ways reads as two.
    let theirs: Vec<(&str, &Path, PathBuf)> = games
        .iter()
        .filter(|g| !g.needs_folder && !matches!(g.source, DetectionSource::ManualOverride))
        .filter_map(|g| {
            g.found_paths
                .first()
                .map(|p| (g.slug.as_str(), p.as_path(), real(p)))
        })
        .collect();
    let tracked_real: Vec<PathBuf> = tracked.iter().map(|t| real(t)).collect();
    let found: Vec<(&ExploreFinding, PathBuf)> = outcome
        .findings
        .iter()
        .map(|f| (f, real(&f.path)))
        .collect();

    let mut agree = 0usize;
    let mut ai_only: Vec<&ExploreFinding> = Vec::new();
    for (f, f_real) in found.iter().filter(|(f, _)| f.decision == Decision::Track) {
        let known = theirs.iter().any(|(_, _, p)| paths_overlap(p, f_real))
            || tracked_real.iter().any(|t| paths_overlap(t, f_real));
        if known {
            agree += 1;
        } else {
            ai_only.push(f);
        }
    }
    let hoardd_only: Vec<(&str, &Path)> = theirs
        .iter()
        .filter(|(_, _, p)| !found.iter().any(|(_, f_real)| paths_overlap(f_real, p)))
        .map(|(slug, path, _)| (*slug, *path))
        .collect();

    let cache_path = crate::config::CliConfig::cache_dir()
        .ok()
        .map(|d| d.join(JUDGE_SEEN_FILENAME));
    let mut seen = super::load_seen_cache(cache_path.as_deref(), model.build_id);
    let summary_key = format!("summary|{agree}|{}|{}", ai_only.len(), hoardd_only.len());
    let mut dirty = false;
    if seen.keys.insert(summary_key) {
        dirty = true;
        tracing::info!(
            target: hoard_core::wire::TELEMETRY_TARGET,
            verdict = "ai_judge",
            kind = "summary",
            mode = mode_str,
            build = model.build_id,
            agree,
            ai_only = ai_only.len(),
            hoardd_only = hoardd_only.len(),
            took_ms = outcome.took_ms,
            visited = outcome.visited,
            "ai judge pass"
        );
    }
    let mut rows = 0usize;
    for f in ai_only {
        if rows >= MAX_JUDGE_ROWS {
            break;
        }
        if seen
            .keys
            .insert(format!("ai|{}|{}", f.slug, f.canonical_path))
        {
            dirty = true;
            rows += 1;
            tracing::info!(
                target: hoard_core::wire::TELEMETRY_TARGET,
                verdict = "ai_judge",
                kind = "ai_only",
                game = %f.slug,
                canon = %f.canonical_path,
                p = (p_of(f) * 1000.0).round() as i32,
                exact = f.is_catalog_exact,
                from_catalog = f.from_catalog,
                depth = f.depth,
                files = f.files,
                bytes = f.total_bytes,
                peek = f.peek_tag.as_deref().unwrap_or(""),
                "ai judge disagreement"
            );
        }
    }
    for (slug, path) in hoardd_only {
        if rows >= MAX_JUDGE_ROWS {
            break;
        }
        let canon = canonicalize_path(&path.to_string_lossy()).canonical_str;
        if seen.keys.insert(format!("hoardd|{slug}|{canon}")) {
            dirty = true;
            rows += 1;
            let ai = verdict_on(outcome, path);
            tracing::info!(
                target: hoard_core::wire::TELEMETRY_TARGET,
                verdict = "ai_judge",
                kind = "hoardd_only",
                game = slug,
                canon = %canon,
                ai_dec = ai.map_or("unseen", |v| v.decision),
                p = ai.map_or(-1, |v| (v.p * 1000.0).round() as i32),
                guard = ai.and_then(|v| v.guard).unwrap_or(""),
                "ai judge disagreement"
            );
        }
    }
    // Tracked folders are the closest thing to ground truth there is. One row per
    // folder and decision, so a folder comes back only when the model changes its
    // mind about it.
    let folders: BTreeSet<PathBuf> = tracked.iter().map(|p| filegroup::folder_of(p)).collect();
    for path in &folders {
        if rows >= MAX_JUDGE_ROWS {
            break;
        }
        let ai = verdict_on(outcome, path);
        let decision = ai.map_or("unseen", |v| v.decision);
        let canon = canonicalize_path(&path.to_string_lossy()).canonical_str;
        if seen.keys.insert(format!("tracked|{canon}|{decision}")) {
            dirty = true;
            rows += 1;
            tracing::info!(
                target: hoard_core::wire::TELEMETRY_TARGET,
                verdict = "ai_judge",
                kind = "tracked",
                canon = %canon,
                ai_dec = decision,
                walk = ai.map_or("", |v| v.outcome),
                p = ai.map_or(-1, |v| (v.p * 1000.0).round() as i32),
                guard = ai.and_then(|v| v.guard).unwrap_or(""),
                "ai judge on a tracked folder"
            );
        }
    }
    if dirty {
        super::save_seen_cache(cache_path.as_deref(), &seen);
    }
}

// ---- detector

/// What the heuristic found that stays the heuristic's in detector mode: what the
/// user pinned, games with no save folder yet, and phone saves, which the model
/// does not cover. An emulator's stays under the name the rules give it, the only
/// one two machines agree on, but whether it is a save is the model's to say
/// ([`settle_emulators`]).
fn stays_with_heuristic(g: &DetectedGame) -> bool {
    matches!(g.source, DetectionSource::ManualOverride)
        || g.needs_folder
        || is_emulated(g)
        || g.slug.starts_with("android-")
}

fn is_emulated(g: &DetectedGame) -> bool {
    g.slug.starts_with("emu-")
}

/// Marks a game the detector put in the report, so automatic mode knows to mark the
/// folder as the AI's once it tracks it.
pub const AI_REASON_PREFIX: &str = "ai:";

pub fn is_ai_detection(g: &DetectedGame) -> bool {
    g.path_reasons
        .first()
        .is_some_and(|r| r.starts_with(AI_REASON_PREFIX))
}

fn title_from_folder(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let generic = ["save", "saves", "savegames", "savegame", "saved", "content"];
    if generic.contains(&name.to_lowercase().as_str()) {
        if let Some(parent) = path.parent().and_then(|p| p.file_name()) {
            return parent.to_string_lossy().to_string();
        }
    }
    name
}

fn confidence_of(f: &ExploreFinding) -> Confidence {
    if f.decision == Decision::Track {
        Confidence::High
    } else {
        Confidence::Medium
    }
}

fn reason_of(f: &ExploreFinding) -> String {
    format!(
        "{AI_REASON_PREFIX} {} p={:.3}",
        f.decision.as_str(),
        p_of(f)
    )
}

fn worth_offering(f: &ExploreFinding) -> bool {
    matches!(f.decision, Decision::Track | Decision::Review) && !is_retroarch_plumbing(&f.path)
}

/// RetroArch keeps the BIOS files, the playlists and the thumbnails next to its
/// `saves`, and none of them is a game.
fn is_retroarch_plumbing(dir: &Path) -> bool {
    dir.parent()
        .is_some_and(|p| p.join("retroarch.cfg").is_file())
        && crate::emulators::save_root_at(dir).is_none()
}

/// The model's word on the emulators, in the shape a save needs. It judges folders,
/// and in an emulator's shared folder a save is one game's files, so what it says of
/// the folder goes for each game in it ([`filegroup::split`]). Where a game is a
/// folder of its own, the rules already have it by its title and only the model's
/// confidence is new. A folder it never reached stays as the rules left it.
fn settle_emulators(games: &mut Vec<DetectedGame>, outcome: &ExploreOutcome, kept: &[PathBuf]) {
    let mut folders: Vec<(PathBuf, Option<&ExploreFinding>)> = outcome
        .findings
        .iter()
        .filter(|f| worth_offering(f))
        .map(|f| (f.path.clone(), Some(f)))
        .collect();
    for g in games.iter().filter(|g| is_emulated(g)) {
        for p in &g.found_paths {
            if !folders.iter().any(|(dir, _)| path_is_inside(p, dir)) {
                folders.push((p.clone(), None));
            }
        }
    }
    // The emulators' own first and then by path, so that which folders fit under the
    // cap does not depend on the order the disk lists them in.
    folders.sort_by_cached_key(|(dir, _)| (!filegroup::is_loose_emulators(dir), dir.clone()));
    let is_new = |p: &Path| !kept.iter().any(|k| paths_overlap(k, p));
    let mut total = kept.len() + folders.iter().filter(|(dir, _)| is_new(dir)).count();
    for (dir, finding) in folders {
        let pinned = games
            .iter()
            .any(|g| !is_emulated(g) && g.found_paths.iter().any(|p| paths_overlap(p, &dir)));
        // One that is a save already goes on being one: its games apart would be a
        // second history of the same files. So does a subfolder of it.
        let whole = kept
            .iter()
            .any(|k| FileGroup::of(k).is_none() && path_is_inside(&dir, k));
        let inside: Vec<&PathBuf> = kept.iter().filter(|k| path_is_inside(k, &dir)).collect();
        let parts = (!pinned && !whole)
            .then(|| filegroup::split(&dir))
            .flatten()
            .filter(|parts| !inside.is_empty() || total + parts.len() <= filegroup::MAX_SAVES);
        let Some(parts) = parts else {
            let Some(f) = finding else { continue };
            for g in games.iter_mut().filter(|g| is_emulated(g)) {
                let settled = g.confidence == Confidence::High && f.decision != Decision::Track;
                if !settled && g.found_paths.iter().any(|p| paths_overlap(p, &dir)) {
                    g.confidence = confidence_of(f);
                    g.path_confidences = vec![confidence_of(f); g.found_paths.len()];
                    g.path_reasons = vec![reason_of(f); g.found_paths.len()];
                }
            }
            continue;
        };
        total += parts.iter().filter(|p| is_new(Path::new(&p.path))).count();
        // Doubt, or no word at all, never takes away what the rules were sure of. And a
        // folder of states it did look at, and doubts, has the emulator's word for it.
        let mut confidence = match finding {
            Some(_) if filegroup::holds_states(&dir) => Confidence::High,
            Some(f) => confidence_of(f),
            None => Confidence::Medium,
        };
        games.retain(|g| {
            let covered = is_emulated(g)
                && g.found_paths.iter().any(|p| paths_overlap(p, &dir))
                && !g.found_paths.iter().any(|p| inside.contains(&p));
            if covered && g.confidence == Confidence::High {
                confidence = Confidence::High;
            }
            !covered
        });
        let reason = finding.map(reason_of).unwrap_or_default();
        for part in parts {
            let path = PathBuf::from(part.path);
            if inside.iter().any(|k| path_is_inside(&path, k)) && !inside.contains(&&path) {
                continue;
            }
            // Two RetroArchs with the same game are one game with two folders.
            if let Some(g) = games.iter_mut().find(|g| g.slug == part.slug) {
                if !g.found_paths.contains(&path) {
                    let at = if confidence == Confidence::High && g.confidence != confidence {
                        0
                    } else {
                        g.found_paths.len()
                    };
                    g.found_paths.insert(at, path);
                    g.path_confidences.insert(at, confidence);
                    g.path_reasons.insert(at, reason.clone());
                    g.confidence = g.path_confidences[0];
                }
                continue;
            }
            games.push(DetectedGame {
                slug: part.slug,
                display_name: part.name,
                found_paths: vec![path],
                confidence,
                path_confidences: vec![confidence],
                path_reasons: vec![reason.clone()],
                source: DetectionSource::FilesystemHeuristic,
                steam_app_id: None,
                install_dir: None,
                needs_folder: false,
                steam_cloud: false,
                catalog_exact: Vec::new(),
            });
        }
    }
}

/// `kept`: the folders this machine already tracks.
fn replace_candidates(report: &mut DetectionReport, outcome: &ExploreOutcome, kept: &[PathBuf]) {
    let old = std::mem::take(&mut report.games);
    let mut games: Vec<DetectedGame> = Vec::new();
    let mut facts: HashMap<String, DetectedGame> = HashMap::new();
    for g in old {
        if stays_with_heuristic(&g) {
            games.push(g);
        } else {
            facts.insert(g.slug.clone(), g);
        }
    }
    settle_emulators(&mut games, outcome, kept);

    // One game per slug, its folders best first: two folders of one game are slots,
    // not two games.
    let mut by_slug: Vec<(String, Vec<&ExploreFinding>)> = Vec::new();
    for f in outcome.findings.iter().filter(|f| worth_offering(f)) {
        if games
            .iter()
            .any(|g| g.found_paths.iter().any(|p| paths_overlap(p, &f.path)))
        {
            continue;
        }
        // The catalogue's slugs are slugs already; a folder's name becomes one here.
        // A folder nothing names goes by the name the heuristic gave it, or it is left
        // out: a game called `4553` in the list helps nobody.
        let slug = if f.from_catalog {
            f.slug.clone()
        } else if f.slug == UNNAMED {
            match facts
                .values()
                .find(|g| g.found_paths.iter().any(|p| paths_overlap(p, &f.path)))
            {
                Some(g) => g.slug.clone(),
                None => continue,
            }
        } else {
            hoard_core::ids::slugify(&f.slug)
        };
        match by_slug.iter_mut().find(|(s, _)| *s == slug) {
            Some((_, list)) => list.push(f),
            None => by_slug.push((slug, vec![f])),
        }
    }

    for (slug, mut list) in by_slug {
        list.sort_by(|a, b| {
            let rank = |f: &ExploreFinding| (f.decision != Decision::Track) as u8;
            rank(a)
                .cmp(&rank(b))
                .then_with(|| p_of(b).total_cmp(&p_of(a)))
        });
        let known = facts.get(&slug);
        let entry = hoard_manifest::ludusavi::find_by_slug(&slug);
        // A game Steam names and the catalogue does not list.
        let owner = crate::steam_owner::of_folder(&list[0].path)
            .or_else(|| crate::steam_owner::by_cloud(&list[0].path))
            .filter(|o| o.slug == slug);
        let display_name = known
            .map(|g| g.display_name.clone())
            .or_else(|| entry.map(|e| e.display_name.to_string()))
            .or_else(|| owner.as_ref().map(|o| o.display_name.clone()))
            .or_else(|| title_of(list[0]))
            .unwrap_or_else(|| title_from_folder(&list[0].path));
        games.push(DetectedGame {
            slug: slug.clone(),
            display_name,
            found_paths: list.iter().map(|f| f.path.clone()).collect(),
            confidence: confidence_of(list[0]),
            path_confidences: list.iter().map(|f| confidence_of(f)).collect(),
            path_reasons: list.iter().map(|f| reason_of(f)).collect(),
            source: known
                .map(|g| g.source)
                .unwrap_or(DetectionSource::FilesystemHeuristic),
            steam_app_id: known
                .and_then(|g| g.steam_app_id)
                .or_else(|| entry.and_then(|e| e.steam_app_id))
                .or_else(|| owner.map(|o| o.app_id)),
            install_dir: known.and_then(|g| g.install_dir.clone()),
            needs_folder: false,
            steam_cloud: known.is_some_and(|g| g.steam_cloud),
            catalog_exact: list
                .iter()
                .filter(|f| f.is_catalog_exact)
                .map(|f| f.path.clone())
                .collect(),
        });
    }
    report.games = games;
}

// ---- taking back, and alerts

/// What the model now says about a folder it walked, if it walked it.
/// A game kept as its files is judged by the folder they are in.
fn verdict_on<'a>(outcome: &'a ExploreOutcome, path: &Path) -> Option<&'a SeenFolder> {
    let path = real(&filegroup::folder_of(path));
    outcome.seen.iter().find(|v| {
        crate::detection::path_is_inside(&v.real, &path)
            && crate::detection::path_is_inside(&path, &v.real)
    })
}

fn real(path: &Path) -> PathBuf {
    filegroup::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_on_disk(save: &SaveState) -> bool {
    filegroup::folder_of(&save.local_path).is_dir()
}

fn is_manual(state: &CliState, save: &SaveState) -> bool {
    let pinned = state.manual_paths.get(&save.game_slug).is_some_and(|p| {
        crate::detection::path_is_inside(p, &save.local_path)
            && crate::detection::path_is_inside(&save.local_path, p)
    });
    pinned || hoard_core::kernel::slots::slot_of(&save.label).is_some_and(|n| n > 1)
}

/// A folder the model rejects outright, read where it walked it. A folder it now
/// walks through as a container is not rejected: that is the model preferring a
/// subfolder, and the subfolder comes up as a finding of its own.
fn rejected_by_model(outcome: &ExploreOutcome, save: &SaveState) -> bool {
    let path = &save.local_path;
    // A console's folder inside a shared one it does track is tracked with it.
    let within_a_find = save.game_slug.starts_with("emu-")
        && outcome
            .findings
            .iter()
            .any(|f| worth_offering(f) && path_is_inside(&real(path), &real(&f.path)));
    // With the last state deleted the folder is no save to look at, and it is where a
    // restore puts them back.
    let states = save.game_slug.starts_with("emu-") && save.game_slug.ends_with("-states");
    !within_a_find
        && !states
        && verdict_on(outcome, path)
            .is_some_and(|v| v.decision == "REJECT" && v.outcome == "rejected")
}

/// Whether `saves` are more folders than the model may turn against in one pass.
/// Folders and not saves, since one word on a shared folder is a word on every game
/// in it.
fn too_many_at_once<'a>(saves: impl Iterator<Item = &'a Path>) -> bool {
    let folders: HashSet<PathBuf> = saves.map(filegroup::folder_of).collect();
    folders.len() > MAX_UNTRACKS_PER_PASS
}

/// Stops tracking one of the AI's own folders: the local row goes, the server's
/// copies stay, the folder is declined so neither detector brings it back, and the
/// mark goes with it. Recorded as the AI's doing, never as the user's: the user's
/// untracks are the signal the model is trained on.
pub fn take_back(save_id: &str, path: &Path) -> anyhow::Result<bool> {
    let (mut state, state_path) = CliState::load_default()?;
    let Some(save) = state.saves.get(save_id) else {
        return Ok(false);
    };
    if !state.is_ai_tracked(&save.local_path) {
        return Ok(false);
    }
    let slug = save.game_slug.clone();
    state.saves.remove(save_id);
    state.decline_auto_track(path.to_path_buf());
    state.keep_ai_tracked(path);
    state.save(&state_path)?;
    tracing::info!(
        target: hoard_core::wire::TELEMETRY_TARGET,
        verdict = "ai_untracked",
        game = %slug,
        canon = %canonicalize_path(&path.to_string_lossy()).canonical_str,
        build = super::active_build_id(),
        "ai detector took back a folder it had tracked"
    );
    Ok(true)
}

/// AI-tracked saves the model now rejects, ready to stop tracking: never one whose
/// disk is gone (an unplugged drive is not a wrong folder), and none at all when
/// there are more than a handful at once. Only in detector mode.
pub fn untrack_candidates(state: &CliState) -> Vec<(String, PathBuf)> {
    if super::mode() != SavesMode::Detector || state.ai_tracked.is_empty() {
        return Vec::new();
    }
    let outcome = walk(DETECTOR_REUSE, &state.excluded_paths);
    let out: Vec<(String, PathBuf)> = state
        .saves
        .iter()
        .filter(|(_, s)| state.is_ai_tracked(&s.local_path))
        .filter(|(_, s)| is_on_disk(s) && !crate::roots::volume_offline(&s.local_path))
        .filter(|(_, s)| rejected_by_model(&outcome, s))
        .map(|(id, s)| (id.clone(), s.local_path.clone()))
        .collect();
    if too_many_at_once(out.iter().map(|(_, p)| p.as_path())) {
        tracing::warn!(
            count = out.len(),
            "ai detector: too many folders to take back at once; none taken, all left as alerts"
        );
        return Vec::new();
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct AiAlert {
    pub save_id: String,
    pub game_slug: String,
    pub path: PathBuf,
    /// `manual_folder_rejected`: a folder the user chose, which the model reads as no
    /// save. `untrack_held`: one of the AI's own, kept because too many came at once.
    pub kind: &'static str,
    /// A folder the model would track for the same game instead, when it has one.
    pub suggested_path: Option<PathBuf>,
}

/// The alerts for the alert mark in the app, from the latest walk. Never computed
/// in `off` or `judge` mode: there the model decides nothing a user should act on.
pub fn alerts(state: &CliState) -> Vec<AiAlert> {
    if super::mode() != SavesMode::Detector {
        return Vec::new();
    }
    let outcome = walk(JUDGE_REUSE, &state.excluded_paths);
    let held: HashSet<PathBuf> = {
        let ai_rejected: Vec<&SaveState> = state
            .saves
            .values()
            .filter(|s| state.is_ai_tracked(&s.local_path) && is_on_disk(s))
            .filter(|s| rejected_by_model(&outcome, s))
            .collect();
        if too_many_at_once(ai_rejected.iter().map(|s| s.local_path.as_path())) {
            ai_rejected.iter().map(|s| s.local_path.clone()).collect()
        } else {
            HashSet::new()
        }
    };
    let mut out: Vec<AiAlert> = Vec::new();
    let mut saves: Vec<(&String, &SaveState)> = state.saves.iter().collect();
    saves.sort_by_key(|(_, s)| &s.local_path);
    for (id, s) in saves {
        // The model said it of the folder, so the games in it share one alert.
        let folder = filegroup::folder_of(&s.local_path);
        if [&folder, &s.local_path]
            .iter()
            .any(|p| state.is_ai_alert_dismissed(p))
            || out.iter().any(|a| a.path == folder)
            || !is_on_disk(s)
        {
            continue;
        }
        let kind = if held.contains(&s.local_path) {
            "untrack_held"
        } else if !state.is_ai_tracked(&s.local_path)
            && is_manual(state, s)
            && rejected_by_model(&outcome, s)
        {
            "manual_folder_rejected"
        } else {
            continue;
        };
        let suggested_path = outcome
            .findings
            .iter()
            .filter(|f| f.decision == Decision::Track && f.slug == s.game_slug)
            .find(|f| !paths_overlap(&f.path, &s.local_path))
            .map(|f| f.path.clone());
        out.push(AiAlert {
            save_id: id.clone(),
            game_slug: s.game_slug.clone(),
            path: folder,
            kind,
            suggested_path,
        });
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct AiView {
    pub alerts: Vec<AiAlert>,
    /// Tracked folders the AI may still take back: where the app offers "Keep".
    pub ai_tracked: Vec<PathBuf>,
}

/// The alerts and the AI's own folders, from this machine's state as it is on disk.
pub fn view_now() -> anyhow::Result<AiView> {
    let (state, _) = CliState::load_default()?;
    let ai_tracked = state
        .saves
        .values()
        .filter(|s| state.is_ai_tracked(&s.local_path))
        .map(|s| s.local_path.clone())
        .collect();
    Ok(AiView {
        alerts: alerts(&state),
        ai_tracked,
    })
}

/// "Keep": the folder stops being the AI's, so nothing it decides later can take it
/// back, and its alert goes.
pub fn keep(path: &Path) -> anyhow::Result<()> {
    let (mut state, state_path) = CliState::load_default()?;
    state.keep_ai_tracked(path);
    state.dismiss_ai_alert(path.to_path_buf());
    state.save(&state_path)?;
    tracing::info!(
        target: hoard_core::wire::TELEMETRY_TARGET,
        verdict = "ai_kept",
        canon = %canonicalize_path(&path.to_string_lossy()).canonical_str,
        build = super::active_build_id(),
        "user kept a folder the ai tracked"
    );
    Ok(())
}

pub fn dismiss_alert(path: &Path) -> anyhow::Result<()> {
    let (mut state, state_path) = CliState::load_default()?;
    state.dismiss_ai_alert(path.to_path_buf());
    state.save(&state_path)?;
    tracing::info!(
        target: hoard_core::wire::TELEMETRY_TARGET,
        verdict = "ai_alert_dismissed",
        canon = %canonicalize_path(&path.to_string_lossy()).canonical_str,
        build = super::active_build_id(),
        "user dismissed an ai alert"
    );
    Ok(())
}

/// Seeds the walk cache, for tests that need a fixed outcome.
#[cfg(test)]
pub(crate) fn set_walk_for_test(outcome: ExploreOutcome) {
    if let Ok(mut last) = LAST.lock() {
        *last = Some(Walk {
            at: Instant::now(),
            excluded: Vec::new(),
            outcome: Arc::new(outcome),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::DetectionStats;

    fn finding(path: &Path, slug: &str, decision: Decision, p: f32) -> ExploreFinding {
        ExploreFinding {
            path: path.to_path_buf(),
            virtual_path: path.to_string_lossy().into_owned(),
            canonical_path: path.to_string_lossy().into_owned(),
            slug: slug.to_string(),
            from_catalog: true,
            is_catalog_exact: false,
            dangerous_zone: false,
            leaf_is_save_named: false,
            depth: 2,
            decision,
            p_route: p,
            p_full: Some(p),
            hard_guard: None,
            peek_tag: None,
            peek_names: Vec::new(),
            discard_reason: None,
            files: 3,
            subdirs: 0,
            total_bytes: 1024,
        }
    }

    fn game(slug: &str, path: &str, source: DetectionSource) -> DetectedGame {
        DetectedGame {
            slug: slug.to_string(),
            display_name: slug.to_string(),
            found_paths: vec![PathBuf::from(path)],
            confidence: Confidence::High,
            path_confidences: vec![Confidence::High],
            path_reasons: vec!["heuristic".to_string()],
            source,
            steam_app_id: Some(42),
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

    fn outcome(
        findings: Vec<ExploreFinding>,
        seen: Vec<(PathBuf, &'static str, &'static str)>,
    ) -> ExploreOutcome {
        ExploreOutcome {
            findings,
            seen: seen
                .into_iter()
                .map(|(path, decision, outcome)| SeenFolder {
                    real: real(&path),
                    decision,
                    outcome,
                    p: 0.0,
                    guard: None,
                })
                .collect(),
            took_ms: 0,
            visited: 0,
            roots: 0,
        }
    }

    #[test]
    fn the_detector_replaces_the_heuristics_folders_but_not_what_the_user_pinned() {
        let mut r = report(vec![
            game("pinned", "/saves/pinned", DetectionSource::ManualOverride),
            game(
                "guessed",
                "/saves/guessed-wrong",
                DetectionSource::FilesystemHeuristic,
            ),
            game(
                "emu-dolphin-gc",
                "/emu/gc",
                DetectionSource::FilesystemHeuristic,
            ),
        ]);
        let o = outcome(
            vec![
                finding(
                    Path::new("/saves/guessed/Saves"),
                    "guessed",
                    Decision::Track,
                    0.97,
                ),
                finding(
                    Path::new("/saves/guessed/Backup"),
                    "guessed",
                    Decision::Review,
                    0.6,
                ),
                finding(
                    Path::new("/saves/pinned/sub"),
                    "pinned",
                    Decision::Track,
                    0.9,
                ),
            ],
            Vec::new(),
        );
        replace_candidates(&mut r, &o, &[]);
        let slugs: Vec<&str> = r.games.iter().map(|g| g.slug.as_str()).collect();
        assert_eq!(slugs, ["pinned", "emu-dolphin-gc", "guessed"]);
        let pinned = &r.games[0];
        assert_eq!(
            pinned.found_paths,
            [PathBuf::from("/saves/pinned")],
            "a pin is never replaced"
        );
        let ai = &r.games[2];
        assert!(is_ai_detection(ai));
        assert_eq!(
            ai.found_paths[0],
            PathBuf::from("/saves/guessed/Saves"),
            "track before review"
        );
        assert_eq!(ai.confidence, Confidence::High);
        assert_eq!(ai.path_confidences[1], Confidence::Medium);
        assert_eq!(
            ai.steam_app_id,
            Some(42),
            "the heuristic's facts about the game stay"
        );
        assert!(!is_ai_detection(pinned));
    }

    /// A machine with RetroArch, where the rules have the folder as one save.
    fn retroarch() -> (tempfile::TempDir, PathBuf, DetectionReport) {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("retroarch/saves");
        for f in [
            "Kirby (USA).srm",
            "Metroid (USA).srm",
            "PSP/SAVEDATA/A/D.BIN",
        ] {
            let p = saves.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, f).unwrap();
        }
        let rules = report(vec![game(
            "emu-retroarch",
            saves.to_str().unwrap(),
            DetectionSource::FilesystemHeuristic,
        )]);
        (tmp, saves, rules)
    }

    fn listed(r: &DetectionReport) -> Vec<(&str, Confidence, bool)> {
        r.games
            .iter()
            .map(|g| (g.slug.as_str(), g.confidence, is_ai_detection(g)))
            .collect()
    }

    #[test]
    fn what_the_model_says_of_a_shared_folder_goes_for_each_game_in_it() {
        use Confidence::{High, Medium};
        let (_tmp, saves, rules) = retroarch();
        let seen = |d| outcome(vec![finding(&saves, "retroarch", d, 0.97)], Vec::new());

        let mut r = rules.clone();
        replace_candidates(&mut r, &seen(Decision::Track), &[]);
        assert_eq!(
            listed(&r),
            [
                ("emu-kirby", High, true),
                ("emu-metroid", High, true),
                ("emu-retroarch-psp", High, true),
            ]
        );
        // Where the model never went the rules still have it, game by game and as
        // sure as they were.
        for sure in [High, Medium] {
            let mut r = rules.clone();
            r.games[0].confidence = sure;
            replace_candidates(&mut r, &outcome(Vec::new(), Vec::new()), &[]);
            assert_eq!(r.games.len(), 3);
            assert!(listed(&r).iter().all(|(_, c, ai)| *c == sure && !ai));
        }

        // A folder tracked whole stays whole. One tracked by game goes on by game.
        let mut r = rules.clone();
        replace_candidates(&mut r, &seen(Decision::Track), std::slice::from_ref(&saves));
        assert_eq!(listed(&r), [("emu-retroarch", High, true)]);
        let mut many = vec![saves.join("Kirby (USA).*")];
        let mut r = rules.clone();
        replace_candidates(&mut r, &seen(Decision::Track), &many);
        assert_eq!(r.games.len(), 3);
        // And with no watchers to spare it is one save, unless it already is not.
        many.extend((0..filegroup::MAX_SAVES).map(|i| PathBuf::from(format!("/g/{i}"))));
        let mut r = rules.clone();
        replace_candidates(&mut r, &seen(Decision::Track), &many[1..]);
        assert_eq!(listed(&r), [("emu-retroarch", High, true)]);
        let mut r = rules;
        replace_candidates(&mut r, &seen(Decision::Track), &many);
        assert_eq!(r.games.len(), 3);
    }

    #[test]
    fn a_folder_already_taken_apart_goes_on_taking_new_games() {
        let (_tmp, saves, rules) = retroarch();
        let o = outcome(
            vec![finding(&saves, "retroarch", Decision::Track, 0.97)],
            Vec::new(),
        );
        // PSP is a whole folder in there, and that does not make the rest one.
        let mut r = rules.clone();
        replace_candidates(&mut r, &o, &[saves.join("PSP")]);
        assert_eq!(
            r.games.iter().map(|g| g.slug.as_str()).collect::<Vec<_>>(),
            ["emu-kirby", "emu-metroid", "emu-retroarch-psp"]
        );
        // A console tracked whole before this stays so, next to the new games.
        std::fs::create_dir_all(saves.join("snes")).unwrap();
        std::fs::write(saves.join("snes/Zelda (USA).srm"), b"z").unwrap();
        let mut r = report(vec![game(
            "emu-retroarch-snes",
            saves.join("snes").to_str().unwrap(),
            DetectionSource::FilesystemHeuristic,
        )]);
        replace_candidates(&mut r, &o, &[saves.join("snes")]);
        let mut slugs: Vec<&str> = r.games.iter().map(|g| g.slug.as_str()).collect();
        slugs.sort_unstable();
        assert_eq!(
            slugs,
            [
                "emu-kirby",
                "emu-metroid",
                "emu-retroarch-psp",
                "emu-retroarch-snes"
            ]
        );
    }

    #[test]
    fn leaving_every_game_out_does_not_bring_the_folder_back() {
        let (_tmp, saves, mut r) = retroarch();
        let o = outcome(
            vec![finding(&saves, "retroarch", Decision::Track, 0.97)],
            Vec::new(),
        );
        replace_candidates(&mut r, &o, &[]);
        let state = CliState {
            excluded_paths: r.games.iter().map(|g| g.found_paths[0].clone()).collect(),
            ..Default::default()
        };
        crate::library::apply_excluded_paths(&mut r, &state);
        assert!(r.games.is_empty(), "{:?}", r.games);
    }

    #[test]
    fn the_watchers_are_counted_over_every_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("retroarch");
        for (dir, ext) in [("saves", "srm"), ("states", "state")] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            for i in 0..60 {
                std::fs::write(root.join(dir).join(format!("Game {i}.{ext}")), b"x").unwrap();
            }
        }
        let rules = |slug: &str, dir: &str| {
            let path = root.join(dir);
            game(
                slug,
                path.to_str().unwrap(),
                DetectionSource::FilesystemHeuristic,
            )
        };
        let mut r = report(vec![
            rules("emu-retroarch", "saves"),
            rules("emu-retroarch-states", "states"),
        ]);
        replace_candidates(&mut r, &outcome(Vec::new(), Vec::new()), &[]);
        assert_eq!(r.games.len(), 61);
        assert!(r.games.iter().any(|g| g.slug == "emu-retroarch-states"));

        // The disk lists folders in any order, and the same one has to be split.
        let find = |dir: &str| finding(&root.join(dir), "retroarch", Decision::Track, 0.97);
        let list = |finds| {
            let mut r = report(Vec::new());
            replace_candidates(&mut r, &outcome(finds, Vec::new()), &[]);
            let mut slugs: Vec<String> = r.games.into_iter().map(|g| g.slug).collect();
            slugs.sort();
            slugs
        };
        let one_way = list(vec![find("saves"), find("states")]);
        assert_eq!(one_way, list(vec![find("states"), find("saves")]));
        assert_eq!(one_way.len(), 61);
    }

    /// The model may get to an emulator's states with or without the rules, and the
    /// games in there have to be the same ones.
    #[test]
    fn states_named_by_id_are_the_same_games_for_the_model_and_the_rules() {
        use Confidence::{High, Medium};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("PCSX2/sstates");
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "SLUS-20312 (5B2C1F4A).01.p2s",
            "SLES-50330 (0A1B2C3D).02.p2s",
        ] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let parts = filegroup::split(&dir).unwrap();
        let by_rules = || {
            report(
                parts
                    .iter()
                    .map(|p| game(&p.slug, &p.path, DetectionSource::FilesystemHeuristic))
                    .collect(),
            )
        };
        let slugs = [
            "emu-pcsx2-sles-50330-0a1b2c3d-states",
            "emu-pcsx2-slus-20312-5b2c1f4a-states",
        ];
        let model = |d| outcome(vec![finding(&dir, "pcsx2", d, 0.97)], Vec::new());
        // Its doubt counts as a yes: the files have the names only the emulator gives.
        for d in [Decision::Track, Decision::Review] {
            for mut r in [by_rules(), report(Vec::new())] {
                replace_candidates(&mut r, &model(d), &[]);
                assert_eq!(listed(&r), slugs.map(|s| (s, High, true)));
            }
        }
        let mut r = by_rules();
        for g in &mut r.games {
            g.confidence = Medium;
        }
        replace_candidates(&mut r, &outcome(Vec::new(), Vec::new()), &[]);
        assert_eq!(listed(&r), slugs.map(|s| (s, Medium, false)));

        // Somebody who already keeps the folder whole goes on with it.
        let mut r = report(Vec::new());
        replace_candidates(&mut r, &model(Decision::Track), std::slice::from_ref(&dir));
        assert!(r.games.iter().all(|g| !g.slug.ends_with("-states")));
    }

    #[test]
    fn two_retroarchs_with_the_same_game_are_one_game() {
        let (_a, one, rules) = retroarch();
        let (_b, two, _) = retroarch();
        let o = outcome(
            vec![
                finding(&one, "retroarch", Decision::Review, 0.8),
                finding(&two, "retroarch", Decision::Track, 0.97),
            ],
            Vec::new(),
        );
        let mut r = rules;
        r.games[0].confidence = Confidence::Medium;
        replace_candidates(&mut r, &o, &[]);
        assert_eq!(r.games.len(), 3);
        for g in &r.games {
            // The sure one first: it is the one automatic mode tracks.
            assert!(g.found_paths[0].starts_with(&two), "{g:?}");
            assert_eq!((g.found_paths.len(), g.confidence), (2, Confidence::High));
            assert_eq!(g.path_confidences[1], Confidence::Medium);
        }
    }

    #[test]
    fn an_emulators_title_keeps_its_name_and_doubt_never_lowers_it() {
        let title = "/rpcs3/dev_hdd0/home/00000001/savedata/BLES01807";
        let run = |rules: Confidence, d| {
            let mut g = game(
                "emu-rpcs3-bles01807",
                title,
                DetectionSource::FilesystemHeuristic,
            );
            g.confidence = rules;
            let mut r = report(vec![g]);
            let o = outcome(vec![finding(Path::new(title), "rpcs3", d, 0.8)], Vec::new());
            replace_candidates(&mut r, &o, &[]);
            assert_eq!(r.games.len(), 1);
            assert_eq!(r.games[0].slug, "emu-rpcs3-bles01807");
            r.games[0].confidence
        };
        assert_eq!(run(Confidence::Medium, Decision::Track), Confidence::High);
        assert_eq!(run(Confidence::High, Decision::Review), Confidence::High);
        assert_eq!(
            run(Confidence::Medium, Decision::Review),
            Confidence::Medium
        );
    }

    /// One test, since the mode is process-wide.
    #[test]
    fn the_ai_takes_back_only_its_own_folders_and_never_many_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mine = tmp.path().join("mine");
        let users = tmp.path().join("users");
        let old = tmp.path().join("old-1-3-1");
        for d in [&mine, &users, &old] {
            std::fs::create_dir_all(d).unwrap();
        }
        let save = |slug: &str, path: &Path| SaveState {
            local_path: path.to_path_buf(),
            game_slug: slug.to_string(),
            label: "default".to_string(),
            last_backup_at: None,
            last_version_num: None,
            paused: false,
            left_to_steam: false,
            preset: None,
            allow_device_local: None,
            backup_on_close: None,
            set_hash: None,
            processes: vec![],
            shared_processes: false,
        };
        let mut state = CliState::default();
        state.saves.insert("s-mine".into(), save("mine", &mine));
        state.saves.insert("s-users".into(), save("users", &users));
        state.saves.insert("s-old".into(), save("old", &old));
        state.manual_paths.insert("users".into(), users.clone());
        state.mark_ai_tracked(mine.clone());
        // Its states deleted, which is when their copies are needed.
        let states = tmp.path().join("PPSSPP_STATE");
        std::fs::create_dir_all(&states).unwrap();
        let of_one = states.join("ULUS10160_1.03.*");
        let slug = "emu-ppsspp-ulus10160-1-03-states";
        state.saves.insert("s-states".into(), save(slug, &of_one));
        state.mark_ai_tracked(of_one);
        let better = tmp.path().join("users-real");
        set_walk_for_test(outcome(
            vec![finding(&better, "users", Decision::Track, 0.95)],
            vec![
                (mine.clone(), "REJECT", "rejected"),
                (users.clone(), "REJECT", "rejected"),
                (old.clone(), "REJECT", "rejected"),
                (states.canonicalize().unwrap(), "REJECT", "rejected"),
            ],
        ));

        let _switches = crate::ai::channel::switches_lock();
        let before = crate::ai_triage::mode();
        crate::ai_triage::set_mode(SavesMode::Judge);
        assert!(
            untrack_candidates(&state).is_empty(),
            "a judge takes nothing back"
        );
        assert!(alerts(&state).is_empty(), "a judge raises no alerts");

        crate::ai_triage::set_mode(SavesMode::Detector);
        let back = untrack_candidates(&state);
        assert_eq!(
            back,
            [("s-mine".to_string(), mine.clone())],
            "the 1.3.1 folder and the user's stay"
        );
        let a = alerts(&state);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, "manual_folder_rejected");
        assert_eq!(a[0].path, users);
        assert_eq!(a[0].suggested_path.as_deref(), Some(better.as_path()));

        state.dismiss_ai_alert(users.clone());
        assert!(alerts(&state).is_empty(), "a dismissed alert stays hidden");

        state.keep_ai_tracked(&mine);
        assert!(
            untrack_candidates(&state).is_empty(),
            "a kept folder is the user's"
        );

        // Over the cap nothing goes, and every one of them is an alert instead.
        let mut seen = Vec::new();
        for i in 0..=MAX_UNTRACKS_PER_PASS {
            let d = tmp.path().join(format!("ai-{i}"));
            std::fs::create_dir_all(&d).unwrap();
            state
                .saves
                .insert(format!("s-ai-{i}"), save(&format!("ai{i}"), &d));
            state.mark_ai_tracked(d.clone());
            seen.push((d, "REJECT", "rejected"));
        }
        set_walk_for_test(outcome(Vec::new(), seen));
        assert!(untrack_candidates(&state).is_empty());
        let held = alerts(&state);
        assert_eq!(held.len(), MAX_UNTRACKS_PER_PASS + 1);
        assert!(held.iter().all(|a| a.kind == "untrack_held"));

        // A folder the model now walks through as a container is not rejected.
        set_walk_for_test(outcome(
            Vec::new(),
            vec![(tmp.path().join("ai-0"), "REJECT", "descend")],
        ));
        assert!(untrack_candidates(&state).is_empty());

        // Sixty games of one folder are one folder, next to the others.
        let mut state = CliState::default();
        let shared = tmp.path().join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        for i in 0..60 {
            let game = shared.join(format!("Game {i}.*"));
            let id = format!("s-game-{i}");
            state
                .saves
                .insert(id, save(&format!("emu-game-{i}"), &game));
            state.mark_ai_tracked(game);
        }
        state.saves.insert("s-mine".into(), save("mine", &mine));
        state.mark_ai_tracked(mine.clone());
        let mut seen = vec![
            (shared.clone(), "REJECT", "rejected"),
            (mine.clone(), "REJECT", "rejected"),
        ];
        set_walk_for_test(outcome(Vec::new(), seen.clone()));
        assert_eq!(untrack_candidates(&state).len(), 61);
        assert!(alerts(&state).is_empty());
        // Past the cap it is one alert for the folder, and "Keep" takes them all.
        for i in 0..MAX_UNTRACKS_PER_PASS {
            let d = tmp.path().join(format!("ai-{i}"));
            state
                .saves
                .insert(format!("s-ai-{i}"), save(&format!("ai{i}"), &d));
            state.mark_ai_tracked(d.clone());
            seen.push((d, "REJECT", "rejected"));
        }
        set_walk_for_test(outcome(Vec::new(), seen.clone()));
        assert!(untrack_candidates(&state).is_empty());
        let held = alerts(&state);
        assert_eq!(held.len(), MAX_UNTRACKS_PER_PASS + 2);
        assert!(held.iter().any(|a| a.path == shared));
        state.keep_ai_tracked(&shared);
        assert_eq!(state.ai_tracked.len(), MAX_UNTRACKS_PER_PASS + 1);
        // A console's folder inside one it tracks goes with that one.
        let mut state = CliState::default();
        let console = shared.join("snes");
        std::fs::create_dir_all(&console).unwrap();
        let game = console.join("Zelda.*");
        state
            .saves
            .insert("s-zelda".into(), save("emu-snes-zelda", &game));
        state.mark_ai_tracked(game);
        set_walk_for_test(outcome(
            vec![finding(&shared, "retroarch", Decision::Track, 0.97)],
            vec![(console, "REJECT", "rejected")],
        ));
        assert!(untrack_candidates(&state).is_empty());

        crate::ai_triage::set_mode(before);
    }

    #[test]
    fn a_disk_with_another_system_on_it_is_told_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let linux = tmp.path().join("z");
        for d in ["home", "etc", "usr"] {
            std::fs::create_dir_all(linux.join(d)).unwrap();
        }
        let windows = tmp.path().join("d");
        std::fs::create_dir_all(windows.join("Windows/System32")).unwrap();
        std::fs::create_dir_all(windows.join("Users")).unwrap();
        let games = tmp.path().join("g");
        std::fs::create_dir_all(games.join("Games")).unwrap();
        use super::super::explore::looks_like_other_system;
        use super::super::features::{OS_LINUX, OS_WINDOWS};
        assert!(looks_like_other_system(&linux, OS_WINDOWS));
        assert!(looks_like_other_system(&windows, OS_LINUX));
        assert!(!looks_like_other_system(&games, OS_WINDOWS));
        // On Windows `/` is the system drive, with a Windows on it.
        #[cfg(not(windows))]
        assert!(
            !looks_like_other_system(Path::new("/"), OS_LINUX),
            "this system's own root"
        );
    }

    /// Read-only: walks this machine's real folders and prints what the model would
    /// track. `cargo test -p hoard-agent --lib -- --ignored walk_this_machine --nocapture`
    #[test]
    #[ignore = "walks this machine's real folders"]
    fn walk_this_machine() {
        let os_kind = super::super::features::host_os_kind();
        for d in crate::roots::internal_drive_roots(crate::manifest::Os::current()) {
            let other = super::super::explore::looks_like_other_system(&d, os_kind);
            eprintln!("drive {} other_system={other}", d.display());
        }
        let o = walk(Duration::ZERO, &[]);
        eprintln!(
            "roots {} visited {} took {} ms",
            o.roots, o.visited, o.took_ms
        );
        for f in &o.findings {
            eprintln!(
                "{:6} {:.3} {:28} {}",
                f.decision.as_str(),
                p_of(f),
                f.slug,
                f.path.display()
            );
        }
    }

    /// A tracked folder reached through a link gets the walk's word on the folder it
    /// links to: the laptop that showed it tracks its Proton saves under
    /// `~/.steam/steam`, and the walk comes in through `~/.steam/debian-installation`.
    #[cfg(unix)]
    #[test]
    fn a_folder_reached_through_a_link_has_the_walks_verdict() {
        let tmp = tempfile::tempdir().unwrap();
        let library = tmp.path().join("debian-installation");
        let saves = library.join("compatdata/977400/pfx/saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::os::unix::fs::symlink(&library, tmp.path().join("steam")).unwrap();

        let o = outcome(
            Vec::new(),
            vec![(saves.canonicalize().unwrap(), "TRACK", "listed")],
        );
        let through_link = tmp.path().join("steam/compatdata/977400/pfx/saves");
        assert_eq!(
            verdict_on(&o, &through_link).map(|v| v.decision),
            Some("TRACK")
        );
        assert!(verdict_on(&o, &tmp.path().join("steam/compatdata")).is_none());
    }
}
