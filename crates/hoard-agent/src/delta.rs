//! zstd patches: a file encoded with an earlier version of it as the
//! reference prefix (what `zstd --patch-from` does). Fallout 4 saves 4 s to
//! 11 min apart: 21 MB of plain zstd become 0.7-1.9 MB, in 0.13-0.2 s.

use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};

pub(crate) const ENCODING: &str = "zstd-patch";
pub(crate) const INFLATED: &str = hoard_deflate::ENCODING;
pub(crate) const INFLATED_V2: &str = hoard_deflate::ENCODING_V2;
pub(crate) const LEPTON_JPEG: &str = hoard_deflate::ENCODING_LEPTON;
pub(crate) const V3_STANDALONE: &str = hoard_deflate::ENCODING_V3;
pub(crate) const V3_PATCH: &str = hoard_deflate::ENCODING_PATCH_V3;

/// Fast default level for LIVE mode.
const LEVEL: i32 = 3;

const MAX_ZSTD_PATCH_COMBINED: usize = 256 << 20;

fn zerr(code: usize) -> anyhow::Error {
    anyhow::anyhow!("zstd: {}", zstd::zstd_safe::get_error_name(code))
}

/// The zlib level and memory level that last rebuilt a stream.
pub type DeflateHint = Option<(u8, u8)>;

/// Patch `new` against `base` at the default level.
pub(crate) fn make(base: &[u8], new: &[u8]) -> Result<Vec<u8>> {
    make_with_level(base, new, LEVEL)
}

/// Patch `new` against `base` at an explicit zstd level using streaming output.
pub(crate) fn make_with_level(base: &[u8], new: &[u8], level: i32) -> Result<Vec<u8>> {
    make_with_level_window(base, new, level, hoard_deflate::v3::DEFAULT_MAX_WINDOW_LOG)
}

pub(crate) fn make_with_level_window(
    base: &[u8],
    new: &[u8],
    level: i32,
    max_window_log: u32,
) -> Result<Vec<u8>> {
    hoard_deflate::v3::zstd_patch_make_window(base, new, level, max_window_log)
}

/// The `size` raw bytes `patch` rebuilds from `base`.
pub(crate) fn apply(base: &[u8], patch: &[u8], size: usize) -> Result<Vec<u8>> {
    use zstd::zstd_safe::{DCtx, DParameter};
    let mut dctx = DCtx::create();
    dctx.set_parameter(DParameter::WindowLogMax(31))
        .map_err(zerr)?;
    dctx.ref_prefix(base).map_err(zerr)?;
    let mut out = vec![0u8; size];
    let n = dctx.decompress(&mut out[..], patch).map_err(zerr)?;
    ensure!(n == size, "patch rebuilt {n} bytes, expected {size}");
    Ok(out)
}

/// A `zstd-patch-inflated` blob for `new` against `base`, checked to rebuild
/// `sha`. `None` when nothing in `new` deflates back exactly. Stellaris holds
/// ~100 MB inflated, twice over at the peak: the caller runs one at a time.
pub(crate) fn make_inflated(base: &[u8], new: &[u8], sha: &str) -> Result<Option<Vec<u8>>> {
    let base_streams = hoard_deflate::streams(base);
    if base_streams.is_empty() {
        return Ok(None);
    }
    let Some(form) = hoard_deflate::inflate(new)? else {
        return Ok(None);
    };
    let mut reference = Vec::new();
    hoard_deflate::reference(base, &base_streams, &mut reference)?;
    let frame = make(&reference, &form)?;
    let form_len = form.len();
    drop(form);
    let rebuilt = rebuild(&reference, &frame, form_len, new.len())?;
    ensure!(
        hex::encode(Sha256::digest(&rebuilt)) == sha,
        "the inflated patch doesn't rebuild the file"
    );
    Ok(Some(hoard_deflate::pack(&base_streams, &frame)))
}

