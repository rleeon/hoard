//! Client-side compression and delta decision engine.
//!
//! Combines a lightweight embedded decision-tree model (`hoard_compress.bin`),
//! bounded per-save recipe memory, live-game activity tracking, and a single
//! low-priority OS worker thread so uploads save maximum space without
//! competing with running games.

pub mod features;
pub mod memory;
pub mod model;
pub(crate) mod worker;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use self::features::{probe_file, read_head_sig, CompressAction};
use self::memory::CompressionMemory;
use self::model::{active_model, CompressCapabilities};

pub use self::model::{
    active_model as current_model, model_cache_path, reload_from_bytes, swap_model, CompressModel,
    MODEL_FILENAME,
};

pub const SCHEMA_VERSION: u32 = features::COMPRESS_SCHEMA_VERSION;

const MEMORY_FILENAME: &str = "compress_memory.json";

/// Dynamic memory tiers for inflated working forms and zstd window size.
/// Evaluated from live available memory so compression stays fast and bounded
/// even on busy PCs, laptops, and handhelds.
const CONSTRAINED_RAM_FLOOR_BYTES: u64 = 6 * 1024 * 1024 * 1024;
const HIGH_RAM_TOTAL_FLOOR_BYTES: u64 = 12 * 1024 * 1024 * 1024;
const LOW_AVAIL_FLOOR_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const HIGH_AVAIL_FLOOR_BYTES: u64 = 4 * 1024 * 1024 * 1024;

const LOW_TIER_INFLATED_CAP: usize = 32 << 20;
const MEDIUM_TIER_INFLATED_CAP: usize = 64 << 20;
const HIGH_TIER_INFLATED_CAP: usize = 256 << 20;

const LOW_TIER_WINDOW_LOG: u32 = 25;
const MEDIUM_TIER_WINDOW_LOG: u32 = 26;
const HIGH_TIER_WINDOW_LOG: u32 = 27;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    pub max_inflated: usize,
    pub max_window_log: u32,
    pub allow_sync_flush: bool,
}

static COMPRESS_ENABLED: AtomicBool = AtomicBool::new(true);
static GAME_ACTIVE: AtomicBool = AtomicBool::new(false);
static CONSTRAINED: OnceLock<bool> = OnceLock::new();
static SHARED_MEMORY: OnceLock<Mutex<(Option<PathBuf>, CompressionMemory)>> = OnceLock::new();

#[derive(Debug, Clone, Copy)]
pub struct CompressStatus {
    pub enabled: bool,
    pub schema_version: u32,
    pub build_id: u32,
}

/// Remote kill-switch controlled by the signed AI update channel (`channel.json`).
/// When disabled, uploads fall back to classic whole-file zstd/v1 patching while
/// restores always remain able to decode every previously uploaded encoding.
pub fn set_enabled(enabled: bool) {
    COMPRESS_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    if std::env::var("HOARD_AI_COMPRESS")
        .is_ok_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
    {
        return false;
    }
    COMPRESS_ENABLED.load(Ordering::Relaxed)
}

pub fn active_build_id() -> u32 {
    active_model().build_id
}

pub fn status() -> CompressStatus {
    let m = active_model();
    CompressStatus {
        enabled: is_enabled(),
        schema_version: m.schema_version,
        build_id: m.build_id,
    }
}

/// Updates whether any tracked game is currently running on this machine.
/// While true, the compression worker switches to LIVE mode (skipping slow
/// preflate and high-ratio levels so games never drop frames).
pub fn set_game_active(active: bool) {
    GAME_ACTIVE.store(active, Ordering::Relaxed);
}

pub fn is_game_active() -> bool {
    GAME_ACTIVE.load(Ordering::Relaxed)
}

/// True on handhelds or machines with under 6 GiB total RAM.
pub fn is_constrained_device() -> bool {
    *CONSTRAINED.get_or_init(|| {
        let mut sys = sysinfo::System::new();
        sys.refresh_memory();
        let total = sys.total_memory();
        (total > 0 && total < CONSTRAINED_RAM_FLOOR_BYTES)
            || std::env::var_os("SteamDeck").is_some()
    })
}

