//! Shadow-mode AI save-path triage observer.
//!
//! Evaluates candidate directories, tracked saves, dedicated save roots, and
//! human corrections using the pure-Rust triage model without altering any
//! detection or tracking behavior. Strictly gated on `prefs.anonymous_telemetry`
//! ("Send diagnostics") and deduplicated on disk per `model.build_id` so normal
//! detection ticks incur near-zero overhead after the first pass.

pub mod explore;
pub mod features;
pub mod judge;
pub mod model;
pub mod store;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::ai::channel::SavesMode;
use crate::correlation::CorrelationStore;
use crate::detection::{Confidence, DetectedGame, DetectionSource};
use crate::manifest::Os;
use crate::pathexpand::expand_path;
use crate::state::CliState;

use self::features::{
    canonicalize_path, host_os_kind, is_nongame_app_dir, scan_disk_features, CanonicalPath,
    CatalogContext, DiskFeatures, DISK_FEATURE_COUNT, OS_LINUX, OS_MACOS, OS_WINDOWS,
};
use self::model::{Decision, TriageModel, TriageOutput};

pub use self::store::{active_build_id, active_model, reload_from_bytes};

pub const SCHEMA_VERSION: u32 = features::FEATURE_SCHEMA_VERSION;

static MODE: AtomicU8 = AtomicU8::new(1);

/// Set by the AI channel; `judge` until it has spoken.
pub fn set_mode(mode: SavesMode) {
    let v = match mode {
        SavesMode::Off => 0,
        SavesMode::Judge => 1,
        SavesMode::Detector => 2,
    };
    MODE.store(v, Ordering::Relaxed);
}

pub fn mode() -> SavesMode {
    match MODE.load(Ordering::Relaxed) {
        0 => SavesMode::Off,
        2 => SavesMode::Detector,
        _ => SavesMode::Judge,
    }
}

const SEEN_CACHE_FILENAME: &str = "ai-triage-seen.json";
/// Cap on novel root-scan directories shipped per model build so the initial
/// shadow batch stays well inside `logship`'s 500-entry POST and 2048 channel.
const MAX_ROOT_SCAN_PER_BUILD: usize = 250;
const MAX_CHILDREN_PER_ROOT: usize = 120;
const MAX_SEEN_KEYS: usize = 10_000;

#[derive(Debug, Default, Serialize, Deserialize)]
struct SeenCache {
    build_id: u32,
    keys: HashSet<String>,
}

/// True only when the user has "Send diagnostics" enabled in `prefs.json`.
pub fn diagnostics_enabled() -> bool {
    crate::prefs::Prefs::load_default()
        .map(|(p, _)| p.anonymous_telemetry)
        .unwrap_or(false)
}

/// Matches `logship::current_session`: avoids marking keys as seen before a
/// session exists, while `logship` would still discard the channel.
fn has_shipping_session() -> bool {
    crate::credentials::lent_cloud().is_some()
        || crate::credentials::current().ok().flatten().is_some()
}

fn seen_cache_path() -> Option<PathBuf> {
    let dir = crate::config::CliConfig::cache_dir().ok()?;
    Some(dir.join(SEEN_CACHE_FILENAME))
}

fn load_seen_cache(path: Option<&Path>, build_id: u32) -> SeenCache {
    if let Some(p) = path {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(cache) = serde_json::from_slice::<SeenCache>(&bytes) {
                if cache.build_id == build_id {
                    return cache;
                }
            }
        }
    }
    SeenCache {
        build_id,
        keys: HashSet::new(),
    }
}

fn save_seen_cache(path: Option<&Path>, cache: &SeenCache) {
    let Some(p) = path else { return };
    if let Ok(bytes) = serde_json::to_vec(cache) {
        let _ = crate::atomic_write::write_atomic(p, &bytes);
    }
}

fn os_to_u8(os: Os) -> u8 {
    match os {
        Os::Windows => OS_WINDOWS,
        Os::Linux => OS_LINUX,
        Os::Mac => OS_MACOS,
    }
}

fn confidence_to_f32(c: Confidence) -> f32 {
    match c {
        Confidence::High => 1.0,
        Confidence::Medium => 0.5,
        Confidence::Low => 0.0,
    }
}