/// The `size` raw bytes a `zstd-patch-inflated` blob rebuilds from `base`.
pub(crate) fn apply_inflated(base: &[u8], blob: &[u8], size: usize) -> Result<Vec<u8>> {
    let (streams, frame) = hoard_deflate::unpack(blob)?;
    let form_len = zstd::zstd_safe::get_frame_content_size(frame)
        .ok()
        .flatten()
        .filter(|n| *n <= hoard_deflate::max_form_len(size as u64))
        .ok_or_else(|| anyhow::anyhow!("an inflated patch without a usable size"))?;
    let mut reference = Vec::new();
    hoard_deflate::reference(base, &streams, &mut reference)?;
    rebuild(&reference, frame, form_len as usize, size)
}

/// A `zstd-patch-inflated-v2` blob (`HDF2` + optional preflate fallback) for
/// `new` against `base`, verified to rebuild `sha` bit-for-bit.
pub(crate) struct InflatedV2Result {
    pub blob: Vec<u8>,
    pub hint_raw: DeflateHint,
    pub hint_zlib: DeflateHint,
}

pub(crate) fn make_inflated_v2(
    base: &[u8],
    new: &[u8],
    sha: &str,
    opts: hoard_deflate::InflateOpts,
) -> Result<Option<InflatedV2Result>> {
    let base_streams = hoard_deflate::streams_v2(base, opts.max_inflated);
    if base_streams.is_empty() {
        return Ok(None);
    }
    let Some(inflated) = hoard_deflate::inflate_v2(new, opts)? else {
        return Ok(None);
    };
    let mut reference = Vec::new();
    hoard_deflate::reference_v2(base, &base_streams, opts.max_inflated, &mut reference)?;
    let combined = reference.len().saturating_add(inflated.form.len());
    let p_level = if !opts.allow_slow || combined > (16 << 20) {
        3
    } else if combined > (4 << 20) {
        4
    } else {
        5
    };
    let mut frame = make_with_level(&reference, &inflated.form, p_level)?;
    // Selective btlazy2 (L9) escalation in BG mode for borderline deltas.
    if opts.allow_slow
        && combined <= (16 << 20)
        && frame.len().saturating_mul(100) >= new.len().saturating_mul(10)
        && frame.len().saturating_mul(100) <= new.len().saturating_mul(96)
    {
        if let Ok(f9) = make_with_level(&reference, &inflated.form, 9) {
            if f9.len() < frame.len() {
                frame = f9;
            }
        }
    }
    let form_len = inflated.form.len();
    let hint_raw = inflated.hint_raw;
    let hint_zlib = inflated.hint_zlib;
    drop(inflated);
    let rebuilt = rebuild(&reference, &frame, form_len, new.len())?;
    ensure!(
        hex::encode(Sha256::digest(&rebuilt)) == sha,
        "the inflated-v2 patch doesn't rebuild the file"
    );
    Ok(Some(InflatedV2Result {
        blob: hoard_deflate::pack_v2(&base_streams, &frame),
        hint_raw,
        hint_zlib,
    }))
}

/// The `size` raw bytes a `zstd-patch-inflated-v2` blob rebuilds from `base`.
pub(crate) fn apply_inflated_v2(base: &[u8], blob: &[u8], size: usize) -> Result<Vec<u8>> {
    let (streams, frame) = hoard_deflate::unpack(blob)?;
    let form_len = zstd::zstd_safe::get_frame_content_size(frame)
        .ok()
        .flatten()
        .filter(|n| *n <= hoard_deflate::max_form_len_v2(size as u64))
        .ok_or_else(|| anyhow::anyhow!("an inflated-v2 patch without a usable size"))?;
    let mut reference = Vec::new();
    hoard_deflate::reference_v2(
        base,
        &streams,
        hoard_deflate::MAX_INFLATED_V2,
        &mut reference,
    )?;
    rebuild(&reference, frame, form_len as usize, size)
}