pub(crate) fn budget_for_memory(
    total_bytes: u64,
    available_bytes: u64,
    handheld: bool,
) -> MemoryBudget {
    let avail = if available_bytes > 0 {
        available_bytes
    } else {
        total_bytes / 2
    };
    if handheld
        || (total_bytes > 0 && total_bytes < CONSTRAINED_RAM_FLOOR_BYTES)
        || (avail > 0 && avail < LOW_AVAIL_FLOOR_BYTES)
    {
        MemoryBudget {
            max_inflated: LOW_TIER_INFLATED_CAP,
            max_window_log: LOW_TIER_WINDOW_LOG,
            allow_sync_flush: false,
        }
    } else if (total_bytes > 0 && total_bytes < HIGH_RAM_TOTAL_FLOOR_BYTES)
        || (avail > 0 && avail < HIGH_AVAIL_FLOOR_BYTES)
    {
        MemoryBudget {
            max_inflated: MEDIUM_TIER_INFLATED_CAP,
            max_window_log: MEDIUM_TIER_WINDOW_LOG,
            allow_sync_flush: false,
        }
    } else {
        MemoryBudget {
            max_inflated: HIGH_TIER_INFLATED_CAP,
            max_window_log: HIGH_TIER_WINDOW_LOG,
            allow_sync_flush: true,
        }
    }
}

