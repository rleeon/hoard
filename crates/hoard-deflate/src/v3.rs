//! Self-describing `hoard-v3` standalone and `hoard-patch-v3` delta wire formats.
//!
//! `hoard-v3` (`HV3\x01`) wraps either a lossless v3 container (`V3Container`)
//! or a structured binary transform (`StructBin`) compressed with zstd.
//!
//! `hoard-patch-v3` (`HP3\x01`) wraps a delta (`ZstdPatch` or `Delta5`) between
//! a deterministic base reference (`Raw`, `StructBin`, or `BaseContainerRecipe`)
//! and a target representation (`None`, `V3Container`, or `StructBin`).

use anyhow::{bail, ensure, Result};

use crate::delta5;
use crate::struct_bin::{apply_struct_bin, invert_struct_bin, StructBinParams};
use crate::v3_container::{
    get_uvarint, invert_container_v3, put_uvarint, rebuild_container_base_ref, BaseContainerRecipe,
};

pub const ENCODING_V3: &str = "hoard-v3";
pub const ENCODING_PATCH_V3: &str = "hoard-patch-v3";

/// Upper bound for a single decoded v3 working buffer (matches HDF2).
pub const MAX_V3_DECODED: usize = crate::MAX_INFLATED_V2;

const MAGIC_STANDALONE: &[u8; 4] = b"HV3\x01";
const MAGIC_PATCH: &[u8; 4] = b"HP3\x01";

const STANDALONE_V3_CONTAINER: u8 = 1;
const STANDALONE_STRUCT_BIN: u8 = 2;

const TARGET_NONE: u8 = 0;
const TARGET_V3_CONTAINER: u8 = 1;
const TARGET_STRUCT_BIN: u8 = 2;

const BASE_RAW: u8 = 0;
const BASE_STRUCT_BIN: u8 = 1;
const BASE_CONTAINER: u8 = 2;

const CODEC_ZSTD_PATCH: u8 = 0;
const CODEC_DELTA5: u8 = 1;

// ---- shared zstd helpers (bomb-capped, LDM-aware)

fn zerr(code: usize) -> anyhow::Error {
    anyhow::anyhow!("zstd: {}", zstd::zstd_safe::get_error_name(code))
}

pub const DEFAULT_MAX_WINDOW_LOG: u32 = 27;

fn window_log(n: usize) -> u32 {
    (usize::BITS - n.max(1 << 10).saturating_sub(1).leading_zeros()).clamp(10, 31)
}

fn ldm_hash_log_for_window(max_wlog: u32) -> u32 {
    if max_wlog <= 25 {
        18
    } else if max_wlog == 26 {
        19
    } else {
        20
    }
}

pub fn zstd_compress_with_ldm(data: &[u8], level: i32, allow_ldm: bool) -> Result<Vec<u8>> {
    zstd_compress_with_ldm_window(data, level, allow_ldm, DEFAULT_MAX_WINDOW_LOG)
}

pub fn zstd_compress_with_ldm_window(
    data: &[u8],
    level: i32,
    allow_ldm: bool,
    max_wlog: u32,
) -> Result<Vec<u8>> {
    use zstd::zstd_safe::{compress_bound, CCtx, CParameter};
    let wcap = max_wlog.clamp(10, 27);
    let mut cctx = CCtx::create();
    cctx.set_parameter(CParameter::CompressionLevel(level))
        .map_err(zerr)?;
    if allow_ldm && data.len() >= 512 * 1024 {
        cctx.set_parameter(CParameter::EnableLongDistanceMatching(true))
            .map_err(zerr)?;
        cctx.set_parameter(CParameter::WindowLog(window_log(data.len()).min(wcap)))
            .map_err(zerr)?;
        cctx.set_parameter(CParameter::LdmHashLog(ldm_hash_log_for_window(wcap)))
            .map_err(zerr)?;
    }
    // Single-shot `compress2` avoids the streaming ring buffer inside `CCtx`;
    // only written output pages fault into RSS and `shrink_to_fit` releases the rest.
    let mut out = Vec::with_capacity(compress_bound(data.len()));
    cctx.compress2(&mut out, data).map_err(zerr)?;
    out.shrink_to_fit();
    Ok(out)
}

