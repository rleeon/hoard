//! Pure-Rust inference engine for `hoard_compress.bin` (`HCMP` v1, schema v3).
//!
//! Embedded in the binary (~18 KiB) and loaded lazily once via `OnceLock`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use crate::ai_triage::model::{FlatEnsemble, FlatNode};

use super::features::{
    extract_compress_features, CompressAction, FileProbe, COMPRESS_FEATURE_COUNT,
    COMPRESS_SCHEMA_VERSION, DELTA_MAX_BYTES, DELTA_MIN_BYTES, FASTCDC_MIN_BYTES, SMALL_FILE_FLOOR,
    SOLID_PACK_MAX_BYTES,
};

pub const HCMP_NUM_CLASSES: usize = 7;
pub const MODEL_FILENAME: &str = "hoard_compress.bin";
pub const MAX_MODEL_BYTES: usize = 2 * 1024 * 1024;

pub(crate) const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../../data/hoard_compress.bin");

static ACTIVE_MODEL: OnceLock<RwLock<Arc<CompressModel>>> = OnceLock::new();

pub fn model_cache_path() -> Option<PathBuf> {
    Some(
        crate::config::CliConfig::cache_dir()
            .ok()?
            .join(MODEL_FILENAME),
    )
}

fn embedded_model() -> CompressModel {
    CompressModel::from_bytes(EMBEDDED_MODEL_BYTES)
        .expect("embedded hoard_compress.bin must parse cleanly")
}

fn load_initial_model() -> Arc<CompressModel> {
    let embedded = embedded_model();
    if let Some(path) = model_cache_path() {
        if let Ok(bytes) = std::fs::read(&path) {
            match CompressModel::from_bytes(&bytes) {
                Ok(cached) if cached.build_id >= embedded.build_id => {
                    tracing::debug!(
                        build_id = cached.build_id,
                        schema = cached.schema_version,
                        "ai::compress: loaded cached runtime model"
                    );
                    return Arc::new(cached);
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "ai::compress: cached model invalid; falling back to embedded");
                }
            }
        }
    }
    Arc::new(embedded)
}

fn model_slot() -> &'static RwLock<Arc<CompressModel>> {
    ACTIVE_MODEL.get_or_init(|| RwLock::new(load_initial_model()))
}

pub fn active_model() -> Arc<CompressModel> {
    match model_slot().read() {
        Ok(g) => Arc::clone(&g),
        Err(poisoned) => Arc::clone(&poisoned.into_inner()),
    }
}

/// Validates and atomically installs a newly downloaded `hoard_compress.bin`
/// from the shared AI update channel, returning its `build_id`.
pub fn reload_from_bytes(bytes: &[u8]) -> Result<u32, String> {
    let model = CompressModel::from_bytes(bytes)?;
    let build_id = model.build_id;
    swap_model(model);
    Ok(build_id)
}