/// Live RAM budget for the current upload: adapts both inflated container cap
/// and zstd `WindowLog` to available system memory.
pub fn memory_budget() -> MemoryBudget {
    if let Ok(tier) = std::env::var("HOARD_AI_RAM_TIER") {
        match tier.to_ascii_lowercase().as_str() {
            "low" => {
                return MemoryBudget {
                    max_inflated: LOW_TIER_INFLATED_CAP,
                    max_window_log: LOW_TIER_WINDOW_LOG,
                    allow_sync_flush: false,
                };
            }
            "medium" => {
                return MemoryBudget {
                    max_inflated: MEDIUM_TIER_INFLATED_CAP,
                    max_window_log: MEDIUM_TIER_WINDOW_LOG,
                    allow_sync_flush: false,
                };
            }
            "high" => {
                return MemoryBudget {
                    max_inflated: HIGH_TIER_INFLATED_CAP,
                    max_window_log: HIGH_TIER_WINDOW_LOG,
                    allow_sync_flush: true,
                };
            }
            _ => {}
        }
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    budget_for_memory(sys.total_memory(), sys.available_memory(), is_constrained_device())
}

/// Maximum inflated working size for `HDF2` and `hoard-v3` right now.
pub fn max_inflated_bytes() -> usize {
    memory_budget().max_inflated
}

fn memory_path() -> Option<PathBuf> {
    Some(crate::config::CliConfig::cache_dir().ok()?.join(MEMORY_FILENAME))
}

fn with_memory<R>(f: impl FnOnce(&mut CompressionMemory) -> R) -> Option<R> {
    let slot = SHARED_MEMORY.get_or_init(|| {
        let p = memory_path();
        let mem = p
            .as_deref()
            .map(CompressionMemory::load)
            .unwrap_or_default();
        Mutex::new((p, mem))
    });
    let mut guard = slot.lock().ok()?;
    let cur = memory_path();
    if guard.0 != cur {
        guard.1 = cur
            .as_deref()
            .map(CompressionMemory::load)
            .unwrap_or_default();
        guard.0 = cur;
    }
    Some(f(&mut guard.1))
}

pub(crate) fn flush_memory() {
    let Some(path) = memory_path() else { return };
    let _ = with_memory(|mem| mem.save_if_dirty(&path));
}

/// Result of consulting recipe memory and (on cold miss) the embedded model
/// for a single file upload.
#[derive(Debug, Clone)]
pub(crate) struct FileDecision {
    pub action: CompressAction,
    pub magic_tag: u8,
    pub ent_bucket: u8,
}

fn file_ext(rel: &str) -> &str {
    rel.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.').map(|(_, e)| e))
        .unwrap_or("")
}

/// Fast multi-offset sanity probe (4 x 4 KiB at 0%, 33%, 66%, 90%) that
/// catches false-RAW predictions when a file has a binary or random header
/// followed by a compressible body.
pub(crate) fn sanity_probe_compressible_bytes(data: &[u8]) -> bool {
    if data.len() < 256 {
        return false;
    }
    if data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || data.starts_with(&[0xff, 0xd8, 0xff])
        || data.starts_with(b"OggS")
        || (data.len() >= 12 && &data[4..8] == b"ftyp")
    {
        return false;
    }
    let sample: Vec<u8> = if data.len() <= 16 * 1024 {
        data.to_vec()
    } else {
        let mut buf = Vec::with_capacity(16 * 1024);
        let n = data.len();
        let offs = [0usize, n / 3, (n * 2) / 3, n.saturating_sub(4096)];
        for off in offs {
            let end = (off + 4096).min(n);
            buf.extend_from_slice(&data[off..end]);
        }
        buf
    };
    zstd::bulk::compress(&sample, 1)
        .map(|z| z.len().saturating_mul(100) < sample.len().saturating_mul(96))
        .unwrap_or(false)
}

/// Fast full-file zstd L1 + LDM check for large unknown-binary files that
/// looked incompressible on local 4 KiB windows (catches concatenated frame or
/// thumbnail caches with long-distance duplicates and compressible pockets).
fn ldm_l1_rescue_file(path: &Path, size_bytes: u64) -> bool {
    if !(128 * 1024..=(64 << 20)).contains(&size_bytes) {
        return false;
    }
    let Ok(data) = std::fs::read(path) else {
        return false;
    };
    if data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || data.starts_with(&[0xff, 0xd8, 0xff])
        || data.starts_with(b"OggS")
        || (data.len() >= 12 && &data[4..8] == b"ftyp")
    {
        return false;
    }
    hoard_deflate::v3::zstd_compress_with_ldm(&data, 1, true)
        .map(|z| z.len().saturating_mul(100) < data.len().saturating_mul(94))
        .unwrap_or(false)
}

fn sanity_probe_compressible_file(path: &Path, size_bytes: u64) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    if size_bytes < 256 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    if size_bytes <= 16 * 1024 {
        let mut buf = Vec::with_capacity(size_bytes as usize);
        if f.read_to_end(&mut buf).is_err() {
            return false;
        }
        return sanity_probe_compressible_bytes(&buf);
    }
    let mut head = [0u8; 4096];
    let Ok(n0) = f.read(&mut head) else {
        return false;
    };
    let h = &head[..n0];
    if h.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || h.starts_with(&[0xff, 0xd8, 0xff])
        || h.starts_with(b"OggS")
        || (h.len() >= 12 && &h[4..8] == b"ftyp")
    {
        return false;
    }
    let mut sample = Vec::with_capacity(16 * 1024);
    sample.extend_from_slice(h);
    let offs = [
        size_bytes / 3,
        (size_bytes * 2) / 3,
        size_bytes.saturating_sub(4096),
    ];
    let mut chunk = [0u8; 4096];
    for off in offs {
        if f.seek(SeekFrom::Start(off)).is_ok() {
            if let Ok(n) = f.read(&mut chunk) {
                sample.extend_from_slice(&chunk[..n]);
            }
        }
    }
    zstd::bulk::compress(&sample, 1)
        .map(|z| z.len().saturating_mul(100) < sample.len().saturating_mul(96))
        .unwrap_or(false)
}

/// Adaptive zstd level for whole-file compression: fast L3 in LIVE mode,
/// L5-L7 in BG mode depending on file size and model action.
pub(crate) fn whole_file_zstd_level(action: CompressAction, raw_len: u64, live: bool) -> i32 {
    if live {
        return 3;
    }
    match action {
        CompressAction::HighRatio => {
            if raw_len <= (8 << 20) {
                7
            } else {
                6
            }
        }
        _ => {
            if raw_len <= (2 << 20) {
                6
            } else {
                5
            }
        }
    }
}

/// Size-aware cutoff for keeping a zstd-compressed blob over raw:
/// >= 2 MiB: >= 2% and >= 64 KiB; 4 KiB..2 MiB: >= 5%; 256 B..4 KiB: >= 8% and >= 16 B.
pub(crate) fn zstd_worth_keeping(stored: u64, raw: u64) -> bool {
    if raw >= (2 << 20) {
        stored.saturating_mul(100) <= raw.saturating_mul(98) && raw.saturating_sub(stored) >= 65_536
    } else if raw >= 4096 {
        stored.saturating_add(stored / 20) < raw
    } else {
        stored + 16 < raw && stored.saturating_mul(100) <= raw.saturating_mul(92)
    }
}

