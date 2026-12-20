//! Bounded local recipe memory for client-side compression and delta decisions.
//!
//! Keys recipes by `(save_id, ext, mem_magic_tag, ent_bucket, size_class)` so
//! files with different internal formats under the same extension never thrash
//! each other's assigned strategy.

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::features::{
    size_class, CompressAction, DELTA_MAX_BYTES, DELTA_MIN_BYTES, FASTCDC_MIN_BYTES, MAGIC_ZIP,
    SMALL_FILE_FLOOR, SOLID_PACK_MAX_BYTES,
};

pub const MAX_RECIPES: usize = 1024;
pub const RECHECK_EVERY_N: u32 = 20;
pub const FAILURES_BEFORE_COOLDOWN: u32 = 2;
pub const COOLDOWN_UPLOADS: u32 = 20;

/// Minimum absolute byte saving required before storing a patch instead of a
/// whole blob, preventing micro-deltas on tiny files from adding dependency overhead.
const MIN_PATCH_SAVING_BYTES: u64 = 4 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionRecipe {
    pub assigned_action: CompressAction,
    pub verified: bool,
    pub cycles_since_check: u32,
    pub deflate_hint_raw: Option<(u8, u8)>,
    pub deflate_hint_zlib: Option<(u8, u8)>,
    pub ewma_zstd_ratio: f32,
    pub ewma_patch_ratio: f32,
    pub raw_failures: u32,
    pub patch_failures: u32,
    pub inflate_failures: u32,
    pub inflate_cooldown: u32,
    pub patch_cooldown: u32,
    pub zstd_cooldown: u32,
    pub last_size_bytes: u64,
    pub runs: u32,
    #[serde(default)]
    pub patch_runs: u32,
    #[serde(default)]
    pub zstd_runs: u32,
    #[serde(default)]
    pub struct_bin_params: Option<(u8, u8, u8)>,
    #[serde(default)]
    pub struct_bin_misses: u8,
    #[serde(default)]
    pub struct_bin_cooldown: u8,
    pub updated_at_secs: u64,
}