fn confidence_str(c: Confidence) -> &'static str {
    match c {
        Confidence::High => "high",
        Confidence::Medium => "medium",
        Confidence::Low => "low",
    }
}

fn source_to_f32(s: DetectionSource) -> f32 {
    match s {
        DetectionSource::Both | DetectionSource::SteamLibrary => 1.0,
        DetectionSource::FilesystemHeuristic => 2.0,
        DetectionSource::ManualOverride => 7.0,
    }
}

fn source_str(s: DetectionSource) -> &'static str {
    match s {
        DetectionSource::Both => "both",
        DetectionSource::SteamLibrary => "steam",
        DetectionSource::FilesystemHeuristic => "fs",
        DetectionSource::ManualOverride => "manual",
    }
}

fn to_permille(p: f32) -> u16 {
    if p.is_nan() {
        return 0;
    }
    (p.clamp(0.0, 1.0) * 1000.0).round() as u16
}

fn format_disk_vec(vals: &[f32; DISK_FEATURE_COUNT]) -> String {
    let mut out = String::with_capacity(96);
    for (i, &v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if v.is_nan() {
            out.push_str("nan");
        } else if (v - v.round()).abs() < 1e-4 {
            out.push_str(&format!("{}", v.round() as i64));
        } else {
            out.push_str(&format!("{v:.3}"));
        }
    }
    out
}

fn decision_str(d: Decision) -> &'static str {
    match d {
        Decision::Track => "track",
        Decision::Review => "review",
        Decision::Reject => "reject",
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_shadow(
    model: &TriageModel,
    kind: &str,
    slug: &str,
    os_kind: u8,
    h_conf: &str,
    h_act: &str,
    h_src: &str,
    exact: bool,
    rank: u16,
    n_cand: u16,
    agree: bool,
    out: &TriageOutput,
    disk: Option<&DiskFeatures>,
) {
    let (files, top_files, subdirs, bytes, disk_v) = match disk {
        Some(d) => (
            d.files as u64,
            d.top_files as u64,
            d.subdirs as u64,
            d.total_bytes,
            format_disk_vec(&d.values),
        ),
        None => (0, 0, 0, 0, String::new()),
    };
    let p_full = out.p_full.map(|v| to_permille(v) as i32).unwrap_or(-1);
    crate::telemetry::ai_shadow(crate::telemetry::AiShadowRow {
        kind,
        build: model.build_id,
        schema: model.schema_version,
        slug,
        canon: &out.canonical_path,
        os: os_kind,
        h_conf,
        h_act,
        h_src,
        exact,
        rank,
        n_cand,
        ai_dec: decision_str(out.decision),
        agree,
        p_txt: to_permille(out.p_text),
        p_route: to_permille(out.p_route),
        p_full,
        guard: out.used_hard_guard.unwrap_or(""),
        files,
        top_files,
        subdirs,
        bytes,
        disk_v: &disk_v,
    });
}

fn derive_slug_from_canon(cp: &CanonicalPath) -> String {
    cp.segments
        .iter()
        .rev()
        .find(|s| {
            !matches!(
                s.as_str(),
                "<uid>"
                    | "<guid>"
                    | "<numid>"
                    | "save"
                    | "saves"
                    | "savegames"
                    | "savegame"
                    | "save games"
                    | "saved"
                    | "savedata"
                    | "remote"
                    | "autosave"
                    | "profiles"
            )
        })
        .cloned()
        .unwrap_or_else(|| "unknown".to_string())
}

/// Game/app data roots safe to observe in shadow mode. Deliberately omits
/// top-level `Documents`, `Desktop`, `Downloads`, `Pictures`, and `Videos`.
fn shadow_root_templates(os: Os) -> &'static [&'static str] {
    match os {
        Os::Windows => &[
            "<home>/Documents/My Games",
            "<winSavedGames>",
            "<winLocalAppDataLow>",
            "<winAppData>",
            "<winLocalAppData>",
        ],
        Os::Linux => &["<home>/Saved Games", "<xdgData>", "<xdgConfig>"],
        Os::Mac => &["<macAppSupport>"],
    }
}

fn should_skip_dir_name(name_low: &str) -> bool {
    matches!(
        name_low,
        ".git" | ".hg" | ".svn" | "node_modules" | ".venv" | "__pycache__" | "$recycle.bin"
    )
}