pub fn swap_model(model: CompressModel) {
    let next = Arc::new(model);
    match model_slot().write() {
        Ok(mut g) => *g = next,
        Err(mut poisoned) => **poisoned.get_mut() = next,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CompressCapabilities {
    pub allow_solid_pack: bool,
    pub allow_fastcdc: bool,
    pub allow_unwrap: bool,
}

impl CompressCapabilities {
    pub fn hoard_client(allow_unwrap: bool) -> Self {
        Self {
            allow_solid_pack: false,
            allow_fastcdc: false,
            allow_unwrap,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompressModel {
    pub schema_version: u32,
    pub build_id: u32,
    pub ensembles: [FlatEnsemble; HCMP_NUM_CLASSES],
}

fn read_u16(bytes: &[u8], off: &mut usize) -> Result<u16, String> {
    if *off + 2 > bytes.len() {
        return Err("unexpected EOF reading u16".into());
    }
    let v = u16::from_le_bytes([bytes[*off], bytes[*off + 1]]);
    *off += 2;
    Ok(v)
}

fn read_u32(bytes: &[u8], off: &mut usize) -> Result<u32, String> {
    if *off + 4 > bytes.len() {
        return Err("unexpected EOF reading u32".into());
    }
    let v = u32::from_le_bytes(bytes[*off..*off + 4].try_into().unwrap());
    *off += 4;
    Ok(v)
}

fn read_ensemble(
    bytes: &[u8],
    off: &mut usize,
    num_trees: usize,
    num_nodes: usize,
) -> Result<FlatEnsemble, String> {
    let mut tree_offsets = Vec::with_capacity(num_trees);
    for _ in 0..num_trees {
        tree_offsets.push(read_u32(bytes, off)?);
    }
    let mut nodes = Vec::with_capacity(num_nodes);
    for _ in 0..num_nodes {
        if *off + 12 > bytes.len() {
            return Err("unexpected EOF reading FlatNode".into());
        }
        let feature = bytes[*off];
        let flags = bytes[*off + 1];
        let left = u16::from_le_bytes([bytes[*off + 2], bytes[*off + 3]]);
        let right = u16::from_le_bytes([bytes[*off + 4], bytes[*off + 5]]);
        let _pad = u16::from_le_bytes([bytes[*off + 6], bytes[*off + 7]]);
        let value = f32::from_le_bytes(bytes[*off + 8..*off + 12].try_into().unwrap());
        *off += 12;
        nodes.push(FlatNode {
            feature,
            flags,
            left,
            right,
            _pad,
            value,
        });
    }
    Ok(FlatEnsemble {
        tree_offsets,
        nodes,
    })
}

fn validate_ensemble(ens: &FlatEnsemble, max_features: usize) -> Result<(), String> {
    for (ti, &base_u32) in ens.tree_offsets.iter().enumerate() {
        let base = base_u32 as usize;
        let end = ens
            .tree_offsets
            .get(ti + 1)
            .map(|&v| v as usize)
            .unwrap_or(ens.nodes.len());
        if base >= ens.nodes.len() || end > ens.nodes.len() || base >= end {
            return Err("corrupt tree offset bounds in compress model".into());
        }
        let tree_len = end - base;
        for n in &ens.nodes[base..end] {
            if n.feature != 255
                && ((n.feature as usize) >= max_features
                    || (n.left as usize) >= tree_len
                    || (n.right as usize) >= tree_len)
            {
                return Err("corrupt node feature or child index in compress model".into());
            }
        }
    }
    Ok(())
}

fn softmax_classes(logits: [f64; HCMP_NUM_CLASSES]) -> [f32; HCMP_NUM_CLASSES] {
    let mut m = f64::NEG_INFINITY;
    for &x in &logits {
        if x > m {
            m = x;
        }
    }
    let mut exps = [0.0f64; HCMP_NUM_CLASSES];
    let mut sum = 0.0f64;
    for i in 0..HCMP_NUM_CLASSES {
        let e = (logits[i] - m).exp();
        exps[i] = e;
        sum += e;
    }
    let mut out = [0.0f32; HCMP_NUM_CLASSES];
    for i in 0..HCMP_NUM_CLASSES {
        out[i] = (exps[i] / sum) as f32;
    }
    out
}

impl CompressModel {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_MODEL_BYTES {
            return Err(format!(
                "hoard_compress.bin too large: {} bytes (max {MAX_MODEL_BYTES})",
                bytes.len()
            ));
        }
        if bytes.len() < 76 || &bytes[0..4] != b"HCMP" {
            return Err("invalid hoard_compress.bin magic header".into());
        }
        let mut off = 4usize;
        let format_version = read_u32(bytes, &mut off)?;
        if format_version != 1 {
            return Err(format!(
                "unsupported HCMP format_version {format_version} (expected 1)"
            ));
        }
        let schema_version = read_u32(bytes, &mut off)?;
        if schema_version != COMPRESS_SCHEMA_VERSION {
            return Err(format!(
                "incompatible compress schema_version {schema_version} (expected {COMPRESS_SCHEMA_VERSION})"
            ));
        }
        let build_id = read_u32(bytes, &mut off)?;
        let feat_cnt = read_u16(bytes, &mut off)? as usize;
        let num_classes = read_u16(bytes, &mut off)? as usize;
        if feat_cnt != COMPRESS_FEATURE_COUNT || num_classes != HCMP_NUM_CLASSES {
            return Err(format!(
                "compress model shape mismatch: ({feat_cnt}, {num_classes}) vs ({COMPRESS_FEATURE_COUNT}, {HCMP_NUM_CLASSES})"
            ));
        }

        let mut metas = [(0usize, 0usize); HCMP_NUM_CLASSES];
        for meta in &mut metas {
            let nt = read_u32(bytes, &mut off)? as usize;
            let nn = read_u32(bytes, &mut off)? as usize;
            *meta = (nt, nn);
        }

        let mut vec_ens = Vec::with_capacity(HCMP_NUM_CLASSES);
        for (nt, nn) in metas {
            let ens = read_ensemble(bytes, &mut off, nt, nn)?;
            validate_ensemble(&ens, COMPRESS_FEATURE_COUNT)?;
            vec_ens.push(ens);
        }
        let ensembles: [FlatEnsemble; HCMP_NUM_CLASSES] = vec_ens
            .try_into()
            .map_err(|_| "failed converting compress ensembles".to_string())?;

        Ok(Self {
            schema_version,
            build_id,
            ensembles,
        })
    }

    pub fn predict_probs_raw(
        &self,
        features: &[f32; COMPRESS_FEATURE_COUNT],
    ) -> [f32; HCMP_NUM_CLASSES] {
        let mut logits = [0.0f64; HCMP_NUM_CLASSES];
        for (logit, ensemble) in logits.iter_mut().zip(&self.ensembles) {
            *logit = ensemble.predict_raw(features);
        }
        softmax_classes(logits)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn choose_cold_action(
        &self,
        probe: &FileProbe,
        has_similar_base: bool,
        base_size_bytes: f32,
        is_constrained_device: bool,
        batch_small_siblings: usize,
        base_similarity: f32,
        caps: CompressCapabilities,
    ) -> (CompressAction, [f32; HCMP_NUM_CLASSES]) {
        if probe.size_bytes < SMALL_FILE_FLOOR
            && (!caps.allow_solid_pack || batch_small_siblings < 2)
        {
            let mut out = [0.0f32; HCMP_NUM_CLASSES];
            out[CompressAction::Raw as usize] = 1.0;
            return (CompressAction::Raw, out);
        }
        let feats = extract_compress_features(
            probe,
            has_similar_base,
            base_size_bytes,
            is_constrained_device,
            batch_small_siblings,
            base_similarity,
        );
        let probs = self.predict_probs_raw(&feats);
        let can_delta =
            has_similar_base && (DELTA_MIN_BYTES..=DELTA_MAX_BYTES).contains(&probe.size_bytes);
        let can_solid = caps.allow_solid_pack
            && probe.size_bytes < SOLID_PACK_MAX_BYTES
            && batch_small_siblings >= 2;
        let can_cdc = caps.allow_fastcdc && probe.size_bytes >= FASTCDC_MIN_BYTES;
        let can_unwrap =
            caps.allow_unwrap && probe.has_embedded_deflate && probe.size_bytes >= SMALL_FILE_FLOOR;

        let mut masked = probs;
        if !can_solid {
            masked[CompressAction::SolidPack as usize] = -1.0;
        }
        if !can_delta {
            masked[CompressAction::DeltaRaw as usize] = -1.0;
        }
        if !can_cdc {
            masked[CompressAction::FastCdc as usize] = -1.0;
        }
        if !can_unwrap {
            masked[CompressAction::UnwrapPreflate as usize] = -1.0;
        }

        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in masked.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        let mut action = CompressAction::from_index(best_idx);
        let ent_min = probe
            .entropy_head
            .min(probe.entropy_mid)
            .min(probe.entropy_tail);
        if action == CompressAction::Raw
            && !can_unwrap
            && probs[CompressAction::UnwrapPreflate as usize] > 0.50
            && (ent_min < 7.50 || probe.fast_probe_ratio < 0.92)
        {
            action = CompressAction::ZstdFast;
        }
        if action == CompressAction::HighRatio
            && (is_constrained_device
                || probe.size_bytes < 512 * 1024
                || probe.fast_probe_ratio > 0.58)
        {
            action = CompressAction::ZstdFast;
        }
        (action, probs)
    }
}