/// Transcodes a JPEG into a bit-exact `lepton-jpeg` blob when it saves >= 5%.
pub(crate) fn make_lepton(raw: &[u8], sha: &str) -> Result<Option<Vec<u8>>> {
    if !hoard_deflate::is_jpeg_head(raw) {
        return Ok(None);
    }
    if hex::encode(Sha256::digest(raw)) != sha {
        return Ok(None);
    }
    hoard_deflate::encode_lepton_jpeg(raw)
}

/// Restores the exact original JPEG bytes from a `lepton-jpeg` blob.
pub(crate) fn apply_lepton(blob: &[u8], size: usize) -> Result<Vec<u8>> {
    let out = hoard_deflate::decode_lepton_jpeg(blob, size)?;
    ensure!(
        out.len() == size,
        "lepton rebuilt {} bytes, expected {size}",
        out.len()
    );
    Ok(out)
}

/// Restores the exact original bytes from a `hoard-v3` standalone blob.
pub(crate) fn apply_v3_standalone(blob: &[u8], size: usize) -> Result<Vec<u8>> {
    let out = hoard_deflate::v3::decode_v3_standalone(blob, size)?;
    ensure!(
        out.len() == size,
        "hoard-v3 rebuilt {} bytes, expected {size}",
        out.len()
    );
    Ok(out)
}

/// Applies a `hoard-patch-v3` blob against `base`, checking exact `size`.
pub(crate) fn apply_v3_patch(base: &[u8], blob: &[u8], size: usize) -> Result<Vec<u8>> {
    let out = hoard_deflate::v3::apply_v3_patch(base, blob, size)?;
    ensure!(
        out.len() == size,
        "hoard-patch-v3 rebuilt {} bytes, expected {size}",
        out.len()
    );
    Ok(out)
}

