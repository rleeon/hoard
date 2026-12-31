//! The saves model (AI #1): the model itself, its explorer and the judge that runs
//! it after each detection pass.
//!
//! The model gives its word on a folder in one place only, the explorer's walk
//! (`judge`). The rows here record the user's corrections, which are what the model
//! learns from, with the walk's word on the same folder. Strictly gated on
//! `prefs.anonymous_telemetry` ("Send diagnostics").

pub mod explore;
pub mod features;
pub mod judge;
pub mod model;
pub mod names;
pub(crate) mod rules;
pub mod store;

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::ai::channel::SavesMode;

use self::features::{canonicalize_path, host_os_kind, scan_disk_features, DISK_FEATURE_COUNT};
use self::model::TriageModel;

pub use self::store::{active_build_id, active_model, reload_from_bytes};

/// Feature schemas this binary can run, best first.
pub const SCHEMAS: [u32; 2] = [
    features::NAMES_SCHEMA_VERSION,
    features::FEATURE_SCHEMA_VERSION,
];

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

/// One correction the user made, as the model learns it: the folder's facts and
/// what the latest walk said of it. Not deduplicated on disk: these are rare,
/// high-value labels.
pub fn observe_feedback(kind: &str, slug: &str, path: &Path) {
    if cfg!(test) || path.as_os_str().is_empty() {
        return;
    }
    if mode() == SavesMode::Off || !diagnostics_enabled() || !has_shipping_session() {
        return;
    }
    // One game of a shared folder says nothing of the folder, which is what the
    // model judges: leaving one out of sixty is not "this is no save folder".
    if crate::filegroup::FileGroup::of(path).is_some() {
        return;
    }
    let ai = judge::last_verdict(path);
    emit_feedback(
        &active_model(),
        host_os_kind(),
        kind,
        slug,
        path,
        ai.as_ref(),
    );
}

fn emit_feedback(
    model: &TriageModel,
    os_kind: u8,
    kind: &str,
    slug: &str,
    path: &Path,
    ai: Option<&explore::SeenFolder>,
) {
    let canon = canonicalize_path(&path.to_string_lossy()).canonical_str;
    let disk = scan_disk_features(path, 0);
    let (files, top_files, subdirs, bytes, disk_v) = match &disk {
        Some(d) => (
            d.files as u64,
            d.top_files as u64,
            d.subdirs as u64,
            d.total_bytes,
            format_disk_vec(&d.values),
        ),
        None => (0, 0, 0, 0, String::new()),
    };
    crate::telemetry::ai_shadow(crate::telemetry::AiShadowRow {
        kind,
        build: model.build_id,
        schema: model.schema_version,
        slug,
        canon: &canon,
        os: os_kind,
        h_conf: "",
        h_act: "fb",
        h_src: "",
        exact: false,
        rank: 0,
        n_cand: 0,
        // The walk's word, or `unseen` when no walk reached the folder: never a
        // second reading of it with less context than the walk had.
        ai_dec: ai.map_or("unseen", |v| v.decision),
        agree: true,
        p_txt: 0,
        p_route: 0,
        p_full: ai.map_or(-1, |v| to_permille(v.p) as i32),
        guard: ai.and_then(|v| v.guard).unwrap_or(""),
        files,
        top_files,
        subdirs,
        bytes,
        disk_v: &disk_v,
    });
}

#[cfg(test)]
mod tests {
    use super::features::{CatalogContext, OS_WINDOWS};
    use super::model::Decision;
    use super::*;
    use std::fs;

    #[test]
    fn embedded_model_loads_and_stays_under_budget() {
        let model = store::embedded_model();
        assert!(SCHEMAS.contains(&model.schema_version));
        assert_eq!(model.schema_version, store::built_in_schema());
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
    fn model_validation_and_signature_check_reject_tampered_inputs() {
        assert!(TriageModel::from_bytes(b"BAD!").is_err());
        let bad_sig = "untrusted comment: fake\nRWR0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000=\ntrusted comment: fake\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";
        assert!(crate::install::fetch::verify(b"fake model", bad_sig).is_err());
    }
}
