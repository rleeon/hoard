//! Pure-Rust inference engine for `hoard_triage.bin` (< 100 KB RAM).
//!
//! Loads the binary model once and runs deterministic flat-array tree traversal,
//! quantized linear hashing dot product, Platt calibration, and 3-way conformal triage.

use std::mem::size_of;

use super::features::{
    ends_with_backup_suffix, extract_hashed_text_features, extract_route_tabular_features,
    is_cache_or_neg_dir, is_dangerous_root_canon, is_emulator_root_canon, is_nongame_app_dir,
    is_wrapper_root_canon, CanonicalPath, CatalogContext, DiskFeatures, DISK_FEATURE_COUNT,
    FEATURE_SCHEMA_VERSION, FULL_FEATURE_COUNT, ROUTE_FEATURE_COUNT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Track,
    Review,
    Reject,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Track => "TRACK",
            Decision::Review => "REVIEW",
            Decision::Reject => "REJECT",
        }
    }
}

/// 12-byte cache-friendly flat decision tree node.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct FlatNode {
    pub feature: u8,     // 255 = leaf
    pub flags: u8,       // bit 0 = default_left (NaN direction)
    pub left: u16,       // relative index within tree
    pub right: u16,      // relative index within tree
    pub _pad: u16,
    pub value: f32,      // threshold or leaf value
}

#[derive(Debug, Clone)]
pub struct FlatEnsemble {
    pub tree_offsets: Vec<u32>,
    pub nodes: Vec<FlatNode>,
}

impl FlatEnsemble {
    #[inline]
    pub fn predict_raw(&self, features: &[f32]) -> f64 {
        let mut acc = 0.0f64;
        for &base_u32 in &self.tree_offsets {
            let base = base_u32 as usize;
            let mut idx = 0usize;
            loop {
                let node = &self.nodes[base + idx];
                if node.feature == 255 {
                    acc += node.value as f64;
                    break;
                }
                let x = features[node.feature as usize];
                if x.is_nan() {
                    idx = if (node.flags & 1) != 0 {
                        node.left as usize
                    } else {
                        node.right as usize
                    };
                } else if x <= node.value {
                    idx = node.left as usize;
                } else {
                    idx = node.right as usize;
                }
            }
        }
        acc
    }

    pub fn memory_bytes(&self) -> usize {
        self.tree_offsets.len() * size_of::<u32>() + self.nodes.len() * size_of::<FlatNode>()
    }
}

#[derive(Debug, Clone)]
pub struct TriageModel {
    pub schema_version: u32,
    pub build_id: u32,
    pub text_weights: Vec<i8>,
    pub text_scale: f32,
    pub text_bias: f32,
    pub route_platt_a: f32,
    pub route_platt_b: f32,
    pub route_tau_reject: f32,
    pub route_tau_track: f32,
    pub full_platt_a: f32,
    pub full_platt_b: f32,
    pub full_tau_reject: f32,
    pub full_tau_track: f32,
    pub route_ensemble: FlatEnsemble,
    pub full_ensemble: FlatEnsemble,
}

#[derive(Debug, Clone)]
pub struct TriageOutput {
    pub decision: Decision,
    pub p_text: f32,
    pub p_route: f32,
    pub p_full: Option<f32>,
    pub used_hard_guard: Option<&'static str>,
    pub canonical_path: String,
    pub notes: Vec<String>,
}

#[inline]
fn sigmoid_f64(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let z = x.exp();
        z / (1.0 + z)
    }
}

fn read_u32(bytes: &[u8], off: &mut usize) -> Result<u32, String> {
    if *off + 4 > bytes.len() {
        return Err("unexpected EOF reading u32".into());
    }
    let v = u32::from_le_bytes(bytes[*off..*off + 4].try_into().unwrap());
    *off += 4;
    Ok(v)
}

fn read_u16(bytes: &[u8], off: &mut usize) -> Result<u16, String> {
    if *off + 2 > bytes.len() {
        return Err("unexpected EOF reading u16".into());
    }
    let v = u16::from_le_bytes(bytes[*off..*off + 2].try_into().unwrap());
    *off += 2;
    Ok(v)
}

