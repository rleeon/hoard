//! Pure-Rust inference engine for `hoard_triage.bin` (< 100 KB RAM).
//!
//! Loads the binary model once and runs deterministic flat-array tree traversal,
//! quantized linear hashing dot product, Platt calibration, and 3-way conformal triage.

use std::mem::size_of;

use super::features::{
    effective_dangerous_zone, ends_with_backup_suffix, extract_hashed_text_features,
    extract_route_tabular_features, is_cache_or_neg_dir, is_dangerous_root_canon,
    is_emulator_root_canon, is_engine_editor_dir, is_engine_userdata_root, is_nongame_app_dir,
    is_os_internal_dir, is_wrapper_root_canon, segment_is_save_named, CanonicalPath,
    CatalogContext, DiskFeatures, DISK_FEATURE_COUNT, FEATURE_SCHEMA_VERSION, FULL_FEATURE_COUNT,
    NAMES_SCHEMA_VERSION, ROOT_GAMEDIR, ROOT_STEAMCLOUD, ROUTE_FEATURE_COUNT,
};
use super::names::NamesLayer;
use super::rules::Rules;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerAction {
    Track,
    Descend,
    Review,
    Reject,
}

impl ExplorerAction {
    pub fn as_str(self) -> &'static str {
        match self {
            ExplorerAction::Track => "TRACK",
            ExplorerAction::Descend => "DESCEND",
            ExplorerAction::Review => "REVIEW",
            ExplorerAction::Reject => "REJECT",
        }
    }
}

/// 12-byte cache-friendly flat decision tree node.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct FlatNode {
    pub feature: u8, // 255 = leaf
    pub flags: u8,   // bit 0 = default_left (NaN direction)
    pub left: u16,   // relative index within tree
    pub right: u16,  // relative index within tree
    pub _pad: u16,
    pub value: f32, // threshold or leaf value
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
    pub descend_platt_a: f32,
    pub descend_platt_b: f32,
    pub descend_tau: f32,
    pub route_ensemble: FlatEnsemble,
    pub full_ensemble: FlatEnsemble,
    pub descend_ensemble: FlatEnsemble,
    /// Format 3 only.
    pub names: Option<NamesLayer>,
    /// What it adds to the walk besides its weights.
    pub rules: Rules,
}

#[derive(Debug, Clone)]
pub struct TriageOutput {
    pub decision: Decision,
    pub explorer_action: ExplorerAction,
    pub p_text: f32,
    pub p_route: f32,
    pub p_full: Option<f32>,
    pub p_descend: Option<f32>,
    pub used_hard_guard: Option<&'static str>,
    pub canonical_path: String,
    pub notes: Vec<String>,
}

#[inline]
pub(crate) fn sigmoid_f64(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let z = x.exp();
        z / (1.0 + z)
    }
}

