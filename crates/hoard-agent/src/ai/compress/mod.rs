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

/// High-RAM PCs allow up to 384 MiB inflated working forms; constrained
/// handhelds and low-RAM systems cap at 64 MiB.
const CONSTRAINED_RAM_FLOOR_BYTES: u64 = 6 * 1024 * 1024 * 1024;
const CONSTRAINED_INFLATED_CAP: usize = 64 << 20;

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
    if std::env::var("HOARD_AI_COMPRESS").is_ok_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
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

/// Maximum inflated working size for `HDF2` on this machine.
pub fn max_inflated_bytes() -> usize {
    if is_constrained_device() {
        CONSTRAINED_INFLATED_CAP
    } else {
        hoard_deflate::MAX_INFLATED_V2
    }
}

fn memory_path() -> Option<PathBuf> {
    Some(
        crate::config::CliConfig::cache_dir()
            .ok()?
            .join(MEMORY_FILENAME),
    )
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

/// Decides how to compress one whole file when it is not being uploaded as a
/// patch. Runs synchronously (reads at most 3 x 4 KiB) so callers should run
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

    if live && action == CompressAction::HighRatio {
        action = CompressAction::ZstdFast;
    }

    FileDecision {
        action,
        magic_tag: probe.mem_magic_tag,
        ent_bucket: probe.ent_bucket,
    }
}

pub(crate) fn should_refresh_keyframe(
    save_id: &str,
    rel: &str,
    path: &Path,
    size_bytes: u64,
) -> bool {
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

/// A remembered `(level, window)` for a deflate stream, when the memory has one.
pub type DeflateHint = Option<(u8, u8)>;

pub(crate) fn deflate_hints(
    save_id: &str,
    rel: &str,
    path: &Path,
    size_bytes: u64,
) -> (u8, u8, DeflateHint, DeflateHint) {
    let ext = file_ext(rel);
    let Ok((magic_tag, ent_bucket, _)) = read_head_sig(path) else {
        return (features::MAGIC_UNKNOWN, 1, None, None);
    };
    let (hr, hz) =
        with_memory(|mem| mem.hints_for(save_id, ext, magic_tag, ent_bucket, size_bytes))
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
    let ext = file_ext(rel);
    let _ = with_memory(|mem| {
        mem.record_outcome(
            save_id, ext, magic_tag, ent_bucket, size_bytes, attempted, succeeded, ratio, hint_raw,
            hint_zlib,
        )
    });
}

#[cfg(test)]
mod tests {
    use self::features::{memory_magic_tag, probe_bytes, MAGIC_UNKNOWN, MAGIC_ZIP};
    use super::*;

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
        assert!(!CompressionMemory::patch_worthwhile(
            85_000, 100_000, 500_000
        ));
        assert!(CompressionMemory::patch_worthwhile(
            75_000, 100_000, 500_000
        ));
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