/// Selective hybrid delta encoder: tries fast `zstd --patch-from` first,
/// short-circuits below 10% of raw or 2 KiB, escalates borderline deltas
/// (10%..96%, <= 16 MiB) to zstd L9, and falls back to `WholeAdd` / 5-stream
/// `COPY/INSERT/ADD` only when still >= 10% (BG mode only).
pub(crate) fn encode_hybrid_delta(
    base_slice: &[u8],
    target_slice: &[u8],
    raw_len: usize,
    sk_hits: usize,
    allow_slow: bool,
    allow_whole_add: bool,
    max_window_log: u32,
) -> Option<(hoard_deflate::v3::DeltaCodec, Vec<u8>)> {
    use hoard_deflate::delta5;
    use hoard_deflate::v3::DeltaCodec;

    if base_slice.is_empty() || target_slice.is_empty() {
        return None;
    }
    let combined = base_slice.len().saturating_add(target_slice.len());
    let mut best: Option<(DeltaCodec, Vec<u8>)> = None;

    if combined <= MAX_ZSTD_PATCH_COMBINED {
        let z_level = if !allow_slow || combined > (16 << 20) {
            3
        } else if combined > (4 << 20) {
            4
        } else {
            5
        };
        if let Ok(zp) = make_with_level_window(base_slice, target_slice, z_level, max_window_log) {
            best = Some((DeltaCodec::ZstdPatch, zp));
        }
    }

    if !allow_slow || best.as_ref().is_some_and(|(_, b)| b.len() < 2048) {
        return best;
    }

    // Selective btlazy2 (L9) escalation on borderline deltas <= 16 MiB combined.
    let need_l9 = best.as_ref().is_none_or(|(_, b)| {
        b.len().saturating_mul(100) >= raw_len.saturating_mul(10)
            && b.len().saturating_mul(100) <= raw_len.saturating_mul(96)
    });
    if combined <= (16 << 20) && need_l9 {
        if let Ok(zp9) = make_with_level_window(base_slice, target_slice, 9, max_window_log) {
            if best.as_ref().is_none_or(|(_, b)| zp9.len() < b.len()) {
                best = Some((DeltaCodec::ZstdPatch, zp9));
            }
        }
    }

    // Selective WholeAdd for near-equal-size files with dense in-place edits.
    let small_sides = base_slice.len() <= (2 << 20) && target_slice.len() <= (2 << 20);
    let d5_min_pct = if small_sides { 4 } else { 10 };
    let still_worth_d5 = best.as_ref().is_none_or(|(_, b)| {
        b.len() >= 2048 && b.len().saturating_mul(100) >= raw_len.saturating_mul(d5_min_pct)
    });
    if !still_worth_d5 {
        return best;
    }

    let near_same_len = base_slice.len().abs_diff(target_slice.len()) <= 4096;
    if allow_whole_add && near_same_len && sk_hits <= 6 && target_slice.len() <= (64 << 20) {
        let d5_level = if target_slice.len() > (8 << 20) {
            3
        } else if target_slice.len() > (4 << 20) {
            5
        } else {
            7
        };
        if let Ok(Some(wa)) = delta5::try_whole_add_delta(base_slice, target_slice, d5_level) {
            if best.as_ref().is_none_or(|(_, b)| wa.len() < b.len()) {
                best = Some((DeltaCodec::Delta5, wa));
            }
        }
    }

    // Selective 5-stream anchor delta (down to 2% of raw for <= 8 MiB sides,
    // 10% for larger payloads, capped at 64 MiB/side).
    let still_big = best.as_ref().is_none_or(|(_, b)| {
        b.len() >= 2048 && b.len().saturating_mul(100) >= raw_len.saturating_mul(d5_min_pct)
    });
    if still_big && base_slice.len() <= (64 << 20) && target_slice.len() <= (64 << 20) {
        let d5_level = if target_slice.len() > (8 << 20) {
            3
        } else if target_slice.len() > (4 << 20) {
            5
        } else {
            6
        };
        if let Ok(d5) = delta5::encode_anchor_delta(base_slice, target_slice, d5_level) {
            if best.as_ref().is_none_or(|(_, b)| d5.len() < b.len()) {
                best = Some((DeltaCodec::Delta5, d5));
            }
        }
    }

    best
}

pub(crate) struct V3StandaloneResult {
    pub blob: Vec<u8>,
    pub hint_raw: DeflateHint,
    pub hint_zlib: DeflateHint,
    pub struct_bin_won: Option<hoard_deflate::struct_bin::StructBinParams>,
    pub tried_struct_bin: bool,
}