pub(crate) fn read_u32(bytes: &[u8], off: &mut usize) -> Result<u32, String> {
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

pub(crate) fn read_f32(bytes: &[u8], off: &mut usize) -> Result<f32, String> {
    if *off + 4 > bytes.len() {
        return Err("unexpected EOF reading f32".into());
    }
    let v = f32::from_le_bytes(bytes[*off..*off + 4].try_into().unwrap());
    *off += 4;
    Ok(v)
}

pub(crate) fn read_ensemble(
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
        if bytes.len() < 100 || &bytes[0..4] != b"HTRG" {
            return Err("invalid hoard_triage.bin magic header".into());
        }
        let mut off = 4usize;
        let format_version = read_u32(bytes, &mut off)?;
        // Format 3 is format 2 with the file-name layer at the end, its mark as one more
        // input of the last head, and then sections: a name of four letters, a length and
        // that many bytes. A Hoard passes over the ones it does not know, so a model can
        // carry something new without a new format.
        let (wanted_schema, full_features) = match format_version {
            2 => (FEATURE_SCHEMA_VERSION, FULL_FEATURE_COUNT),
            3 => (NAMES_SCHEMA_VERSION, FULL_FEATURE_COUNT + 1),
            _ => {
                return Err(format!(
                    "unsupported container format_version {format_version} (expected 2 or 3)"
                ))
            }
        };
        let schema_version = read_u32(bytes, &mut off)?;
        if schema_version != wanted_schema {
            return Err(format!(
                "incompatible feature_schema_version {schema_version} (format {format_version} goes with {wanted_schema})"
            ));
        }
        let build_id = read_u32(bytes, &mut off)?;
        let route_feat_cnt = read_u16(bytes, &mut off)? as usize;
        let full_feat_cnt = read_u16(bytes, &mut off)? as usize;
        if route_feat_cnt != ROUTE_FEATURE_COUNT || full_feat_cnt != full_features {
            return Err(format!(
                "feature count mismatch: model has ({route_feat_cnt}, {full_feat_cnt}), binary expects ({ROUTE_FEATURE_COUNT}, {full_features})"
            ));
        }
        let num_buckets = read_u32(bytes, &mut off)? as usize;
        if num_buckets != super::features::NUM_HASH_BUCKETS {
            return Err(format!(
                "hash bucket mismatch: model has {num_buckets}, binary expects {}",
                super::features::NUM_HASH_BUCKETS
            ));
        }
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
        let descend_platt_a = read_f32(bytes, &mut off)?;
        let descend_platt_b = read_f32(bytes, &mut off)?;
        let descend_tau = read_f32(bytes, &mut off)?;
        let route_num_trees = read_u32(bytes, &mut off)? as usize;
        let route_num_nodes = read_u32(bytes, &mut off)? as usize;
        let full_num_trees = read_u32(bytes, &mut off)? as usize;
        let full_num_nodes = read_u32(bytes, &mut off)? as usize;
        let descend_num_trees = read_u32(bytes, &mut off)? as usize;
        let descend_num_nodes = read_u32(bytes, &mut off)? as usize;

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
        let descend_ensemble =
            read_ensemble(bytes, &mut off, descend_num_trees, descend_num_nodes)?;
        let mut names = None;
        let mut rules = Rules::default();
        if format_version == 3 {
            names = Some(NamesLayer::read(bytes, &mut off)?);
            while off < bytes.len() {
                let name = read_u32(bytes, &mut off)?.to_le_bytes();
                let len = read_u32(bytes, &mut off)? as usize;
                let section = bytes[off..]
                    .get(..len)
                    .ok_or("unexpected EOF reading a section of the model")?;
                off += len;
                if &name == b"RULE" {
                    rules = Rules::from_json(section)?;
                }
            }
        }
        if off != bytes.len() {
            return Err("unexpected bytes at the end of the model".into());
        }

        // Validate every tree node feature index and child offset so a corrupt/tampered model can never panic.
        for (ens, max_f) in [
            (&route_ensemble, ROUTE_FEATURE_COUNT),
            (&full_ensemble, full_features),
            (&descend_ensemble, FULL_FEATURE_COUNT),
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
            descend_platt_a,
            descend_platt_b,
            descend_tau,
            route_ensemble,
            full_ensemble,
            descend_ensemble,
            names,
            rules,
        })
    }

    pub fn memory_bytes(&self) -> usize {
        size_of::<Self>()
            + self.text_weights.len()
            + self.route_ensemble.memory_bytes()
            + self.full_ensemble.memory_bytes()
            + self.descend_ensemble.memory_bytes()
            + self.names.as_ref().map_or(0, |n| n.weights.len())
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
        names_mark: f32,
    ) -> (f32, f32, Option<f32>, Option<f32>) {
        let p_text = self.predict_text(cp);
        let route_feats_with_cat = extract_route_tabular_features(cp, p_text, ctx);
        let mut route_feats_pure = route_feats_with_cat;
        for f in &mut route_feats_pure[24..29] {
            *f = f32::NAN;
        }
        let raw_r = self.route_ensemble.predict_raw(&route_feats_pure);
        let p_route =
            sigmoid_f64(self.route_platt_a as f64 * raw_r + self.route_platt_b as f64) as f32;

        let (p_full, p_descend) = match disk_values {
            Some(dv) => {
                let mut full_feats = [0.0f32; FULL_FEATURE_COUNT + 1];
                full_feats[FULL_FEATURE_COUNT] = names_mark;
                full_feats[0] = p_route;
                full_feats[1..ROUTE_FEATURE_COUNT]
                    .copy_from_slice(&route_feats_with_cat[1..ROUTE_FEATURE_COUNT]);
                full_feats[ROUTE_FEATURE_COUNT..FULL_FEATURE_COUNT].copy_from_slice(dv);
                let raw_f = self.full_ensemble.predict_raw(&full_feats);
                let pf =
                    sigmoid_f64(self.full_platt_a as f64 * raw_f + self.full_platt_b as f64) as f32;
                let raw_d = self.descend_ensemble.predict_raw(&full_feats);
                let pd =
                    sigmoid_f64(self.descend_platt_a as f64 * raw_d + self.descend_platt_b as f64)
                        as f32;
                (Some(pf), Some(pd))
            }
            None => (None, None),
        };
        (p_text, p_route, p_full, p_descend)
    }

    fn resolve_explorer_action(
        &self,
        cp: &CanonicalPath,
        decision: Decision,
        guard: Option<&'static str>,
        p_descend: Option<f32>,
        disk: Option<&DiskFeatures>,
    ) -> ExplorerAction {
        if decision == Decision::Track {
            return ExplorerAction::Track;
        }
        let has_subdirs = disk.is_none_or(|d| d.subdirs > 0);
        if !has_subdirs {
            return if decision == Decision::Reject {
                ExplorerAction::Reject
            } else {
                ExplorerAction::Review
            };
        }
        if matches!(
            guard,
            Some(
                "dangerous_sync_root"
                    | "engine_editor_data"
                    | "nongame_app_dir"
                    | "cache_or_crash_dir"
                    | "foreign_content_dir"
                    | "screenshots_only"
                    | "backup_mirror_with_sibling"
                    | "install_or_prefix_folder"
            )
        ) {
            return ExplorerAction::Reject;
        }
        if matches!(
            guard,
            Some(
                "has_more_specific_save_subdir"
                    | "container_dir_without_own_files"
                    | "wrapper_container_root"
                    | "emulator_container_root"
                    | "unreal_saved_without_savegames"
            )
        ) || disk.is_some_and(|d| d.values[16] > 0.5)
        {
            return ExplorerAction::Descend;
        }
        if !is_nongame_app_dir(cp) && p_descend.is_some_and(|pd| pd >= self.descend_tau) {
            return ExplorerAction::Descend;
        }
        if decision == Decision::Reject {
            ExplorerAction::Reject
        } else {
            ExplorerAction::Review
        }
    }

    /// Full triage decision with hard safety guards, dangerous-zone caution bar,
    /// calibrated 3-way conformal bands, and learned explorer `DESCEND` action.
    pub fn triage(
        &self,
        cp: &CanonicalPath,
        ctx: &CatalogContext,
        disk: Option<&DiskFeatures>,
    ) -> TriageOutput {
        let disk_vals = disk.map(|d| &d.values);
        let names_mark = match (&self.names, disk) {
            (Some(layer), Some(d)) => layer.mark(&d.names),
            _ => f32::NAN,
        };
        let (p_text, p_route, p_full, p_descend) =
            self.evaluate_raw_vectors(cp, ctx, disk_vals, names_mark);

        let mut notes = Vec::new();
        if let Some(d) = disk {
            notes.extend(d.summary_tags.iter().cloned());
        }

        let finish =
            |decision: Decision, guard: Option<&'static str>, notes: Vec<String>| -> TriageOutput {
                let explorer_action =
                    self.resolve_explorer_action(cp, decision, guard, p_descend, disk);
                TriageOutput {
                    decision,
                    explorer_action,
                    p_text,
                    p_route,
                    p_full,
                    p_descend,
                    used_hard_guard: guard,
                    canonical_path: cp.canonical_str.clone(),
                    notes,
                }
            };

        // Hard safety guards (never overridden by probabilities or catalog_exact)
        if is_engine_userdata_root(cp) {
            return finish(Decision::Reject, Some("wrapper_container_root"), notes);
        }
        if is_engine_editor_dir(cp) {
            return finish(Decision::Reject, Some("engine_editor_data"), notes);
        }
        if is_dangerous_root_canon(cp) {
            return finish(Decision::Reject, Some("dangerous_sync_root"), notes);
        }
        if is_wrapper_root_canon(cp) {
            return finish(Decision::Reject, Some("wrapper_container_root"), notes);
        }
        if is_emulator_root_canon(cp)
            || cp
                .segments
                .ends_with(&["mlc01".into(), "usr".into(), "save".into()])
        {
            return finish(Decision::Reject, Some("emulator_container_root"), notes);
        }
        // OS-specific internal trees (Windows Microsoft\Windows/Vault, macOS com.apple.*/Library
        // internals, Linux native XDG desktop plumbing).
        if is_os_internal_dir(cp, ctx.os_kind) && ctx.is_catalog_exact != 1.0 {
            return finish(Decision::Reject, Some("os_internal_dir"), notes);
        }
        if is_nongame_app_dir(cp) && ctx.is_catalog_exact != 1.0 {
            return finish(Decision::Reject, Some("nongame_app_dir"), notes);
        }
        // Steam client internal non-game appids under userdata/<uid>/: 7 (client config), 760 (screenshots), 241100 (controller).
        if cp.root_kind == ROOT_STEAMCLOUD
            && ctx.is_catalog_exact != 1.0
            && cp
                .segments
                .get(1)
                .is_some_and(|id| matches!(id.as_str(), "7" | "760" | "241100"))
        {
            return finish(Decision::Reject, Some("steam_internal_appid"), notes);
        }
        // macOS `.app` application bundles inside game installs are binary payloads, never save dirs.
        if cp
            .segments
            .windows(2)
            .any(|w| w[0].ends_with(".app") && w[1] == "contents")
            || (cp.root_kind == ROOT_GAMEDIR
                && cp.segments.last().is_some_and(|s| s.ends_with(".app")))
        {
            return finish(Decision::Reject, Some("install_or_prefix_folder"), notes);
        }
        if let Some(raw_leaf) = cp.raw_segments.last() {
            let leaf_low = raw_leaf.to_lowercase();
            // SaveCache / ShaderCache / DX12Cache are always regenerable caches.
            if is_cache_or_neg_dir(&leaf_low)
                && (leaf_low.contains("cache") || leaf_low.contains("crash"))
            {
                return finish(Decision::Reject, Some("cache_or_crash_dir"), notes);
            }
            // Dedicated foreign content dirs (Mods, Workshop, Replays, Videos, Minimap,
            // resource/shader packs, browser storage) are not saves unless catalog_exact.
            let parent_is_minecraft =
                cp.segments.len() >= 2 && cp.segments[cp.segments.len() - 2] == ".minecraft";
            if ctx.is_catalog_exact != 1.0
                && (matches!(
                    leaf_low.as_str(),
                    "mods"
                        | "mod"
                        | "modsstorage"
                        | "modstorage"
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
                        | "d3d12"
                        | "d3d11"
                        | "vulkan"
                        | ".sentry-native"
                        | ".gitignore"
                ) || (parent_is_minecraft
                    && matches!(leaf_low.as_str(), "stats" | "versions" | "assets")))
            {
                return finish(Decision::Reject, Some("foreign_content_dir"), notes);
            }
            // Backup mirror sitting next to a non-backup sibling (e.g. SaveGamesBackup beside SaveGames).
            if ends_with_backup_suffix(raw_leaf) && disk.is_some_and(|d| d.values[14] > 0.5) {
                return finish(Decision::Reject, Some("backup_mirror_with_sibling"), notes);
            }
        }
        if let Some(d) = disk {
            if d.values[11] > 0.5 {
                return finish(Decision::Reject, Some("install_or_prefix_folder"), notes);
            }
            if d.values[13] > 0.5 {
                return finish(
                    Decision::Reject,
                    Some("unreal_saved_without_savegames"),
                    notes,
                );
            }
            if d.values[10] > 0.5 {
                return finish(Decision::Reject, Some("screenshots_only"), notes);
            }
            if d.values[1] > 0.5 {
                if ctx.is_catalog_exact == 1.0 || (d.leaf_is_save_named && p_route >= 0.85) {
                    return finish(Decision::Review, Some("empty_folder_wait"), notes);
                }
                return finish(Decision::Reject, Some("empty_non_save_dir"), notes);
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

        // Anti-parent guards: hold parent containers in REVIEW (explorer action -> DESCEND).
        // Even if a catalog lists a broad parent (`Paradox Interactive/Stellaris`), never TRACK
        // the parent when a populated dedicated save child (`save games/`, `Saves/`) exists on disk.
        if decision == Decision::Track && disk.is_some_and(|d| d.values[16] > 0.5) {
            return finish(
                Decision::Review,
                Some("has_more_specific_save_subdir"),
                notes,
            );
        }
        if decision == Decision::Track
            && ctx.is_catalog_exact != 1.0
            && disk.is_some_and(|d| d.top_files == 0 && d.subdirs >= 1 && !d.leaf_is_save_named)
        {
            return finish(
                Decision::Review,
                Some("container_dir_without_own_files"),
                notes,
            );
        }

        // Dangerous-territory caution bar: inside install roots or top-level Documents,
        // tend to REVIEW unless evidence passes a stricter bar (still allows TRACK).
        let mut guard_out = None;
        let in_danger = effective_dangerous_zone(cp, ctx.in_dangerous_zone) > 0.5;
        if decision == Decision::Track && in_danger && ctx.is_catalog_exact != 1.0 {
            let danger_bar = (tau_trk + 0.035).clamp(0.955, 0.975);
            // A high score alone is not enough in an install tree: Doki Doki Literature Club's
            // `game/characters` scored 0.982. A save-named folder on the path, or a peek that
            // read a save format, is what separates saves from the game's own data there.
            let save_evidence = cp.segments.iter().any(|s| segment_is_save_named(s))
                || disk.is_some_and(|d| d.leaf_is_save_named || d.values[18] > 0.5);
            if prob < danger_bar || !save_evidence {
                decision = Decision::Review;
                guard_out = Some("dangerous_zone_tends_review");
            }
        }

        // Never silently reject a catalog-exact non-empty folder unless a hard structural guard
        // fired above (protects real exceptions like Space Marine 2 `Main\config\*.cfg`).
        if decision == Decision::Reject && ctx.is_catalog_exact == 1.0 {
            decision = Decision::Review;
            guard_out = Some("catalog_exact_no_silent_reject");
        }

        finish(decision, guard_out, notes)
    }
}