impl Default for CompressionRecipe {
    fn default() -> Self {
        Self {
            assigned_action: CompressAction::ZstdFast,
            verified: false,
            cycles_since_check: 0,
            deflate_hint_raw: None,
            deflate_hint_zlib: None,
            ewma_zstd_ratio: 1.0,
            ewma_patch_ratio: 0.0,
            raw_failures: 0,
            patch_failures: 0,
            inflate_failures: 0,
            inflate_cooldown: 0,
            patch_cooldown: 0,
            zstd_cooldown: 0,
            last_size_bytes: 0,
            runs: 0,
            patch_runs: 0,
            zstd_runs: 0,
            struct_bin_params: None,
            struct_bin_misses: 0,
            struct_bin_cooldown: 0,
            updated_at_secs: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AssignedLookup {
    pub action: Option<CompressAction>,
    pub hint_raw: Option<(u8, u8)>,
    pub hint_zlib: Option<(u8, u8)>,
    pub needs_cold_probe: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionMemory {
    pub max_entries: usize,
    pub recheck_every: u32,
    pub recipes: HashMap<String, CompressionRecipe>,
    #[serde(skip)]
    dirty: bool,
}

impl Default for CompressionMemory {
    fn default() -> Self {
        Self::new(MAX_RECIPES, RECHECK_EVERY_N)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl CompressionMemory {
    pub fn new(max_entries: usize, recheck_every: u32) -> Self {
        Self {
            max_entries,
            recheck_every,
            recipes: HashMap::new(),
            dirty: false,
        }
    }

    pub fn make_key(
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> String {
        let e = ext.trim_start_matches('.').to_ascii_lowercase();
        let e_str = if e.is_empty() { "_" } else { e.as_str() };
        let sc = size_class(size_bytes);
        format!("{save_id}|{e_str}|m{magic_tag}|e{ent_bucket}|s{sc}")
    }

    /// Adaptive delta acceptance bar: requires at least 20% savings and 4 KiB
    /// absolute reduction below 50 MiB, or at least 15% savings at or above
    /// 50 MiB where absolute savings are already megabytes.
    pub fn patch_worthwhile(patch_bytes: u64, plain_bytes: u64, raw_bytes: u64) -> bool {
        if plain_bytes == 0 || patch_bytes >= plain_bytes {
            return false;
        }
        if plain_bytes.saturating_sub(patch_bytes) < MIN_PATCH_SAVING_BYTES {
            return false;
        }
        if raw_bytes >= 50 * 1024 * 1024 {
            patch_bytes.saturating_mul(100) < plain_bytes.saturating_mul(85)
        } else {
            patch_bytes.saturating_mul(100) < plain_bytes.saturating_mul(80)
        }
    }

    fn size_drifted(rec: &CompressionRecipe, size_bytes: u64) -> bool {
        if rec.last_size_bytes == 0 || size_bytes == 0 {
            return false;
        }
        let a = size_bytes as f64;
        let b = rec.last_size_bytes as f64;
        (a / b).max(b / a) >= 4.0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn lookup_assigned(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
        has_similar_base: bool,
        is_constrained_device: bool,
        allow_solid_pack: bool,
        allow_fastcdc: bool,
        allow_unwrap: bool,
    ) -> AssignedLookup {
        if size_bytes < SMALL_FILE_FLOOR && !allow_solid_pack {
            return AssignedLookup {
                action: Some(CompressAction::Raw),
                hint_raw: None,
                hint_zlib: None,
                needs_cold_probe: false,
            };
        }

        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        let Some(rec) = self.recipes.get_mut(&key) else {
            return AssignedLookup {
                action: None,
                hint_raw: None,
                hint_zlib: None,
                needs_cold_probe: true,
            };
        };

        if !rec.verified {
            return AssignedLookup {
                action: None,
                hint_raw: rec.deflate_hint_raw,
                hint_zlib: rec.deflate_hint_zlib,
                needs_cold_probe: true,
            };
        }

        if Self::size_drifted(rec, size_bytes) {
            rec.verified = false;
            rec.cycles_since_check = 0;
            rec.inflate_cooldown = 0;
            rec.patch_cooldown = 0;
            rec.zstd_cooldown = 0;
            rec.inflate_failures = 0;
            rec.patch_failures = 0;
            rec.raw_failures = 0;
            self.dirty = true;
            return AssignedLookup {
                action: None,
                hint_raw: rec.deflate_hint_raw,
                hint_zlib: rec.deflate_hint_zlib,
                needs_cold_probe: true,
            };
        }

        let can_delta =
            has_similar_base && (DELTA_MIN_BYTES..=DELTA_MAX_BYTES).contains(&size_bytes);
        if can_delta
            && !matches!(
                rec.assigned_action,
                CompressAction::DeltaRaw
                    | CompressAction::UnwrapPreflate
                    | CompressAction::FastCdc
            )
            && rec.patch_cooldown == 0
            && rec.inflate_cooldown == 0
            && rec.patch_failures == 0
            && rec.inflate_failures == 0
        {
            return AssignedLookup {
                action: None,
                hint_raw: rec.deflate_hint_raw,
                hint_zlib: rec.deflate_hint_zlib,
                needs_cold_probe: true,
            };
        }

        if rec.cycles_since_check >= self.recheck_every {
            rec.cycles_since_check = 0;
            self.dirty = true;
            return AssignedLookup {
                action: None,
                hint_raw: rec.deflate_hint_raw,
                hint_zlib: rec.deflate_hint_zlib,
                needs_cold_probe: true,
            };
        }

        rec.cycles_since_check += 1;
        self.dirty = true;
        let mut act = rec.assigned_action;
        if act == CompressAction::DeltaRaw && !can_delta {
            act = if rec.zstd_cooldown > 0 {
                CompressAction::Raw
            } else {
                CompressAction::ZstdFast
            };
        }
        if act == CompressAction::UnwrapPreflate && !allow_unwrap {
            act = if rec.zstd_cooldown > 0 {
                CompressAction::Raw
            } else {
                CompressAction::ZstdFast
            };
        }
        if act == CompressAction::FastCdc && (!allow_fastcdc || size_bytes < FASTCDC_MIN_BYTES) {
            act = if rec.zstd_cooldown > 0 {
                CompressAction::Raw
            } else {
                CompressAction::ZstdFast
            };
        }
        if act == CompressAction::SolidPack
            && (!allow_solid_pack || size_bytes >= SOLID_PACK_MAX_BYTES)
        {
            act = if size_bytes < SMALL_FILE_FLOOR {
                CompressAction::Raw
            } else {
                CompressAction::ZstdFast
            };
        }
        if is_constrained_device && act == CompressAction::HighRatio {
            act = CompressAction::ZstdFast;
        }
        AssignedLookup {
            action: Some(act),
            hint_raw: rec.deflate_hint_raw,
            hint_zlib: rec.deflate_hint_zlib,
            needs_cold_probe: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn refine_cold_with_memory(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
        cold_action: CompressAction,
        has_similar_base: bool,
        is_constrained_device: bool,
    ) -> (CompressAction, Option<(u8, u8)>, Option<(u8, u8)>) {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        let Some(rec) = self.recipes.get_mut(&key) else {
            return (cold_action, None, None);
        };

        rec.inflate_cooldown = rec.inflate_cooldown.saturating_sub(1);
        rec.patch_cooldown = rec.patch_cooldown.saturating_sub(1);
        rec.zstd_cooldown = rec.zstd_cooldown.saturating_sub(1);
        self.dirty = true;

        if cold_action == CompressAction::UnwrapPreflate && rec.inflate_cooldown > 0 {
            let fallback = if has_similar_base && rec.patch_cooldown == 0 {
                CompressAction::DeltaRaw
            } else if rec.zstd_cooldown > 0 {
                CompressAction::Raw
            } else {
                CompressAction::ZstdFast
            };
            return (fallback, None, None);
        }
        if cold_action == CompressAction::DeltaRaw && rec.patch_cooldown > 0 {
            let fallback = if rec.zstd_cooldown > 0 {
                CompressAction::Raw
            } else if !is_constrained_device && rec.ewma_zstd_ratio < 0.50 {
                CompressAction::HighRatio
            } else {
                CompressAction::ZstdFast
            };
            return (fallback, None, None);
        }
        if matches!(
            cold_action,
            CompressAction::ZstdFast | CompressAction::HighRatio
        ) && rec.zstd_cooldown > 0
        {
            return (CompressAction::Raw, None, None);
        }
        (cold_action, rec.deflate_hint_raw, rec.deflate_hint_zlib)
    }

    pub fn should_keep_base(
        &self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> bool {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        let Some(rec) = self.recipes.get(&key) else {
            return true;
        };
        if magic_tag == MAGIC_ZIP {
            !(rec.inflate_cooldown > 0
                || (rec.verified
                    && rec.assigned_action == CompressAction::Raw
                    && rec.inflate_failures > 0))
        } else {
            !(rec.patch_cooldown > 0
                || (rec.verified
                    && rec.assigned_action == CompressAction::Raw
                    && rec.patch_failures > 0))
        }
    }

    /// True when recent patches against the current depth-1 base have drifted
    /// past ~38% of file size, signalling that this upload should promote a
    /// fresh whole keyframe instead of patching.
    pub fn should_refresh_keyframe(
        &self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> bool {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        let Some(rec) = self.recipes.get(&key) else {
            return false;
        };
        rec.patch_runs >= 3
            && matches!(
                rec.assigned_action,
                CompressAction::DeltaRaw | CompressAction::UnwrapPreflate
            )
            && rec.ewma_patch_ratio > 0.38
    }

    /// Resets the patch drift tracker after a fresh whole keyframe is uploaded.
    pub fn note_keyframe_refreshed(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
    ) {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        if let Some(rec) = self.recipes.get_mut(&key) {
            rec.ewma_patch_ratio = 0.0;
            rec.patch_runs = 0;
            rec.updated_at_secs = now_secs();
            self.dirty = true;
        }
    }

    pub fn make_struct_key(
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        head4: u32,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> String {
        let e = ext.trim_start_matches('.').to_ascii_lowercase();
        let sc = size_class(size_bytes);
        if e.is_empty() && magic_tag == super::features::MAGIC_UNKNOWN {
            format!("{save_id}|_|h{head4:08x}|e{ent_bucket}|s{sc}")
        } else {
            let e_str = if e.is_empty() { "_" } else { e.as_str() };
            format!("{save_id}|{e_str}|m{magic_tag}|e{ent_bucket}|s{sc}")
        }
    }

    /// Returns `(cached_params, in_cooldown)` for guarded `StructBin` detection,
    /// ticking down cooldown when active.
    pub fn struct_bin_lookup(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        head4: u32,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> (Option<hoard_deflate::struct_bin::StructBinParams>, bool) {
        let key = Self::make_struct_key(save_id, ext, magic_tag, head4, ent_bucket, size_bytes);
        let Some(rec) = self.recipes.get_mut(&key) else {
            return (None, false);
        };
        if rec.struct_bin_cooldown > 0 {
            rec.struct_bin_cooldown -= 1;
            self.dirty = true;
            return (None, true);
        }
        let params = rec
            .struct_bin_params
            .map(|(mode, stride, phase)| hoard_deflate::struct_bin::StructBinParams {
                mode,
                stride,
                phase,
            });
        (params, false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_struct_bin(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        head4: u32,
        ent_bucket: u8,
        size_bytes: u64,
        won: Option<hoard_deflate::struct_bin::StructBinParams>,
    ) {
        let key = Self::make_struct_key(save_id, ext, magic_tag, head4, ent_bucket, size_bytes);
        let rec = self.recipes.entry(key).or_default();
        rec.updated_at_secs = now_secs();
        self.dirty = true;
        if let Some(p) = won {
            rec.struct_bin_params = Some((p.mode, p.stride, p.phase));
            rec.struct_bin_misses = 0;
            rec.struct_bin_cooldown = 0;
        } else {
            rec.struct_bin_misses = rec.struct_bin_misses.saturating_add(1);
            if rec.struct_bin_misses >= 2 {
                rec.struct_bin_params = None;
                rec.struct_bin_cooldown = COOLDOWN_UPLOADS as u8;
                rec.struct_bin_misses = 0;
            }
        }
        self.evict_if_needed();
    }

    pub fn hints_for(
        &self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
    ) -> (Option<(u8, u8)>, Option<(u8, u8)>) {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        self.recipes
            .get(&key)
            .map(|r| (r.deflate_hint_raw, r.deflate_hint_zlib))
            .unwrap_or((None, None))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_outcome(
        &mut self,
        save_id: &str,
        ext: &str,
        magic_tag: u8,
        ent_bucket: u8,
        size_bytes: u64,
        attempted: CompressAction,
        succeeded: CompressAction,
        ratio: f32,
        hint_raw: Option<(u8, u8)>,
        hint_zlib: Option<(u8, u8)>,
    ) {
        let key = Self::make_key(save_id, ext, magic_tag, ent_bucket, size_bytes);
        let rec = self.recipes.entry(key).or_default();
        rec.runs = rec.runs.saturating_add(1);
        rec.last_size_bytes = size_bytes;
        rec.updated_at_secs = now_secs();
        self.dirty = true;

        let alpha = 0.4f32;
        match attempted {
            CompressAction::UnwrapPreflate => {
                if succeeded == CompressAction::UnwrapPreflate {
                    rec.inflate_failures = 0;
                    rec.inflate_cooldown = 0;
                    rec.assigned_action = CompressAction::UnwrapPreflate;
                    rec.verified = true;
                    rec.patch_runs = rec.patch_runs.saturating_add(1);
                    rec.ewma_patch_ratio = if rec.patch_runs == 1 {
                        ratio
                    } else {
                        alpha * ratio + (1.0 - alpha) * rec.ewma_patch_ratio
                    };
                    if hint_raw.is_some() {
                        rec.deflate_hint_raw = hint_raw;
                    }
                    if hint_zlib.is_some() {
                        rec.deflate_hint_zlib = hint_zlib;
                    }
                } else {
                    rec.inflate_failures = rec.inflate_failures.saturating_add(1);
                    if rec.inflate_failures >= FAILURES_BEFORE_COOLDOWN {
                        rec.inflate_cooldown = COOLDOWN_UPLOADS;
                        rec.assigned_action = succeeded;
                        rec.verified = true;
                    }
                }
            }
            CompressAction::DeltaRaw => {
                if succeeded == CompressAction::DeltaRaw {
                    rec.patch_failures = 0;
                    rec.patch_cooldown = 0;
                    rec.assigned_action = CompressAction::DeltaRaw;
                    rec.verified = true;
                    rec.patch_runs = rec.patch_runs.saturating_add(1);
                    rec.ewma_patch_ratio = if rec.patch_runs == 1 {
                        ratio
                    } else {
                        alpha * ratio + (1.0 - alpha) * rec.ewma_patch_ratio
                    };
                } else {
                    rec.patch_failures = rec.patch_failures.saturating_add(1);
                    if rec.patch_failures >= FAILURES_BEFORE_COOLDOWN {
                        rec.patch_cooldown = COOLDOWN_UPLOADS;
                        rec.assigned_action = succeeded;
                        rec.verified = true;
                    }
                }
            }
            _ => {}
        }

        match succeeded {
            CompressAction::ZstdFast
            | CompressAction::HighRatio
            | CompressAction::SolidPack
            | CompressAction::FastCdc => {
                rec.raw_failures = 0;
                rec.zstd_cooldown = 0;
                rec.assigned_action = succeeded;
                rec.verified = true;
                rec.zstd_runs = rec.zstd_runs.saturating_add(1);
                rec.ewma_zstd_ratio = if rec.zstd_runs == 1 {
                    ratio
                } else {
                    alpha * ratio + (1.0 - alpha) * rec.ewma_zstd_ratio
                };
            }
            CompressAction::Raw => {
                if matches!(
                    attempted,
                    CompressAction::ZstdFast | CompressAction::HighRatio
                ) {
                    rec.raw_failures = rec.raw_failures.saturating_add(1);
                    rec.zstd_runs = rec.zstd_runs.saturating_add(1);
                    rec.ewma_zstd_ratio = if rec.zstd_runs == 1 {
                        ratio
                    } else {
                        alpha * ratio + (1.0 - alpha) * rec.ewma_zstd_ratio
                    };
                    if rec.raw_failures >= FAILURES_BEFORE_COOLDOWN {
                        rec.zstd_cooldown = COOLDOWN_UPLOADS;
                        rec.assigned_action = CompressAction::Raw;
                        rec.verified = true;
                    }
                } else if attempted == CompressAction::Raw {
                    rec.assigned_action = CompressAction::Raw;
                    rec.verified = true;
                }
            }
            _ => {}
        }

        self.evict_if_needed();
    }

    fn evict_if_needed(&mut self) {
        if self.recipes.len() <= self.max_entries {
            return;
        }
        let mut by_age: Vec<(String, u64)> = self
            .recipes
            .iter()
            .map(|(k, v)| (k.clone(), v.updated_at_secs))
            .collect();
        by_age.sort_by_key(|(_, t)| *t);
        let remove_n = self.recipes.len() - self.max_entries;
        for (k, _) in by_age.into_iter().take(remove_n) {
            self.recipes.remove(&k);
        }
    }

    pub fn save_if_dirty(&mut self, path: &Path) {
        if !self.dirty {
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec(self) {
            if crate::atomic_write::write_atomic(path, &bytes).is_ok() {
                self.dirty = false;
            }
        }
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}