/// Decides how to compress one whole file when it is not being uploaded as a
/// patch. Runs synchronously (reads at most 4 x 4 KiB) so callers should run
/// it on the low-priority worker thread.
pub(crate) fn decide_whole_file(
    save_id: &str,
    rel: &str,
    path: &Path,
    size_bytes: u64,
) -> FileDecision {
    let ext = file_ext(rel);
    let constrained = is_constrained_device();
    let live = is_game_active();

    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return FileDecision {
            action: CompressAction::ZstdFast,
            magic_tag: features::MAGIC_UNKNOWN,
            ent_bucket: 1,
        };
    };

    if let Some(hit) = with_memory(|mem| {
        mem.lookup_assigned(
            save_id,
            ext,
            magic_tag,
            ent_bucket,
            size_bytes,
            false,
            constrained,
            false,
            false,
            false,
        )
    }) {
        if let Some(mut act) = hit.action {
            // Catch compressible small files (256 B..16 KiB) that bypassed memory,
            // and large unknown-binary blobs (>= 1 MiB) with long-distance repeats.
            if act == CompressAction::Raw
                && size_bytes >= 256
                && size_bytes < features::SMALL_FILE_FLOOR
                && sanity_probe_compressible_file(path, size_bytes)
            {
                act = CompressAction::ZstdFast;
            } else if act == CompressAction::Raw
                && !live
                && !constrained
                && magic_tag == features::MAGIC_UNKNOWN
                && size_bytes >= (1 << 20)
                && ldm_l1_rescue_file(path, size_bytes)
            {
                act = CompressAction::ZstdFast;
            }
            if live && act == CompressAction::HighRatio {
                act = CompressAction::ZstdFast;
            }
            return FileDecision {
                action: act,
                magic_tag,
                ent_bucket,
            };
        }
    }

    let Ok(probe) = probe_file(path) else {
        return FileDecision {
            action: CompressAction::ZstdFast,
            magic_tag,
            ent_bucket,
        };
    };

    let (cold, _) = active_model().choose_cold_action(
        &probe,
        false,
        f32::NAN,
        constrained,
        0,
        f32::NAN,
        CompressCapabilities::hoard_client(false),
    );
    let (mut action, _, _) = with_memory(|mem| {
        mem.refine_cold_with_memory(
            save_id,
            ext,
            probe.mem_magic_tag,
            probe.ent_bucket,
            size_bytes,
            cold,
            false,
            constrained,
        )
    })
    .unwrap_or((cold, None, None));

    // Verify cold Raw predictions with a fast multi-offset probe so files with
    // random headers and compressible bodies are not skipped, plus a fast L1
    // LDM screen for larger unknown binaries with long-distance repeats.
    if action == CompressAction::Raw && size_bytes >= 256 {
        if sanity_probe_compressible_file(path, size_bytes)
            || (!live
                && !constrained
                && probe.mem_magic_tag == features::MAGIC_UNKNOWN
                && ldm_l1_rescue_file(path, size_bytes))
        {
            action = CompressAction::ZstdFast;
        }
    }

    if live && action == CompressAction::HighRatio {
        action = CompressAction::ZstdFast;
    }

    FileDecision {
        action,
        magic_tag: probe.mem_magic_tag,
        ent_bucket: probe.ent_bucket,
    }
}

pub(crate) fn should_refresh_keyframe(save_id: &str, rel: &str, path: &Path, size_bytes: u64) -> bool {
    let ext = file_ext(rel);
    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return false;
    };
    with_memory(|mem| mem.should_refresh_keyframe(save_id, ext, magic_tag, ent_bucket, size_bytes))
        .unwrap_or(false)
}

pub(crate) fn note_keyframe_refreshed(save_id: &str, rel: &str, path: &Path, size_bytes: u64) {
    let ext = file_ext(rel);
    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return;
    };
    let _ = with_memory(|mem| {
        mem.note_keyframe_refreshed(save_id, ext, magic_tag, ent_bucket, size_bytes)
    });
}