#[cfg(test)]
mod tests {
    use super::super::features::{canonicalize_path, scan_disk_features, OS_WINDOWS};
    use super::*;

    const HEADER: usize = 100;
    const PLAIN: &[u8] = include_bytes!("../../data/hoard_triage.bin");

    fn u32_at(b: &[u8], at: usize) -> usize {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    fn node(feature: u8, left: u16, right: u16, value: f32) -> Vec<u8> {
        let mut n = vec![feature, 1];
        for v in [left, right, 0] {
            n.extend(v.to_le_bytes());
        }
        n.extend(value.to_le_bytes());
        n
    }

    /// A format 3 model with the built-in one's first and third heads. The last head is a
    /// single tree that says yes when `feature` is over zero, so its answer is all about
    /// that one number. Every weight of the names layer is `weight`.
    fn with_names(weight: i8, feature: usize) -> Vec<u8> {
        let sizes: Vec<usize> = (0..6).map(|i| u32_at(PLAIN, HEADER - 24 + i * 4)).collect();
        let head = |i: usize| sizes[i * 2] * 4 + sizes[i * 2 + 1] * 12;
        let full = HEADER + u32_at(PLAIN, 20) + head(0);
        let mut b = PLAIN[..full].to_vec();
        b[4..8].copy_from_slice(&3u32.to_le_bytes());
        b[8..12].copy_from_slice(&NAMES_SCHEMA_VERSION.to_le_bytes());
        b[18..20].copy_from_slice(&(FULL_FEATURE_COUNT as u16 + 1).to_le_bytes());
        b[HEADER - 16..HEADER - 12].copy_from_slice(&1u32.to_le_bytes());
        b[HEADER - 12..HEADER - 8].copy_from_slice(&3u32.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(node(feature as u8, 1, 2, 0.0));
        b.extend(node(255, 0, 0, -1.0));
        b.extend(node(255, 0, 0, 1.0));
        b.extend(&PLAIN[full + head(1)..full + head(1) + head(2)]);
        b.extend(16u32.to_le_bytes());
        b.extend(0.1f32.to_le_bytes());
        b.extend(0f32.to_le_bytes());
        b.extend([weight as u8; 16]);
        b
    }

    fn answer(model: &TriageModel) -> TriageOutput {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("slot1")).unwrap();
        for f in ["save1.sav", "slot1/world.dat"] {
            std::fs::write(tmp.path().join(f), [7u8; 900]).unwrap();
        }
        let disk = scan_disk_features(tmp.path(), 0);
        let mut names = disk.as_ref().unwrap().names.clone();
        names.sort();
        assert_eq!(
            names,
            [("save1.sav".into(), 900), ("slot1/world.dat".into(), 900)]
        );
        let cp = canonicalize_path(r"C:\Users\Alice\AppData\LocalLow\Studio\Some Game");
        model.triage(&cp, &CatalogContext::empty(OS_WINDOWS), disk.as_ref())
    }

    #[test]
    fn the_names_mark_reaches_the_last_head_and_only_it() {
        let ask = |weight, feature| {
            answer(&TriageModel::from_bytes(&with_names(weight, feature)).unwrap())
        };
        let (low, high) = (ask(-9, FULL_FEATURE_COUNT), ask(9, FULL_FEATURE_COUNT));
        assert!(
            low.p_full < high.p_full,
            "{:?} {:?}",
            low.p_full,
            high.p_full
        );
        assert_eq!(low.p_route, high.p_route);
        assert_eq!(low.p_descend, high.p_descend);
        // A tree that looks at another number does not notice.
        assert_eq!(ask(-9, 0).p_full, ask(9, 0).p_full);
    }

    fn section(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&name[..], &(body.len() as u32).to_le_bytes(), body].concat()
    }