/// Attempts `hoard-v3` standalone encoding (`V3Container` or guarded
/// `StructBin`) when it beats plain zstd by at least 5% and verifies bit-exact.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_v3_standalone(
    raw: &[u8],
    sha: &str,
    zstd_level: i32,
    max_inflated: usize,
    max_window_log: u32,
    allow_sync_flush: bool,
    hint_raw: DeflateHint,
    hint_zlib: DeflateHint,
    struct_hint: Option<hoard_deflate::struct_bin::StructBinParams>,
    struct_in_cooldown: bool,
) -> Result<Option<V3StandaloneResult>> {
    use hoard_deflate::struct_bin::try_detect_struct_bin_guarded;
    use hoard_deflate::v3::{encode_v3_container_with_window, encode_v3_struct_bin_with_window};
    use hoard_deflate::v3_container::{
        may_be_v3_container, try_container_v3, DeflateHints, V3ContainerOpts,
    };

    if raw.len() < 1024 || raw.len() > (64 << 20) || hoard_deflate::is_jpeg_head(raw) {
        return Ok(None);
    }

    // Baseline comparison against plain zstd at the same level.
    let plain_cap =
        hoard_deflate::v3::zstd_compress_with_ldm_window(raw, zstd_level, true, max_window_log)
            .map(|z| z.len().min(raw.len()))
            .unwrap_or(raw.len());

    // 1. Try unified v3 container (PNG, ZIP, GZIP, deep zlib, Z_SYNC_FLUSH, VOX).
    if may_be_v3_container(&raw[..raw.len().min(4096)]) {
        let mut hints = DeflateHints::with_levels(hint_raw.map(|h| h.0), hint_zlib.map(|h| h.0));
        hints.begin_file();
        let opts = V3ContainerOpts {
            max_inflated,
            allow_preflate: true,
            allow_sync_flush,
            preflate_chain_len: 4096,
        };
        if let Some(c) = try_container_v3(raw, opts, &mut hints) {
            let hr = c.hint_raw.map(|lv| (lv, 8));
            let hz = c.hint_zlib.map(|lv| (lv, 8));
            let packed_res = encode_v3_container_with_window(&c.data, zstd_level, max_window_log);
            // Release the inflated container before allocating verification buffers.
            drop(c);
            if let Ok(packed) = packed_res {
                if packed.len().saturating_mul(100) < plain_cap.saturating_mul(95) {
                    let rebuilt = apply_v3_standalone(&packed, raw.len())?;
                    if hex::encode(Sha256::digest(&rebuilt)) == sha {
                        return Ok(Some(V3StandaloneResult {
                            blob: packed,
                            hint_raw: hr,
                            hint_zlib: hz,
                            struct_bin_won: None,
                            tried_struct_bin: false,
                        }));
                    }
                }
            }
        }
    }

    // 2. Try guarded & memory-cached StructBin when not in cooldown.
    if !struct_in_cooldown && raw.len() >= 4096 && raw.len() <= (32 << 20) {
        if let Some((params, xformed)) = try_detect_struct_bin_guarded(raw, struct_hint) {
            let packed_res =
                encode_v3_struct_bin_with_window(&xformed, params, zstd_level, max_window_log);
            drop(xformed);
            if let Ok(packed) = packed_res {
                if packed.len().saturating_mul(100) < plain_cap.saturating_mul(95) {
                    let rebuilt = apply_v3_standalone(&packed, raw.len())?;
                    if hex::encode(Sha256::digest(&rebuilt)) == sha {
                        return Ok(Some(V3StandaloneResult {
                            blob: packed,
                            hint_raw: None,
                            hint_zlib: None,
                            struct_bin_won: Some(params),
                            tried_struct_bin: true,
                        }));
                    }
                }
            }
        }
        return Ok(Some(V3StandaloneResult {
            blob: Vec::new(),
            hint_raw: None,
            hint_zlib: None,
            struct_bin_won: None,
            tried_struct_bin: true,
        }));
    }

    Ok(None)
}

pub(crate) struct V3PatchResult {
    pub blob: Vec<u8>,
    pub hint_raw: DeflateHint,
    pub hint_zlib: DeflateHint,
    pub used_container: bool,
}