fn read_f32(bytes: &[u8], off: &mut usize) -> Result<f32, String> {
    if *off + 4 > bytes.len() {
        return Err("unexpected EOF reading f32".into());
    }
    let v = f32::from_le_bytes(bytes[*off..*off + 4].try_into().unwrap());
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

impl TriageModel {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 80 || &bytes[0..4] != b"HTRG" {
            return Err("invalid hoard_triage.bin magic header".into());
        }
        let mut off = 4usize;
        let format_version = read_u32(bytes, &mut off)?;
        if format_version != 1 {
            return Err(format!("unsupported container format_version {format_version}"));
        }
        let schema_version = read_u32(bytes, &mut off)?;
        if schema_version != FEATURE_SCHEMA_VERSION {
            return Err(format!(
                "incompatible feature_schema_version {schema_version} (binary supports {FEATURE_SCHEMA_VERSION})"
            ));
        }
        let build_id = read_u32(bytes, &mut off)?;
        let route_feat_cnt = read_u16(bytes, &mut off)? as usize;
        let full_feat_cnt = read_u16(bytes, &mut off)? as usize;
        if route_feat_cnt != ROUTE_FEATURE_COUNT || full_feat_cnt != FULL_FEATURE_COUNT {
            return Err(format!(
                "feature count mismatch: model has ({route_feat_cnt}, {full_feat_cnt}), binary expects ({ROUTE_FEATURE_COUNT}, {FULL_FEATURE_COUNT})"
            ));
        }
        let num_buckets = read_u32(bytes, &mut off)? as usize;
        let text_scale = read_f32(bytes, &mut off)?;
        let text_bias = read_f32(bytes, &mut off)?;
        let route_platt_a = read_f32(bytes, &mut off)?;
        let route_platt_b = read_f32(bytes, &mut off)?;
        let route_tau_reject = read_f32(bytes, &mut off)?;
        let route_tau_track = read_f32(bytes, &mut off)?;
        let full_platt_a = read_f32(bytes, &mut off)?;
        let full_platt_b = read_f32(bytes, &mut off)?;
        let full_tau_reject = read_f32(bytes, &mut off)?;
        let full_tau_track = read_f32(bytes, &mut off)?;
        let route_num_trees = read_u32(bytes, &mut off)? as usize;
        let route_num_nodes = read_u32(bytes, &mut off)? as usize;
        let full_num_trees = read_u32(bytes, &mut off)? as usize;
        let full_num_nodes = read_u32(bytes, &mut off)? as usize;

        if off + num_buckets > bytes.len() {
            return Err("unexpected EOF reading text weights".into());
        }
        let text_weights: Vec<i8> = bytes[off..off + num_buckets]
            .iter()
            .map(|&b| b as i8)
            .collect();
        off += num_buckets;

        let route_ensemble = read_ensemble(bytes, &mut off, route_num_trees, route_num_nodes)?;
        let full_ensemble = read_ensemble(bytes, &mut off, full_num_trees, full_num_nodes)?;

        // Validate every tree node feature index and child offset so a corrupt/tampered model can never panic.
        for (ens, max_f) in [
            (&route_ensemble, ROUTE_FEATURE_COUNT),
            (&full_ensemble, FULL_FEATURE_COUNT),
        ] {
            for (ti, &base_u32) in ens.tree_offsets.iter().enumerate() {
                let base = base_u32 as usize;
                let end = ens
                    .tree_offsets
                    .get(ti + 1)
                    .map(|&v| v as usize)
                    .unwrap_or(ens.nodes.len());
                if base >= ens.nodes.len() || end > ens.nodes.len() || base >= end {
                    return Err("corrupt tree offset bounds in model".into());
                }
                let tree_len = end - base;
                for n in &ens.nodes[base..end] {
                    if n.feature != 255
                        && ((n.feature as usize) >= max_f
                            || (n.left as usize) >= tree_len
                            || (n.right as usize) >= tree_len)
                    {
                        return Err("corrupt node feature/child index in model".into());
                    }
                }
            }
        }

        Ok(Self {
            schema_version,
            build_id,
            text_weights,
            text_scale,
            text_bias,
            route_platt_a,
            route_platt_b,
            route_tau_reject,
            route_tau_track,
            full_platt_a,
            full_platt_b,
            full_tau_reject,
            full_tau_track,
            route_ensemble,
            full_ensemble,
        })
    }

    pub fn memory_bytes(&self) -> usize {
        size_of::<Self>()
            + self.text_weights.len()
            + self.route_ensemble.memory_bytes()
            + self.full_ensemble.memory_bytes()
    }

    pub fn predict_text(&self, cp: &CanonicalPath) -> f32 {
        let sparse = extract_hashed_text_features(cp);
        let mut dot = 0.0f64;
        for (idx, val) in sparse {
            if idx < self.text_weights.len() {
                let w = (self.text_weights[idx] as f32) * self.text_scale;
                dot += (val as f64) * (w as f64);
            }
        }
        sigmoid_f64(dot + self.text_bias as f64) as f32
    }

    pub fn evaluate_raw_vectors(
        &self,
        cp: &CanonicalPath,
        ctx: &CatalogContext,
        disk_values: Option<&[f32; DISK_FEATURE_COUNT]>,
    ) -> (f32, f32, Option<f32>) {
        let p_text = self.predict_text(cp);
        let route_feats_with_cat = extract_route_tabular_features(cp, p_text, ctx);
        let mut route_feats_pure = route_feats_with_cat;
        for f in &mut route_feats_pure[24..29] {
            *f = f32::NAN;
        }
        let raw_r = self.route_ensemble.predict_raw(&route_feats_pure);
        let p_route = sigmoid_f64(self.route_platt_a as f64 * raw_r + self.route_platt_b as f64) as f32;

        let p_full = disk_values.map(|dv| {
            let mut full_feats = [0.0f32; FULL_FEATURE_COUNT];
            full_feats[0] = p_route;
            full_feats[1..ROUTE_FEATURE_COUNT].copy_from_slice(&route_feats_with_cat[1..ROUTE_FEATURE_COUNT]);
            full_feats[ROUTE_FEATURE_COUNT..FULL_FEATURE_COUNT].copy_from_slice(dv);
            let raw_f = self.full_ensemble.predict_raw(&full_feats);
            sigmoid_f64(self.full_platt_a as f64 * raw_f + self.full_platt_b as f64) as f32
        });
        (p_text, p_route, p_full)
    }

    /// Full triage decision with hard safety guards on top of the calibrated 3-way conformal bands.
    pub fn triage(
        &self,
        cp: &CanonicalPath,
        ctx: &CatalogContext,
        disk: Option<&DiskFeatures>,
    ) -> TriageOutput {
        let disk_vals = disk.map(|d| &d.values);
        let (p_text, p_route, p_full) = self.evaluate_raw_vectors(cp, ctx, disk_vals);

        let mut notes = Vec::new();
        if let Some(d) = disk {
            notes.extend(d.summary_tags.iter().cloned());
        }

        // Hard safety guards (never overridden by probabilities or catalog_exact)
        if is_dangerous_root_canon(cp) {
            return TriageOutput {
                decision: Decision::Reject,
                p_text,
                p_route,
                p_full,
                used_hard_guard: Some("dangerous_sync_root"),
                canonical_path: cp.canonical_str.clone(),
                notes,
            };
        }
        if is_wrapper_root_canon(cp) {
            return TriageOutput {
                decision: Decision::Reject,
                p_text,
                p_route,
                p_full,
                used_hard_guard: Some("wrapper_container_root"),
                canonical_path: cp.canonical_str.clone(),
                notes,
            };
        }
        if is_emulator_root_canon(cp) {
            return TriageOutput {
                decision: Decision::Reject,
                p_text,
                p_route,
                p_full,
                used_hard_guard: Some("emulator_container_root"),
                canonical_path: cp.canonical_str.clone(),
                notes,
            };
        }
        if is_nongame_app_dir(cp) && ctx.is_catalog_exact != 1.0 {
            return TriageOutput {
                decision: Decision::Reject,
                p_text,
                p_route,
                p_full,
                used_hard_guard: Some("nongame_app_dir"),
                canonical_path: cp.canonical_str.clone(),
                notes,
            };
        }
        if let Some(raw_leaf) = cp.raw_segments.last() {
            let leaf_low = raw_leaf.to_lowercase();
            // SaveCache / ShaderCache / DX12Cache are always regenerable caches.
            if is_cache_or_neg_dir(&leaf_low) && (leaf_low.contains("cache") || leaf_low.contains("crash")) {
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("cache_or_crash_dir"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            // Dedicated foreign content dirs (Mods, Workshop, Replays, Videos, Minimap,
            // resource/shader packs, browser storage) are not saves unless catalog_exact.
            let parent_is_minecraft = cp.segments.len() >= 2
                && cp.segments[cp.segments.len() - 2] == ".minecraft";
            if ctx.is_catalog_exact != 1.0
                && (matches!(
                    leaf_low.as_str(),
                    "mods"
                        | "mod"
                        | "workshop"
                        | "replays"
                        | "recordings"
                        | "videos"
                        | "screenshots"
                        | "minimap"
                        | "minimaps"
                        | "libraries"
                        | "resourcepacks"
                        | "shaderpacks"
                        | "texturepacks"
                        | "webstorage"
                        | "localstorage"
                        | "sessionstorage"
                        | "indexeddb"
                        | "loot_prelude"
                        | "metadb"
                ) || (parent_is_minecraft && matches!(leaf_low.as_str(), "stats" | "versions" | "assets")))
            {
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("foreign_content_dir"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            // Backup mirror sitting next to a non-backup sibling (e.g. SaveGamesBackup beside SaveGames).
            if ends_with_backup_suffix(raw_leaf)
                && disk.is_some_and(|d| d.values[14] > 0.5)
            {
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("backup_mirror_with_sibling"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
        }
        if let Some(d) = disk {
            if d.values[11] > 0.5 {
                // disk_has_payload_or_install
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("install_or_prefix_folder"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            if d.values[13] > 0.5 {
                // disk_unreal_saved_no_savegames
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("unreal_saved_without_savegames"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            if d.values[10] > 0.5 {
                // disk_images_only (screenshots never auto-track)
                return TriageOutput {
                    decision: Decision::Reject,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("screenshots_only"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            if d.values[1] > 0.5 {
                // Empty folder: never auto-track yet, keep in Review (wait for first save)
                return TriageOutput {
                    decision: Decision::Review,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("empty_folder_wait"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
        }

        let (prob, tau_rej, tau_trk) = match p_full {
            Some(pf) => (pf, self.full_tau_reject, self.full_tau_track),
            None => (p_route, self.route_tau_reject, self.route_tau_track),
        };

        let mut decision = if prob >= tau_trk {
            Decision::Track
        } else if prob <= tau_rej {
            Decision::Reject
        } else {
            Decision::Review
        };

        // Anti-parent guards: hold parent containers in REVIEW instead of auto-tracking them.
        //   1. `disk_has_save_subdir`: container directly holds a populated save subfolder.
        //   2. `zero_top_files_parent`: directory has no files of its own (only subfolders),
        //      is not save-named (`Saves`, `SaveGames`, `remote`), and is not `catalog_exact`,
        //      which matches multi-game studio roots (Saber, Activision, Paradox, FromSoftware,
        //      Larian) and install wrappers.
        if decision == Decision::Track && ctx.is_catalog_exact != 1.0 {
            if disk.is_some_and(|d| d.values[16] > 0.5) {
                return TriageOutput {
                    decision: Decision::Review,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("has_more_specific_save_subdir"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
            if disk.is_some_and(|d| d.top_files == 0 && d.subdirs >= 1 && !d.leaf_is_save_named) {
                return TriageOutput {
                    decision: Decision::Review,
                    p_text,
                    p_route,
                    p_full,
                    used_hard_guard: Some("container_dir_without_own_files"),
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                };
            }
        }

        // Never silently reject a catalog-exact non-empty folder unless a hard structural guard
        // fired above (protects real exceptions like Space Marine 2 `Main\config\*.cfg`).
        let mut guard_out = None;
        if decision == Decision::Reject && ctx.is_catalog_exact == 1.0 {
            decision = Decision::Review;
            guard_out = Some("catalog_exact_no_silent_reject");
        }

        TriageOutput {
            decision,
            p_text,
            p_route,
            p_full,
            used_hard_guard: guard_out,
            canonical_path: cp.canonical_str.clone(),
            notes,
        }
    }
}