    /// A later model can bring more than this Hoard knows. What it does not know it passes
    /// over, and a rule that makes no sense refuses the model, so the last good one stays.
    #[test]
    fn a_model_brings_its_rules_and_what_is_new_is_passed_over() {
        let plain = with_names(1, FULL_FEATURE_COUNT);
        let read = |more: Vec<u8>| TriageModel::from_bytes(&[plain.clone(), more].concat());
        assert_eq!(read(Vec::new()).unwrap().rules.ask, Rules::default().ask);
        let rule = section(b"RULE", br#"{"marks":{"ask":0.4}}"#);
        let novel = section(b"NEW!", &[7; 300]);
        for more in [
            rule.clone(),
            [novel.clone(), rule.clone()].concat(),
            [rule.clone(), novel.clone()].concat(),
        ] {
            assert_eq!(read(more).unwrap().rules.ask, 0.4);
        }
        assert!(read(section(b"RULE", b"{")).is_err());
        assert!(read(novel[..novel.len() - 1].to_vec()).is_err());
        assert!(read(b"RULE".to_vec()).is_err());
    }

    #[test]
    fn each_format_goes_with_its_own_schema() {
        let good = with_names(1, FULL_FEATURE_COUNT);
        assert_eq!(
            TriageModel::from_bytes(&good).unwrap().schema_version,
            NAMES_SCHEMA_VERSION
        );
        let mut old_schema = good.clone();
        old_schema[8..12].copy_from_slice(&FEATURE_SCHEMA_VERSION.to_le_bytes());
        let mut old_format = good.clone();
        old_format[4..8].copy_from_slice(&2u32.to_le_bytes());
        let mut longer = good.clone();
        longer.push(0);
        for bad in [
            &old_schema[..],
            &old_format,
            &longer,
            &good[..good.len() - 1],
        ] {
            assert!(TriageModel::from_bytes(bad).is_err());
        }
    }
}