fn should_skip_depth2_descent(cp: &CanonicalPath, leaf_low: &str) -> bool {
    if is_nongame_app_dir(cp) {
        return true;
    }
    matches!(
        leaf_low,
        "packages"
            | "programs"
            | "virtualstore"
            | "temp"
            | "tmp"
            | "user data"
            | "cache"
            | "crashdumps"
            | "shadercache"
            | "dx12cache"
            | "d3dscache"
            | "microsoft"
            | "google"
            | "nvidia"
            | "amd"
            | "intel"
            | "steam"
    )
}

struct ShadowWalk<'a> {
    os_kind: u8,
    model: &'a TriageModel,
    corr: &'a CorrelationStore,
    seen: &'a mut SeenCache,
    emitted_canons: &'a mut HashSet<String>,
    root_emitted: usize,
    dirty: bool,
}

impl ShadowWalk<'_> {
    fn walk(&mut self, dir: &Path, depth: usize) {
        if depth > 2 || self.root_emitted >= MAX_ROOT_SCAN_PER_BUILD {
            return;
        }
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten().take(MAX_CHILDREN_PER_ROOT) {
            if self.root_emitted >= MAX_ROOT_SCAN_PER_BUILD {
                break;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let name_low = entry.file_name().to_string_lossy().to_lowercase();
            if should_skip_dir_name(&name_low) {
                continue;
            }
            let path = entry.path();
            let cp = canonicalize_path(&path.to_string_lossy());
            if !self.emitted_canons.contains(&cp.canonical_str)
                && self.seen.keys.len() < MAX_SEEN_KEYS
            {
                let key = format!("root|{}", cp.canonical_str);
                if self.seen.keys.insert(key) {
                    self.dirty = true;
                    let hits = self.corr.signal_for(&path).map(|o| o.hits).unwrap_or(0);
                    let disk = scan_disk_features(&path, hits);
                    let slug = derive_slug_from_canon(&cp);
                    let mut ctx = CatalogContext::empty(self.os_kind);
                    ctx.slug = Some(slug.clone());
                    let out = self.model.triage(&cp, &ctx, disk.as_ref());
                    emit_shadow(
                        self.model,
                        "root_scan",
                        &slug,
                        self.os_kind,
                        "",
                        "scan",
                        "",
                        false,
                        0,
                        0,
                        true,
                        &out,
                        disk.as_ref(),
                    );
                    self.emitted_canons.insert(cp.canonical_str.clone());
                    self.root_emitted += 1;
                }
            }
            if depth == 1 && !should_skip_depth2_descent(&cp, &name_low) {
                self.walk(&path, 2);
            }
        }
    }
}

/// Shadow pass called once at the end of detection. Does nothing unless "Send
/// diagnostics" is enabled and a shipping session is active.
pub fn observe_detection(
    os: Os,
    games: &[DetectedGame],
    state: &CliState,
    corr: &CorrelationStore,
) {
    if cfg!(test) {
        return;
    }
    if mode() == SavesMode::Off || !diagnostics_enabled() || !has_shipping_session() {
        return;
    }
    let model = active_model();
    let cache_path = seen_cache_path();
    let roots: Vec<PathBuf> = {
        let mut out = Vec::new();
        let mut dedup = HashSet::new();
        for tmpl in shadow_root_templates(os) {
            for p in expand_path(tmpl, os) {
                if dedup.insert(p.clone()) && p.is_dir() {
                    out.push(p);
                }
            }
        }
        out
    };
    observe_detection_inner(
        os,
        &model,
        games,
        state,
        corr,
        &roots,
        cache_path.as_deref(),
    );
}