pub fn zstd_decompress_capped(src: &[u8], cap: usize) -> Result<Vec<u8>> {
    if let Ok(Some(fcs)) = zstd::zstd_safe::get_frame_content_size(src) {
        let fcs = usize::try_from(fcs).map_err(|_| anyhow::anyhow!("zstd frame size overflow"))?;
        ensure!(fcs <= cap, "zstd stream exceeds {cap}-byte cap");
        let mut dctx = zstd::zstd_safe::DCtx::create();
        dctx.set_parameter(zstd::zstd_safe::DParameter::WindowLogMax(31))
            .map_err(zerr)?;
        let mut out = vec![0u8; fcs];
        let n = dctx.decompress(&mut out[..], src).map_err(zerr)?;
        ensure!(n == fcs, "zstd decoded {n} bytes, expected {fcs}");
        return Ok(out);
    }
    use std::io::Read;
    let mut dec = zstd::stream::Decoder::new(src)?;
    dec.window_log_max(31)?;
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = dec.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ensure!(
            out.len().saturating_add(n) <= cap,
            "zstd stream exceeds {cap}-byte cap"
        );
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

pub fn zstd_patch_make(base: &[u8], new: &[u8], level: i32) -> Result<Vec<u8>> {
    zstd_patch_make_window(base, new, level, DEFAULT_MAX_WINDOW_LOG)
}

pub fn zstd_patch_make_window(
    base: &[u8],
    new: &[u8],
    level: i32,
    max_wlog: u32,
) -> Result<Vec<u8>> {
    use zstd::zstd_safe::{compress_bound, CCtx, CParameter};
    let wcap = max_wlog.clamp(10, 27);
    let mut cctx = CCtx::create();
    cctx.set_parameter(CParameter::CompressionLevel(level))
        .map_err(zerr)?;
    let combined = base.len().saturating_add(new.len());
    cctx.set_parameter(CParameter::WindowLog(window_log(combined).min(wcap)))
        .map_err(zerr)?;
    if combined >= 256 * 1024 {
        cctx.set_parameter(CParameter::EnableLongDistanceMatching(true))
            .map_err(zerr)?;
        cctx.set_parameter(CParameter::LdmHashLog(ldm_hash_log_for_window(wcap)))
            .map_err(zerr)?;
    }
    cctx.ref_prefix(base).map_err(zerr)?;
    let mut out = Vec::with_capacity(compress_bound(new.len()));
    cctx.compress2(&mut out, new).map_err(zerr)?;
    out.shrink_to_fit();
    Ok(out)
}

pub fn zstd_patch_apply(base: &[u8], patch: &[u8], target_len: usize) -> Result<Vec<u8>> {
    use zstd::zstd_safe::{DCtx, DParameter};
    let mut dctx = DCtx::create();
    dctx.set_parameter(DParameter::WindowLogMax(31))
        .map_err(zerr)?;
    dctx.ref_prefix(base).map_err(zerr)?;
    let mut out = vec![0u8; target_len];
    let n = dctx.decompress(&mut out[..], patch).map_err(zerr)?;
    ensure!(
        n == target_len,
        "patch rebuilt {n} bytes, expected {target_len}"
    );
    Ok(out)
}

// ---- standalone `hoard-v3` (`HV3\x01`)

pub fn encode_v3_container(container_bytes: &[u8], zstd_level: i32) -> Result<Vec<u8>> {
    encode_v3_container_with_window(container_bytes, zstd_level, DEFAULT_MAX_WINDOW_LOG)
}

pub fn encode_v3_container_with_window(
    container_bytes: &[u8],
    zstd_level: i32,
    max_wlog: u32,
) -> Result<Vec<u8>> {
    let comp = zstd_compress_with_ldm_window(container_bytes, zstd_level, true, max_wlog)?;
    let mut out = Vec::with_capacity(5 + comp.len());
    out.extend_from_slice(MAGIC_STANDALONE);
    out.push(STANDALONE_V3_CONTAINER);
    out.extend_from_slice(&comp);
    Ok(out)
}

pub fn encode_v3_struct_bin(
    transformed_bytes: &[u8],
    params: StructBinParams,
    zstd_level: i32,
) -> Result<Vec<u8>> {
    encode_v3_struct_bin_with_window(
        transformed_bytes,
        params,
        zstd_level,
        DEFAULT_MAX_WINDOW_LOG,
    )
}

pub fn encode_v3_struct_bin_with_window(
    transformed_bytes: &[u8],
    params: StructBinParams,
    zstd_level: i32,
    max_wlog: u32,
) -> Result<Vec<u8>> {
    params.validate()?;
    let comp = zstd_compress_with_ldm_window(transformed_bytes, zstd_level, true, max_wlog)?;
    let mut out = Vec::with_capacity(16 + comp.len());
    out.extend_from_slice(MAGIC_STANDALONE);
    out.push(STANDALONE_STRUCT_BIN);
    out.push(params.mode);
    out.push(params.stride);
    out.push(params.phase);
    put_uvarint(&mut out, transformed_bytes.len() as u64);
    out.extend_from_slice(&comp);
    Ok(out)
}

/// Decodes a `hoard-v3` standalone blob back to the exact original raw bytes.
pub fn decode_v3_standalone(blob: &[u8], max_raw_bytes: usize) -> Result<Vec<u8>> {
    ensure!(
        blob.len() >= 5 && &blob[..4] == MAGIC_STANDALONE,
        "not a hoard-v3 blob"
    );
    let kind = blob[4];
    let cap = max_raw_bytes.min(MAX_V3_DECODED);
    match kind {
        STANDALONE_V3_CONTAINER => {
            let container_cap =
                crate::max_form_len_v2(max_raw_bytes as u64).min(MAX_V3_DECODED as u64) as usize;
            let container = zstd_decompress_capped(&blob[5..], container_cap)?;
            invert_container_v3(&container, max_raw_bytes)
        }
        STANDALONE_STRUCT_BIN => {
            ensure!(blob.len() >= 9, "truncated hoard-v3 struct-bin header");
            let params = StructBinParams {
                mode: blob[5],
                stride: blob[6],
                phase: blob[7],
            };
            params.validate()?;
            let mut pos = 8usize;
            let raw_len = get_uvarint(blob, &mut pos)? as usize;
            ensure!(
                raw_len <= cap,
                "hoard-v3 struct-bin size {raw_len} exceeds cap {cap}"
            );
            let transformed = zstd_decompress_capped(&blob[pos..], raw_len)?;
            ensure!(
                transformed.len() == raw_len,
                "hoard-v3 struct-bin decoded {} bytes, expected {raw_len}",
                transformed.len()
            );
            invert_struct_bin(&transformed, params)
        }
        other => bail!("unknown hoard-v3 standalone kind {other}"),
    }
}

// ---- delta `hoard-patch-v3` (`HP3\x01`)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetTransform {
    None,
    V3Container,
    StructBin(StructBinParams),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseRecipe {
    Raw,
    StructBin(StructBinParams),
    Container(BaseContainerRecipe),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaCodec {
    ZstdPatch,
    Delta5,
}

pub fn pack_v3_patch(
    target_len: usize,
    target_transform: TargetTransform,
    base_recipe: &BaseRecipe,
    codec: DeltaCodec,
    delta_payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(32 + delta_payload.len());
    out.extend_from_slice(MAGIC_PATCH);
    put_uvarint(&mut out, target_len as u64);
    match target_transform {
        TargetTransform::None => out.push(TARGET_NONE),
        TargetTransform::V3Container => out.push(TARGET_V3_CONTAINER),
        TargetTransform::StructBin(p) => {
            out.push(TARGET_STRUCT_BIN);
            out.push(p.mode);
            out.push(p.stride);
            out.push(p.phase);
        }
    }
    match base_recipe {
        BaseRecipe::Raw => out.push(BASE_RAW),
        BaseRecipe::StructBin(p) => {
            out.push(BASE_STRUCT_BIN);
            out.push(p.mode);
            out.push(p.stride);
            out.push(p.phase);
        }
        BaseRecipe::Container(recipe) => {
            out.push(BASE_CONTAINER);
            recipe.encode(&mut out);
        }
    }
    match codec {
        DeltaCodec::ZstdPatch => out.push(CODEC_ZSTD_PATCH),
        DeltaCodec::Delta5 => out.push(CODEC_DELTA5),
    }
    out.extend_from_slice(delta_payload);
    out
}

/// Applies a `hoard-patch-v3` blob to `base_raw`, capping output to `max_raw_bytes`.
pub fn apply_v3_patch(base_raw: &[u8], patch_blob: &[u8], max_raw_bytes: usize) -> Result<Vec<u8>> {
    apply_v3_patch_inner(Some(base_raw), None, patch_blob, max_raw_bytes)
}

/// Applies a `hoard-patch-v3` blob using an already-materialized `base_ref`
/// buffer (still validating the full wire header and recipe), avoiding a
/// redundant base inflation and peak RSS doubling during pack verification.
pub fn apply_v3_patch_with_ref(
    base_ref: &[u8],
    patch_blob: &[u8],
    max_raw_bytes: usize,
) -> Result<Vec<u8>> {
    apply_v3_patch_inner(None, Some(base_ref), patch_blob, max_raw_bytes)
}

fn apply_v3_patch_inner(
    base_raw: Option<&[u8]>,
    prebuilt_ref: Option<&[u8]>,
    patch_blob: &[u8],
    max_raw_bytes: usize,
) -> Result<Vec<u8>> {
    ensure!(
        patch_blob.len() >= 8 && &patch_blob[..4] == MAGIC_PATCH,
        "not a hoard-patch-v3 blob"
    );
    let mut pos = 4usize;
    let target_len = get_uvarint(patch_blob, &mut pos)? as usize;

    ensure!(pos < patch_blob.len(), "truncated target transform");
    let target_transform = match patch_blob[pos] {
        TARGET_NONE => {
            pos += 1;
            TargetTransform::None
        }
        TARGET_V3_CONTAINER => {
            pos += 1;
            TargetTransform::V3Container
        }
        TARGET_STRUCT_BIN => {
            ensure!(
                pos + 4 <= patch_blob.len(),
                "truncated struct-bin target params"
            );
            let p = StructBinParams {
                mode: patch_blob[pos + 1],
                stride: patch_blob[pos + 2],
                phase: patch_blob[pos + 3],
            };
            p.validate()?;
            pos += 4;
            TargetTransform::StructBin(p)
        }
        other => bail!("unknown v3 target transform {other}"),
    };

    let target_cap = match target_transform {
        TargetTransform::V3Container => {
            crate::max_form_len_v2(max_raw_bytes as u64).min(MAX_V3_DECODED as u64) as usize
        }
        TargetTransform::None | TargetTransform::StructBin(_) => max_raw_bytes,
    };
    ensure!(
        target_len <= target_cap,
        "v3 patch target len {target_len} exceeds cap {target_cap}"
    );

    ensure!(pos < patch_blob.len(), "truncated base recipe");
    let base_tag = patch_blob[pos];
    pos += 1;
    let base_buf: Option<Vec<u8>> = match base_tag {
        BASE_RAW => None,
        BASE_STRUCT_BIN => {
            ensure!(
                pos + 3 <= patch_blob.len(),
                "truncated struct-bin base params"
            );
            let p = StructBinParams {
                mode: patch_blob[pos],
                stride: patch_blob[pos + 1],
                phase: patch_blob[pos + 2],
            };
            p.validate()?;
            pos += 3;
            if prebuilt_ref.is_some() {
                None
            } else {
                Some(apply_struct_bin(base_raw.unwrap_or(&[]), p))
            }
        }
        BASE_CONTAINER => {
            let recipe = BaseContainerRecipe::decode(patch_blob, &mut pos)?;
            if prebuilt_ref.is_some() {
                None
            } else {
                let raw = base_raw.unwrap_or(&[]);
                let ref_cap =
                    crate::max_form_len_v2(raw.len() as u64).min(MAX_V3_DECODED as u64) as usize;
                Some(rebuild_container_base_ref(raw, &recipe, ref_cap)?)
            }
        }
        other => bail!("unknown v3 base recipe {other}"),
    };
    let base_ref: &[u8] = prebuilt_ref
        .or(base_buf.as_deref())
        .or(base_raw)
        .unwrap_or(&[]);

    ensure!(pos < patch_blob.len(), "truncated delta codec");
    let codec = match patch_blob[pos] {
        CODEC_ZSTD_PATCH => DeltaCodec::ZstdPatch,
        CODEC_DELTA5 => DeltaCodec::Delta5,
        other => bail!("unknown v3 delta codec {other}"),
    };
    pos += 1;
    let delta_payload = &patch_blob[pos..];

    let transformed_target = match codec {
        DeltaCodec::ZstdPatch => zstd_patch_apply(base_ref, delta_payload, target_len)?,
        DeltaCodec::Delta5 => {
            let out = delta5::decode_delta5(delta_payload, base_ref, target_cap)?;
            ensure!(
                out.len() == target_len,
                "delta5 len {} != header {target_len}",
                out.len()
            );
            out
        }
    };
    drop(base_buf);

    let raw = match target_transform {
        TargetTransform::None => transformed_target,
        TargetTransform::V3Container => invert_container_v3(&transformed_target, max_raw_bytes)?,
        TargetTransform::StructBin(p) => invert_struct_bin(&transformed_target, p)?,
    };
    ensure!(
        raw.len() <= max_raw_bytes,
        "v3 patch rebuilt {} bytes, past cap {max_raw_bytes}",
        raw.len()
    );
    Ok(raw)
}