/// Builds a `hoard-patch-v3` blob between `base` and `new`, verified bit-exact
/// against `sha`. Evaluates container-space delta, guarded `StructBin`-space
/// delta with anti-regression raw fallback, and raw-space hybrid delta.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_v3_patch(
    base: &[u8],
    new: &[u8],
    sha: &str,
    sk_hits: usize,
    allow_slow: bool,
    allow_sync_flush: bool,
    max_inflated: usize,
    max_window_log: u32,
    hint_raw: DeflateHint,
    hint_zlib: DeflateHint,
    struct_hint: Option<hoard_deflate::struct_bin::StructBinParams>,
) -> Result<Option<V3PatchResult>> {
    use hoard_deflate::struct_bin::apply_struct_bin;
    use hoard_deflate::v3::{pack_v3_patch, BaseRecipe, TargetTransform};
    use hoard_deflate::v3_container::{
        build_container_base_ref, may_be_v3_container, try_container_v3, DeflateHints,
        V3ContainerOpts,
    };

    let mut best: Option<(Vec<u8>, DeflateHint, DeflateHint, bool)> = None;

    // 1. Container-space delta (ZIP, GZIP, PNG, deep zlib, Z_SYNC_FLUSH, VOX).
    let maybe_cont = may_be_v3_container(&new[..new.len().min(4096)])
        && may_be_v3_container(&base[..base.len().min(4096)]);
    if maybe_cont {
        let mut hints = DeflateHints::with_levels(hint_raw.map(|h| h.0), hint_zlib.map(|h| h.0));
        hints.begin_file();
        let opts = V3ContainerOpts {
            max_inflated,
            allow_preflate: allow_slow,
            allow_sync_flush: allow_slow && allow_sync_flush,
            preflate_chain_len: 4096,
        };
        if let Some(c_new) = try_container_v3(new, opts, &mut hints) {
            if let Some((base_ref, base_recipe)) = build_container_base_ref(
                base,
                max_inflated,
                allow_slow && allow_sync_flush,
                c_new.used_png_planar,
            ) {
                let hr = c_new.hint_raw.map(|lv| (lv, 8));
                let hz = c_new.hint_zlib.map(|lv| (lv, 8));
                let c_len = c_new.data.len();
                let d_opt = encode_hybrid_delta(
                    &base_ref,
                    &c_new.data,
                    new.len(),
                    sk_hits,
                    allow_slow,
                    true,
                    max_window_log,
                );
                // Release the inflated target before allocating the verification output buffer.
                drop(c_new);
                if let Some((codec, dpayload)) = d_opt {
                    let packed = pack_v3_patch(
                        c_len,
                        TargetTransform::V3Container,
                        &BaseRecipe::Container(base_recipe),
                        codec,
                        &dpayload,
                    );
                    let rebuilt =
                        hoard_deflate::v3::apply_v3_patch_with_ref(&base_ref, &packed, new.len())?;
                    if rebuilt.len() == new.len() && hex::encode(Sha256::digest(&rebuilt)) == sha {
                        best = Some((packed, hr, hz, true));
                    }
                }
            }
        }
    }

    // 2. Guarded StructBin-space delta when format memory already verified a
    //    winning StructBin layout (only in BG mode, with anti-regression fallback).
    let skip_extra = best.as_ref().is_some_and(|(b, _, _, _)| {
        b.len().saturating_mul(100) < new.len().saturating_mul(2) || b.len() < 1024
    });
    if allow_slow && !skip_extra {
        if let Some(sp) = struct_hint {
            if base.len() <= (32 << 20) && new.len() <= (32 << 20) {
                let b_sb = apply_struct_bin(base, sp);
                let n_sb = apply_struct_bin(new, sp);
                let n_sb_len = n_sb.len();
                let d_opt = encode_hybrid_delta(
                    &b_sb,
                    &n_sb,
                    new.len(),
                    sk_hits,
                    true,
                    true,
                    max_window_log,
                );
                drop(n_sb);
                if let Some((codec, dpayload)) = d_opt {
                    let packed = pack_v3_patch(
                        n_sb_len,
                        TargetTransform::StructBin(sp),
                        &BaseRecipe::StructBin(sp),
                        codec,
                        &dpayload,
                    );
                    if best
                        .as_ref()
                        .is_none_or(|(b, _, _, _)| packed.len() < b.len())
                    {
                        let rebuilt =
                            hoard_deflate::v3::apply_v3_patch_with_ref(&b_sb, &packed, new.len())?;
                        if rebuilt.len() == new.len()
                            && hex::encode(Sha256::digest(&rebuilt)) == sha
                        {
                            best = Some((packed, None, None, false));
                        }
                    }
                }
            }
        }
    }

    // 3. Raw-space hybrid delta (also acts as the anti-regression fallback
    //    whenever a container or StructBin delta exceeds 2% of raw).
    let skip_raw = best.as_ref().is_some_and(|(b, _, _, is_cont)| {
        if *is_cont {
            b.len().saturating_mul(100) < new.len().saturating_mul(8) || b.len() < 2048
        } else {
            b.len().saturating_mul(100) < new.len().saturating_mul(2) || b.len() < 1024
        }
    });
    if !skip_raw {
        if let Some((codec, dpayload)) = encode_hybrid_delta(
            base,
            new,
            new.len(),
            sk_hits,
            allow_slow,
            true,
            max_window_log,
        ) {
            let packed = pack_v3_patch(
                new.len(),
                TargetTransform::None,
                &BaseRecipe::Raw,
                codec,
                &dpayload,
            );
            if best
                .as_ref()
                .is_none_or(|(b, _, _, _)| packed.len() < b.len())
            {
                let rebuilt = hoard_deflate::v3::apply_v3_patch_with_ref(base, &packed, new.len())?;
                if rebuilt.len() == new.len() && hex::encode(Sha256::digest(&rebuilt)) == sha {
                    best = Some((packed, None, None, false));
                }
            }
        }
    }

    let Some((blob, hr, hz, used_container)) = best else {
        return Ok(None);
    };
    Ok(Some(V3PatchResult {
        blob,
        hint_raw: hr,
        hint_zlib: hz,
        used_container,
    }))
}