fn observe_detection_inner(
    os: Os,
    model: &TriageModel,
    games: &[DetectedGame],
    state: &CliState,
    corr: &CorrelationStore,
    scan_roots: &[PathBuf],
    cache_path: Option<&Path>,
) -> usize {
    let os_kind = os_to_u8(os);
    let mut seen = load_seen_cache(cache_path, model.build_id);
    let mut emitted_canons: HashSet<String> = HashSet::new();
    let mut emitted_count = 0usize;
    let mut dirty = false;

    // ---- detected candidates (all ranks and confidence levels)
    for g in games {
        let n_cand = g.found_paths.len();
        for (idx, path) in g.found_paths.iter().enumerate() {
            let cp = canonicalize_path(&path.to_string_lossy());
            emitted_canons.insert(cp.canonical_str.clone());
            if seen.keys.len() >= MAX_SEEN_KEYS {
                continue;
            }
            let key = format!("detect|{}|{}", g.slug, cp.canonical_str);
            if !seen.keys.insert(key) {
                continue;
            }
            dirty = true;

            let conf = g.path_confidences.get(idx).copied().unwrap_or(g.confidence);
            let is_exact = g.catalog_exact.iter().any(|ce| ce == path);
            let ctx = CatalogContext {
                slug: Some(g.slug.clone()),
                os_kind,
                catalog_confidence: confidence_to_f32(conf),
                is_catalog_exact: if is_exact { 1.0 } else { 0.0 },
                source_kind: source_to_f32(g.source),
                num_candidates: n_cand as f32,
                candidate_rank: idx as f32,
                in_dangerous_zone: f32::NAN,
            };
            let hits = corr.signal_for(path).map(|o| o.hits).unwrap_or(0);
            let disk = scan_disk_features(path, hits);
            let out = model.triage(&cp, &ctx, disk.as_ref());
            let hoard_act = if idx == 0 && conf == Confidence::High {
                "track"
            } else {
                "probe"
            };
            let agree = (hoard_act == "track") == (out.decision == Decision::Track);

            emit_shadow(
                model,
                "detect",
                &g.slug,
                os_kind,
                confidence_str(conf),
                hoard_act,
                source_str(g.source),
                is_exact,
                idx as u16,
                n_cand as u16,
                agree,
                &out,
                disk.as_ref(),
            );
            emitted_count += 1;
        }
    }

    // ---- currently tracked saves (ground-truth positives with backup history)
    for save in state.saves.values() {
        let cp = canonicalize_path(&save.local_path.to_string_lossy());
        emitted_canons.insert(cp.canonical_str.clone());
        if seen.keys.len() >= MAX_SEEN_KEYS {
            continue;
        }
        let key = format!("tracked|{}|{}", save.game_slug, cp.canonical_str);
        if !seen.keys.insert(key) {
            continue;
        }
        dirty = true;

        let mut ctx = CatalogContext::empty(os_kind);
        ctx.slug = Some(save.game_slug.clone());
        let hits = corr
            .signal_for(&save.local_path)
            .map(|o| o.hits)
            .unwrap_or(0);
        let disk = scan_disk_features(&save.local_path, hits);
        let out = model.triage(&cp, &ctx, disk.as_ref());
        let h_act = if save.paused {
            "paused"
        } else if save.last_version_num.unwrap_or(0) > 0 {
            "tracked_v"
        } else {
            "tracked_0"
        };
        let agree = out.decision == Decision::Track;

        emit_shadow(
            model,
            "tracked",
            &save.game_slug,
            os_kind,
            "",
            h_act,
            "",
            false,
            0,
            0,
            agree,
            &out,
            disk.as_ref(),
        );
        emitted_count += 1;
    }

    // ---- bounded sweep of dedicated game/app data roots
    let prev_root_count = seen.keys.iter().filter(|k| k.starts_with("root|")).count();
    let mut walker = ShadowWalk {
        os_kind,
        model,
        corr,
        seen: &mut seen,
        emitted_canons: &mut emitted_canons,
        root_emitted: prev_root_count,
        dirty,
    };
    for root in scan_roots {
        if walker.root_emitted >= MAX_ROOT_SCAN_PER_BUILD {
            break;
        }
        walker.walk(root, 1);
    }
    emitted_count += walker.root_emitted.saturating_sub(prev_root_count);
    dirty = walker.dirty;

    if dirty {
        save_seen_cache(cache_path, &seen);
    }
    emitted_count
}