pub(crate) fn should_keep_base(save_id: &str, rel: &str, path: &Path, size_bytes: u64) -> bool {
    let ext = file_ext(rel);
    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return true;
    };
    with_memory(|mem| mem.should_keep_base(save_id, ext, magic_tag, ent_bucket, size_bytes))
        .unwrap_or(true)
}

pub(crate) fn struct_bin_hint(
    save_id: &str,
    rel: &str,
    head: &[u8],
    size_bytes: u64,
) -> (u8, u32, u8, Option<hoard_deflate::struct_bin::StructBinParams>, bool) {
    let ext = file_ext(rel);
    let mk = features::detect_magic_kind(head);
    let magic_tag = features::memory_magic_tag(head, mk);
    let ent_bucket = features::entropy_bucket(head);
    let head4 = if head.len() >= 4 {
        u32::from_le_bytes([head[0], head[1], head[2], head[3]])
    } else {
        0
    };
    let (params, cooldown) = with_memory(|mem| {
        mem.struct_bin_lookup(save_id, ext, magic_tag, head4, ent_bucket, size_bytes)
    })
    .unwrap_or((None, false));
    (magic_tag, head4, ent_bucket, params, cooldown)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_struct_bin_outcome(
    save_id: &str,
    rel: &str,
    magic_tag: u8,
    head4: u32,
    ent_bucket: u8,
    size_bytes: u64,
    won: Option<hoard_deflate::struct_bin::StructBinParams>,
) {
    let ext = file_ext(rel);
    let _ = with_memory(|mem| {
        mem.record_struct_bin(save_id, ext, magic_tag, head4, ent_bucket, size_bytes, won)
    });
}

pub(crate) fn deflate_hints(
    save_id: &str,
    rel: &str,
    path: &Path,
    size_bytes: u64,
) -> (u8, u8, Option<(u8, u8)>, Option<(u8, u8)>) {
    let ext = file_ext(rel);
    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return (features::MAGIC_UNKNOWN, 1, None, None);
    };
    let (hr, hz) = with_memory(|mem| mem.hints_for(save_id, ext, magic_tag, ent_bucket, size_bytes))
        .unwrap_or((None, None));
    (magic_tag, ent_bucket, hr, hz)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_outcome(
    save_id: &str,
    rel: &str,
    magic_tag: u8,
    ent_bucket: u8,
    size_bytes: u64,
    attempted: CompressAction,
    succeeded: CompressAction,
    ratio: f32,
    hint_raw: Option<(u8, u8)>,
    hint_zlib: Option<(u8, u8)>,
) {
    super::report::file(&super::report::File {
        save_id,
        rel,
        size_bytes,
        tried: attempted.as_str(),
        used: succeeded.as_str(),
        ratio,
        magic_tag,
    });
    let ext = file_ext(rel);
    let _ = with_memory(|mem| {
        mem.record_outcome(
            save_id,
            ext,
            magic_tag,
            ent_bucket,
            size_bytes,
            attempted,
            succeeded,
            ratio,
            hint_raw,
            hint_zlib,
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use self::features::{memory_magic_tag, probe_bytes, MAGIC_UNKNOWN, MAGIC_ZIP};

    #[test]
    fn embedded_model_loads_and_scores_cleanly() {
        let model = active_model();
        assert_eq!(model.schema_version, SCHEMA_VERSION);
        assert!(status().build_id > 0);
        let text = vec![b'A'; 64 * 1024];
        let probe = probe_bytes(&text, "json");
        let (act, probs) = model.choose_cold_action(
            &probe,
            false,
            f32::NAN,
            false,
            0,
            f32::NAN,
            CompressCapabilities::hoard_client(false),
        );
        assert!(matches!(
            act,
            CompressAction::ZstdFast | CompressAction::HighRatio
        ));
        let sum: f32 = probs.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4, "softmax sum {sum}");
        assert_eq!(
            reload_from_bytes(include_bytes!("../../../data/hoard_compress.bin")).unwrap(),
            model.build_id
        );
    }

    #[test]
    fn custom_binary_headers_get_distinct_memory_tags() {
        let a = memory_magic_tag(b"FO4_payload", MAGIC_UNKNOWN);
        let b = memory_magic_tag(b"Headpayload", MAGIC_UNKNOWN);
        assert_ne!(a, MAGIC_UNKNOWN);
        assert_ne!(b, MAGIC_UNKNOWN);
        assert_ne!(a, b);
        assert_eq!(memory_magic_tag(b"PK\x03\x04", MAGIC_ZIP), MAGIC_ZIP);
    }

    #[test]
    fn adaptive_patch_bar_and_keyframe_refresh_work() {
        // Requires >= 20% saving and >= 4 KiB absolute reduction below 50 MiB.
        assert!(!CompressionMemory::patch_worthwhile(85_000, 100_000, 500_000));
        assert!(CompressionMemory::patch_worthwhile(75_000, 100_000, 500_000));
        assert!(!CompressionMemory::patch_worthwhile(14_000, 16_000, 20_000));
        // >= 50 MiB allows up to 85% of plain size.
        assert!(CompressionMemory::patch_worthwhile(
            82_000_000,
            100_000_000,
            120_000_000
        ));

        let mut mem = CompressionMemory::new(64, 20);
        for r in [0.15f32, 0.35, 0.55, 0.60] {
            mem.record_outcome(
                "s1",
                "fos",
                MAGIC_UNKNOWN,
                1,
                10_000_000,
                CompressAction::DeltaRaw,
                CompressAction::DeltaRaw,
                r,
                None,
                None,
            );
        }
        assert!(mem.should_refresh_keyframe("s1", "fos", MAGIC_UNKNOWN, 1, 10_000_000));
        mem.note_keyframe_refreshed("s1", "fos", MAGIC_UNKNOWN, 1, 10_000_000);
        assert!(!mem.should_refresh_keyframe("s1", "fos", MAGIC_UNKNOWN, 1, 10_000_000));
    }

    #[test]
    fn memory_budget_scales_with_live_ram() {
        let gib = 1024u64 * 1024 * 1024;
        // High-RAM desktop with plenty free keeps the full 192 MiB / wlog 26 tier.
        let hi = budget_for_memory(32 * gib, 16 * gib, false);
        assert_eq!(hi.max_inflated, HIGH_TIER_INFLATED_CAP);
        assert_eq!(hi.max_window_log, HIGH_TIER_WINDOW_LOG);
        assert!(hi.allow_sync_flush);

        // Busy 16 GiB desktop with only 3 GiB available drops to medium tier.
        let mid_busy = budget_for_memory(16 * gib, 3 * gib, false);
        assert_eq!(mid_busy.max_inflated, MEDIUM_TIER_INFLATED_CAP);
        assert_eq!(mid_busy.max_window_log, MEDIUM_TIER_WINDOW_LOG);
        assert!(!mid_busy.allow_sync_flush);

        // 8 GiB laptop with 5 GiB free stays in medium tier.
        let mid_8g = budget_for_memory(8 * gib, 5 * gib, false);
        assert_eq!(mid_8g.max_inflated, MEDIUM_TIER_INFLATED_CAP);
        assert_eq!(mid_8g.max_window_log, MEDIUM_TIER_WINDOW_LOG);

        // Low available RAM (< 2 GiB) or handheld drops to low tier without sync-flush.
        let low_avail = budget_for_memory(16 * gib, gib, false);
        assert_eq!(low_avail.max_inflated, LOW_TIER_INFLATED_CAP);
        assert_eq!(low_avail.max_window_log, LOW_TIER_WINDOW_LOG);
        assert!(!low_avail.allow_sync_flush);

        let deck = budget_for_memory(16 * gib, 12 * gib, true);
        assert_eq!(deck.max_inflated, LOW_TIER_INFLATED_CAP);
        assert_eq!(deck.max_window_log, LOW_TIER_WINDOW_LOG);
        assert!(!deck.allow_sync_flush);
    }

    #[tokio::test]
    async fn worker_thread_runs_jobs_and_survives_panic() {
        let ok = worker::run(|| 40 + 2).await.unwrap();
        assert_eq!(ok, 42);
        let err = worker::run(|| -> i32 { panic!("boom") }).await;
        assert!(err.is_err());
        let after = worker::run(|| 7 * 6).await.unwrap();
        assert_eq!(after, 42);
    }
}