fn rebuild(reference: &[u8], frame: &[u8], form_len: usize, size: usize) -> Result<Vec<u8>> {
    let form = apply(reference, frame, form_len)?;
    let mut out = Vec::with_capacity(size);
    hoard_deflate::deflate(&form, &mut out)?;
    ensure!(
        out.len() == size,
        "rebuilt {} bytes, expected {size}",
        out.len()
    );
    Ok(out)
}

/// What plain zstd would make of `new`, from its first 256 KiB.
pub(crate) fn plain_estimate(new: &[u8]) -> usize {
    let head = &new[..new.len().min(256 * 1024)];
    match zstd::bulk::compress(head, LEVEL) {
        Ok(z) if !head.is_empty() => {
            (new.len() as f64 * z.len() as f64 / head.len() as f64) as usize
        }
        _ => new.len(),
    }
}

/// Smallest window covering the base and the new file together.
#[cfg(test)]
fn window_log(n: usize) -> u32 {
    (usize::BITS - n.max(1 << 10).saturating_sub(1).leading_zeros()).clamp(10, 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoard_deflate::testing::{deflated, zip_of};
    use hoard_deflate::Wrap;

    fn sample(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed;
        (0..len)
            .map(|i| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                if i % 7 == 0 {
                    (x >> 16) as u8
                } else {
                    (i % 251) as u8
                }
            })
            .collect()
    }

    #[test]
    fn a_patch_round_trips_and_is_small() {
        let base = sample(3 << 20, 1);
        let mut new = base.clone();
        new[1_000_000..1_000_100].fill(0xee);
        new.extend_from_slice(&sample(4096, 2));
        let patch = make(&base, &new).unwrap();
        assert!(patch.len() * 50 < new.len(), "patch {} bytes", patch.len());
        assert_eq!(apply(&base, &patch, new.len()).unwrap(), new);
    }

    #[test]
    fn the_wrong_base_or_size_fails() {
        let base = sample(1 << 20, 1);
        let new = sample(1 << 20, 3);
        let patch = make(&base, &new).unwrap();
        assert!(apply(&base, &patch, new.len() + 1).is_err());
        let other = sample(1 << 20, 4);
        assert_ne!(apply(&other, &patch, new.len()).ok(), Some(new));
    }

    /// A zip as Stellaris writes one: one deflated entry, zlib level 6.
    fn zip_save(seed: u32) -> Vec<u8> {
        let body = deflated(&sample(2 << 20, seed), 6, 8, Wrap::Raw);
        zip_of(&[("gamestate", 8, body)])
    }

    #[test]
    fn an_inflated_patch_round_trips_and_is_small() {
        let base = zip_save(1);
        let mut gamestate = sample(2 << 20, 1);
        gamestate[700_000..700_100].fill(0xee);
        let new = zip_of(&[("gamestate", 8, deflated(&gamestate, 6, 8, Wrap::Raw))]);
        let sha = hex::encode(Sha256::digest(&new));
        let blob = make_inflated(&base, &new, &sha).unwrap().unwrap();
        let plain = make(&base, &new).unwrap();
        assert!(
            blob.len() * 10 < plain.len(),
            "{} vs {}",
            blob.len(),
            plain.len()
        );
        assert_eq!(apply_inflated(&base, &blob, new.len()).unwrap(), new);
        assert_ne!(
            apply_inflated(&zip_save(2), &blob, new.len()).ok(),
            Some(new)
        );
    }

    #[test]
    fn windows_cover_both_files() {
        assert_eq!(window_log(1), 10);
        assert_eq!(window_log(1 << 20), 20);
        assert_eq!(window_log((1 << 20) + 1), 21);
        assert_eq!(window_log(usize::MAX), 31);
    }

    #[test]
    fn inflated_v2_round_trips_gzip_and_embedded_zlib() {
        let base_payload = sample(512 * 1024, 11);
        let mut new_payload = base_payload.clone();
        new_payload[200_000..200_256].fill(0x5a);

        // GZIP container.
        let make_gz = |p: &[u8]| {
            let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
            out.extend_from_slice(&deflated(p, 6, 8, Wrap::Raw));
            out.extend_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd, 0x01, 0x02, 0x03, 0x04]);
            out
        };
        let gz1 = make_gz(&base_payload);
        let gz2 = make_gz(&new_payload);
        let sha_gz2 = hex::encode(Sha256::digest(&gz2));
        let res = make_inflated_v2(&gz1, &gz2, &sha_gz2, hoard_deflate::InflateOpts::default())
            .unwrap()
            .unwrap();
        assert!(
            res.blob.len() * 8 < gz2.len(),
            "gz patch {} vs {}",
            res.blob.len(),
            gz2.len()
        );
        assert_eq!(apply_inflated_v2(&gz1, &res.blob, gz2.len()).unwrap(), gz2);

        // Custom binary container with embedded zlib stream.
        let make_cust = |p: &[u8]| {
            let mut out = b"SAV2\x00\x00\x00\x10HDR_DATA".to_vec();
            out.extend_from_slice(&deflated(p, 1, 8, Wrap::Zlib));
            out.extend_from_slice(b"FOOTER!!");
            out
        };
        let c1 = make_cust(&base_payload);
        let c2 = make_cust(&new_payload);
        let sha_c2 = hex::encode(Sha256::digest(&c2));
        let res_c = make_inflated_v2(&c1, &c2, &sha_c2, hoard_deflate::InflateOpts::default())
            .unwrap()
            .unwrap();
        assert_eq!(res_c.hint_zlib, Some((1, 8)));
        assert!(res_c.blob.len() * 8 < c2.len());
        assert_eq!(apply_inflated_v2(&c1, &res_c.blob, c2.len()).unwrap(), c2);
    }

    #[test]
    fn lepton_round_trips_jpeg_bit_exact() {
        let jpg = include_bytes!("../tests/fixtures/sample.jpg");
        let sha = hex::encode(Sha256::digest(jpg));
        let lep = make_lepton(jpg, &sha)
            .unwrap()
            .expect("lepton should compress JPEG");
        assert!(
            lep.len() < jpg.len(),
            "lepton {} >= {}",
            lep.len(),
            jpg.len()
        );
        let decoded = apply_lepton(&lep, jpg.len()).unwrap();
        assert_eq!(decoded.as_slice(), jpg.as_slice());
    }
}