/// Shadow observation for candidates surfaced by "Scan a folder".
/// Capped and deduplicated per `build_id` so pointing at a huge folder cannot
/// flood `logship`.
pub fn observe_folder_scan(games: &[DetectedGame], corr: &CorrelationStore) {
    if cfg!(test) || games.is_empty() {
        return;
    }
    if mode() == SavesMode::Off || !diagnostics_enabled() || !has_shipping_session() {
        return;
    }
    let model = active_model();
    let cache_path = seen_cache_path();
    let os_kind = host_os_kind();
    let mut seen = load_seen_cache(cache_path.as_deref(), model.build_id);
    let mut dirty = false;
    let mut emitted = 0usize;

    for g in games {
        if emitted >= 50 || seen.keys.len() >= MAX_SEEN_KEYS {
            break;
        }
        for (idx, path) in g.found_paths.iter().enumerate() {
            let cp = canonicalize_path(&path.to_string_lossy());
            let key = format!("fscan|{}|{}", g.slug, cp.canonical_str);
            if !seen.keys.insert(key) {
                continue;
            }
            dirty = true;
            let conf = g.path_confidences.get(idx).copied().unwrap_or(g.confidence);
            let ctx = CatalogContext {
                slug: Some(g.slug.clone()),
                os_kind,
                catalog_confidence: confidence_to_f32(conf),
                is_catalog_exact: 0.0,
                source_kind: source_to_f32(g.source),
                num_candidates: g.found_paths.len() as f32,
                candidate_rank: idx as f32,
                in_dangerous_zone: f32::NAN,
            };
            let hits = corr.signal_for(path).map(|o| o.hits).unwrap_or(0);
            let disk = scan_disk_features(path, hits);
            let out = model.triage(&cp, &ctx, disk.as_ref());
            emit_shadow(
                &model,
                "folder_scan",
                &g.slug,
                os_kind,
                confidence_str(conf),
                "scan",
                source_str(g.source),
                false,
                idx as u16,
                g.found_paths.len() as u16,
                true,
                &out,
                disk.as_ref(),
            );
            emitted += 1;
            if emitted >= 50 {
                break;
            }
        }
    }
    if dirty {
        save_seen_cache(cache_path.as_deref(), &seen);
    }
}

/// Shadow observation tied to a human correction or engine contradiction.
/// Not deduplicated on disk: these are rare, high-value ground-truth labels.
pub fn observe_feedback(kind: &str, slug: &str, path: &Path) {
    if cfg!(test) || path.as_os_str().is_empty() {
        return;
    }
    if mode() == SavesMode::Off || !diagnostics_enabled() || !has_shipping_session() {
        return;
    }
    let model = active_model();
    observe_feedback_inner(&model, host_os_kind(), kind, slug, path);
}

fn observe_feedback_inner(model: &TriageModel, os_kind: u8, kind: &str, slug: &str, path: &Path) {
    let cp = canonicalize_path(&path.to_string_lossy());
    let mut ctx = CatalogContext::empty(os_kind);
    if !slug.is_empty() {
        ctx.slug = Some(slug.to_string());
    }
    let disk = scan_disk_features(path, 0);
    let out = model.triage(&cp, &ctx, disk.as_ref());
    emit_shadow(
        model,
        kind,
        slug,
        os_kind,
        "",
        "fb",
        "",
        false,
        0,
        0,
        true,
        &out,
        disk.as_ref(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn embedded_model_loads_and_stays_under_budget() {
        let model = store::embedded_model();
        assert_eq!(model.schema_version, features::FEATURE_SCHEMA_VERSION);
        assert!(model.memory_bytes() < 200 * 1024);
    }

    #[test]
    fn real_save_tracks_and_parent_container_does_not() {
        let model = store::embedded_model();
        let tmp = tempfile::tempdir().unwrap();

        let save_dir = tmp.path().join("Skyrim Special Edition").join("Saves");
        fs::create_dir_all(&save_dir).unwrap();
        for i in 0..5 {
            fs::write(save_dir.join(format!("Save{i}.ess")), vec![0u8; 40_000]).unwrap();
        }
        let cp_save =
            canonicalize_path(r"C:\Users\Alice\Documents\My Games\Skyrim Special Edition\Saves");
        let mut ctx = CatalogContext::empty(OS_WINDOWS);
        ctx.slug = Some("skyrim-special-edition".into());
        ctx.catalog_confidence = 1.0;
        ctx.is_catalog_exact = 1.0;
        let disk_save = scan_disk_features(&save_dir, 0);
        let out_save = model.triage(&cp_save, &ctx, disk_save.as_ref());
        assert_eq!(out_save.decision, Decision::Track);

        let parent_dir = tmp.path().join("Skyrim Special Edition");
        let cp_parent =
            canonicalize_path(r"C:\Users\Alice\Documents\My Games\Skyrim Special Edition");
        let mut ctx_p = CatalogContext::empty(OS_WINDOWS);
        ctx_p.slug = Some("skyrim-special-edition".into());
        ctx_p.catalog_confidence = 1.0;
        let disk_parent = scan_disk_features(&parent_dir, 0);
        let out_parent = model.triage(&cp_parent, &ctx_p, disk_parent.as_ref());
        assert_ne!(out_parent.decision, Decision::Track);
    }

    #[test]
    fn observe_detection_dedupes_across_sweeps_and_resets_on_new_build() {
        let model = store::embedded_model();
        let tmp = tempfile::tempdir().unwrap();
        let cache_file = tmp.path().join("seen.json");

        let root = tmp.path().join("My Games");
        let game_saves = root.join("FalloutNV").join("Saves");
        fs::create_dir_all(&game_saves).unwrap();
        fs::write(game_saves.join("save1.fos"), vec![0u8; 20_000]).unwrap();

        let games = vec![DetectedGame {
            slug: "fallout-new-vegas".into(),
            display_name: "Fallout: New Vegas".into(),
            found_paths: vec![game_saves.clone()],
            confidence: Confidence::High,
            path_confidences: vec![Confidence::High],
            path_reasons: vec!["exact".into()],
            source: DetectionSource::Both,
            steam_app_id: Some(22380),
            install_dir: None,
            needs_folder: false,
            steam_cloud: true,
            catalog_exact: vec![game_saves],
        }];
        let state = CliState {
            saves: HashMap::new(),
            ..Default::default()
        };
        let corr = CorrelationStore::default();

        let first = observe_detection_inner(
            Os::Linux,
            &model,
            &games,
            &state,
            &corr,
            std::slice::from_ref(&root),
            Some(&cache_file),
        );
        assert!(first >= 2, "expected detect + parent root_scan rows");

        let second = observe_detection_inner(
            Os::Linux,
            &model,
            &games,
            &state,
            &corr,
            std::slice::from_ref(&root),
            Some(&cache_file),
        );
        assert_eq!(
            second, 0,
            "second sweep for same build_id must emit nothing"
        );

        // Simulating a newer model build resets dedupe automatically.
        let mut newer = model.clone();
        newer.build_id += 1;
        let third = observe_detection_inner(
            Os::Linux,
            &newer,
            &games,
            &state,
            &corr,
            &[root],
            Some(&cache_file),
        );
        assert_eq!(third, first);
    }

    #[test]
    fn root_scan_skips_depth2_inside_nongame_vendor_dirs_but_descends_into_studios() {
        let model = store::embedded_model();
        let tmp = tempfile::tempdir().unwrap();
        let cache_file = tmp.path().join("seen.json");

        let root = tmp.path().join("AppData").join("Local");
        fs::create_dir_all(root.join("AMD").join("DXCache")).unwrap();
        fs::write(
            root.join("AMD").join("DXCache").join("s0.dxil"),
            vec![0u8; 4_096],
        )
        .unwrap();
        fs::create_dir_all(root.join("Saber").join("Space Marine 2")).unwrap();
        fs::write(
            root.join("Saber").join("Space Marine 2").join("save.sav"),
            vec![0u8; 4_096],
        )
        .unwrap();

        let state = CliState::default();
        let corr = CorrelationStore::default();
        let emitted = observe_detection_inner(
            Os::Windows,
            &model,
            &[],
            &state,
            &corr,
            &[root],
            Some(&cache_file),
        );
        // AMD (depth 1 only) + Saber (depth 1) + Saber/Space Marine 2 (depth 2) = 3 rows.
        assert_eq!(emitted, 3);
        let seen = load_seen_cache(Some(&cache_file), model.build_id);
        assert!(seen.keys.iter().any(|k| k.ends_with("/amd")));
        assert!(!seen.keys.iter().any(|k| k.ends_with("/amd/dxcache")));
        assert!(seen
            .keys
            .iter()
            .any(|k| k.ends_with("/saber/space marine 2")));
    }

    #[test]
    fn model_validation_and_signature_check_reject_tampered_inputs() {
        assert!(TriageModel::from_bytes(b"BAD!").is_err());
        let bad_sig = "untrusted comment: fake\nRWR0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000=\ntrusted comment: fake\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";
        assert!(crate::install::fetch::verify(b"fake model", bad_sig).is_err());
    }
}
