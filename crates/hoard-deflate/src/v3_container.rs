//! Unified lossless v3 container transform for ZIP, GZIP, PNG, deep embedded
//! zlib, `Z_SYNC_FLUSH` streams, and VOX `TDCZ` chunks.
//!
//! Splits a file into concatenated uncompressed payloads followed by a compact
//! reconstruction footer. Standalone compression feeds the transformed bytes
//! into zstd; patches build a deterministic base reference via RFC 1951 inflate
//! alone (no `preflate` needed on the base during restore).

use anyhow::{bail, ensure, Result};
use preflate_rs::{preflate_whole_deflate_stream, recreate_whole_deflate_stream, PreflateConfig};

use crate::struct_bin::looks_text_like;
use crate::{zip, zlib};

const RECON_TAG_LIBZ: u8 = 1;
const RECON_TAG_PREFLATE: u8 = 2;

const STREAM_RAW_DEFLATE: u8 = 0;
const STREAM_PNG_FILTERED: u8 = 1;
const STREAM_PNG_PLANAR: u8 = 2;
const STREAM_ZLIB_SYNC_FLUSH: u8 = 3;

const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";

// ---- varint helpers

pub(crate) fn put_uvarint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub(crate) fn get_uvarint(data: &[u8], pos: &mut usize) -> Result<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    loop {
        ensure!(*pos < data.len(), "truncated uvarint");
        let b = data[*pos];
        *pos += 1;
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
        ensure!(shift < 64, "uvarint overflow");
    }
}

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    put_uvarint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn get_bytes<'a>(data: &'a [u8], pos: &mut usize) -> Result<&'a [u8]> {
    let n = get_uvarint(data, pos)? as usize;
    let end = pos
        .checked_add(n)
        .ok_or_else(|| anyhow::anyhow!("bytes len overflow"))?;
    ensure!(end <= data.len(), "truncated bytes");
    let slice = &data[*pos..end];
    *pos = end;
    Ok(slice)
}

#[inline]
pub(crate) fn valid_zlib_header(b0: u8, b1: u8) -> bool {
    (b0 & 0x0f) == 8
        && (b0 >> 4) <= 7
        && (b1 & 0x20) == 0
        && (((b0 as u16) << 8) | (b1 as u16)).is_multiple_of(31)
}

pub(crate) fn parse_gzip_header_len(data: &[u8]) -> Option<usize> {
    if data.len() < 18 || data[0] != 0x1f || data[1] != 0x8b || data[2] != 0x08 {
        return None;
    }
    let flg = data[3];
    if (flg & 0xe0) != 0 {
        return None;
    }
    let mut pos = 10usize;
    if (flg & 0x04) != 0 {
        if pos + 2 > data.len() {
            return None;
        }
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos = pos.checked_add(2 + xlen)?;
    }
    if (flg & 0x08) != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x10) != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x02) != 0 {
        pos += 2;
    }
    if pos + 8 > data.len() {
        return None;
    }
    Some(pos)
}

fn sorted_zip_entries(d: &[u8]) -> Vec<(usize, usize, u16, u16)> {
    let mut out: Vec<(usize, usize, u16, u16)> = zip::entries_v2(d)
        .into_iter()
        .filter_map(|(s, l, m, gp)| {
            let s = usize::try_from(s).ok()?;
            let l = usize::try_from(l).ok()?;
            (s.checked_add(l)? <= d.len()).then_some((s, l, m as u16, gp))
        })
        .collect();
    out.sort_by_key(|e| e.0);
    let mut end = 0usize;
    out.retain(|&(s, l, _, _)| {
        let ok = s >= end;
        if ok {
            end = s + l;
        }
        ok
    });
    out
}

fn probe_embedded_zlib_at(
    data: &[u8],
    pos: usize,
    max_plain: usize,
) -> Option<(usize, usize, Vec<u8>)> {
    if pos + 10 >= data.len() {
        return None;
    }
    if (data[pos + 2] & 0x06) == 0x06 {
        return None;
    }
    let (used, plain) = zlib::inflate_raw_vec(&data[pos + 2..], max_plain)?;
    if used < 24 || plain.len() < 64 || pos + 2 + used + 4 > data.len() {
        return None;
    }
    let exp = u32::from_be_bytes(data[pos + 2 + used..pos + 2 + used + 4].try_into().ok()?);
    if zlib::adler32(&plain) != exp {
        return None;
    }
    Some((pos + 2, pos + 2 + used, plain))
}

// ---- libz-first + preflate fallback hints

#[derive(Default, Clone, Copy, Debug)]
pub struct DeflateHints {
    pub raw_level: Option<u8>,
    pub zlib_level: Option<u8>,
    raw_fails: u8,
    zlib_fails: u8,
    raw_dead: bool,
    zlib_dead: bool,
}

impl DeflateHints {
    pub fn with_levels(raw_level: Option<u8>, zlib_level: Option<u8>) -> Self {
        Self {
            raw_level,
            zlib_level,
            ..Default::default()
        }
    }

    pub fn begin_file(&mut self) {
        self.raw_fails = 0;
        self.zlib_fails = 0;
        self.raw_dead = false;
        self.zlib_dead = false;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct V3ContainerOpts {
    pub max_inflated: usize,
    pub allow_preflate: bool,
    pub allow_sync_flush: bool,
    pub preflate_chain_len: u32,
}

impl Default for V3ContainerOpts {
    fn default() -> Self {
        Self {
            max_inflated: crate::MAX_INFLATED_V2,
            allow_preflate: true,
            allow_sync_flush: true,
            preflate_chain_len: 4096,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn unwrap_deflate_exact(
    comp_exact: &[u8],
    pre_inflated: Option<Vec<u8>>,
    plain_limit: usize,
    is_zlib_inner: bool,
    zlib_flg: Option<u8>,
    zip_gp_flags: Option<u16>,
    opts: V3ContainerOpts,
    hints: &mut DeflateHints,
) -> Option<(Vec<u8>, Vec<u8>)> {
    if comp_exact.len() < 16 || plain_limit < 16 {
        return None;
    }
    let libz_dead = if is_zlib_inner {
        hints.zlib_dead
    } else {
        hints.raw_dead
    };

    let mut plain_opt = pre_inflated;
    if !libz_dead {
        if plain_opt.is_none() {
            let (used, p) = zlib::inflate_raw_vec(comp_exact, plain_limit)?;
            if used != comp_exact.len() {
                return None;
            }
            plain_opt = Some(p);
        }
        if let Some(ref plain) = plain_opt {
            let cached = if is_zlib_inner {
                hints.zlib_level
            } else {
                hints.raw_level
            };
            let mut order = [0u8; 7];
            let mut n_ord = 0usize;
            let mut push_lv = |lv: u8| {
                if !order[..n_ord].contains(&lv) && n_ord < order.len() {
                    order[n_ord] = lv;
                    n_ord += 1;
                }
            };
            if let Some(flg) = zlib_flg {
                let f_cands: &[u8] = match (flg >> 6) & 3 {
                    0 => &[1],
                    1 => &[4, 5, 3, 2],
                    2 => &[6],
                    _ => &[9, 8, 7],
                };
                if let Some(lv) = cached {
                    if f_cands.contains(&lv) {
                        push_lv(lv);
                    }
                }
                for &lv in f_cands {
                    push_lv(lv);
                }
            } else {
                if let Some(lv) = cached {
                    push_lv(lv);
                }
                let cands: &[u8] = match zip_gp_flags.map(|g| (g >> 1) & 3) {
                    Some(1) => &[9, 8, 7, 6],
                    Some(2) => &[4, 3, 2, 1],
                    Some(3) => &[1, 2, 3],
                    _ => &[6, 1, 9, 5, 4],
                };
                for &lv in cands {
                    push_lv(lv);
                }
            }
            let max_tries = if cached.is_some() {
                2.min(n_ord)
            } else {
                n_ord
            };
            for &lv in order.iter().take(max_tries) {
                if !opts.allow_preflate && lv >= 7 {
                    continue;
                }
                if zlib::deflate_raw_matches_exact(plain, comp_exact, lv) {
                    if is_zlib_inner {
                        hints.zlib_level = Some(lv);
                        hints.zlib_fails = 0;
                    } else {
                        hints.raw_level = Some(lv);
                        hints.raw_fails = 0;
                    }
                    return Some((plain_opt.unwrap(), vec![RECON_TAG_LIBZ, lv]));
                }
            }
            if is_zlib_inner {
                hints.zlib_fails = hints.zlib_fails.saturating_add(1);
                if hints.zlib_fails >= if cached.is_none() { 2 } else { 4 } {
                    hints.zlib_dead = true;
                }
            } else {
                hints.raw_fails = hints.raw_fails.saturating_add(1);
                if hints.raw_fails >= if cached.is_none() { 2 } else { 4 } {
                    hints.raw_dead = true;
                }
            }
        }
    }

    if !opts.allow_preflate || comp_exact.len() < 32 {
        return None;
    }
    let cfg = PreflateConfig {
        max_chain_length: opts.preflate_chain_len,
        plain_text_limit: plain_limit,
        verify_compression: true,
    };
    let (res, plain) = preflate_whole_deflate_stream(comp_exact, &cfg).ok()?;
    let pt = plain.text();
    if res.compressed_size != comp_exact.len()
        || pt.len() < 32
        || res.corrections.len() * 100 >= comp_exact.len() * 45
    {
        return None;
    }
    let mut recon = Vec::with_capacity(1 + res.corrections.len());
    recon.push(RECON_TAG_PREFLATE);
    recon.extend_from_slice(&res.corrections);
    Some((pt.to_vec(), recon))
}

fn rebuild_deflate_exact(plain: &[u8], recon: &[u8]) -> Result<Vec<u8>> {
    ensure!(!recon.is_empty(), "empty deflate recon");
    match recon[0] {
        RECON_TAG_LIBZ => {
            ensure!(recon.len() >= 2, "short libz recon");
            zlib::deflate_raw_to_vec(plain, recon[1])
        }
        RECON_TAG_PREFLATE => recreate_whole_deflate_stream(plain, &recon[1..])
            .map_err(|e| anyhow::anyhow!("preflate recreate failed: {e:?}")),
        t => bail!("unknown deflate recon tag {t}"),
    }
}

// ---- PNG reversible unfilter + color decorrelation + planar + Paeth

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

fn png_unfilter(
    filtered: &[u8],
    width: usize,
    height: usize,
    bpp: usize,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let stride = width.checked_mul(bpp)?;
    let row_bytes = stride.checked_add(1)?;
    if filtered.len() != height.checked_mul(row_bytes)? {
        return None;
    }
    let mut raw = vec![0u8; height * stride];
    let mut filters = Vec::with_capacity(height);
    for y in 0..height {
        let frow = &filtered[y * row_bytes..(y + 1) * row_bytes];
        let f = frow[0];
        if f > 4 {
            return None;
        }
        filters.push(f);
        let src = &frow[1..];
        let (prev_slice, cur_slice) = raw.split_at_mut(y * stride);
        let dst = &mut cur_slice[..stride];
        let up: &[u8] = if y == 0 {
            &[]
        } else {
            &prev_slice[(y - 1) * stride..]
        };
        match f {
            0 => dst.copy_from_slice(src),
            1 => {
                for x in 0..stride {
                    let a = if x >= bpp { dst[x - bpp] } else { 0 };
                    dst[x] = src[x].wrapping_add(a);
                }
            }
            2 => {
                for x in 0..stride {
                    let b = if y > 0 { up[x] } else { 0 };
                    dst[x] = src[x].wrapping_add(b);
                }
            }
            3 => {
                for x in 0..stride {
                    let a = if x >= bpp { dst[x - bpp] } else { 0 };
                    let b = if y > 0 { up[x] } else { 0 };
                    let avg = ((a as u16 + b as u16) >> 1) as u8;
                    dst[x] = src[x].wrapping_add(avg);
                }
            }
            4 => {
                for x in 0..stride {
                    let a = if x >= bpp { dst[x - bpp] } else { 0 };
                    let b = if y > 0 { up[x] } else { 0 };
                    let c = if y > 0 && x >= bpp { up[x - bpp] } else { 0 };
                    dst[x] = src[x].wrapping_add(paeth(a, b, c));
                }
            }
            _ => unreachable!(),
        }
    }
    Some((raw, filters))
}

fn png_refilter(
    raw: &[u8],
    filters: &[u8],
    width: usize,
    height: usize,
    bpp: usize,
) -> Result<Vec<u8>> {
    let stride = width
        .checked_mul(bpp)
        .ok_or_else(|| anyhow::anyhow!("png stride overflow"))?;
    let expected = height
        .checked_mul(stride)
        .ok_or_else(|| anyhow::anyhow!("png size overflow"))?;
    ensure!(
        raw.len() == expected && filters.len() == height,
        "invalid png dimensions"
    );
    let row_bytes = stride + 1;
    let mut out = vec![0u8; height * row_bytes];
    for y in 0..height {
        let f = filters[y];
        let src = &raw[y * stride..(y + 1) * stride];
        let up = if y > 0 {
            &raw[(y - 1) * stride..y * stride]
        } else {
            &[][..]
        };
        let dst = &mut out[y * row_bytes..(y + 1) * row_bytes];
        dst[0] = f;
        let d = &mut dst[1..];
        match f {
            0 => d.copy_from_slice(src),
            1 => {
                for x in 0..stride {
                    let a = if x >= bpp { src[x - bpp] } else { 0 };
                    d[x] = src[x].wrapping_sub(a);
                }
            }
            2 => {
                for x in 0..stride {
                    let b = if y > 0 { up[x] } else { 0 };
                    d[x] = src[x].wrapping_sub(b);
                }
            }
            3 => {
                for x in 0..stride {
                    let a = if x >= bpp { src[x - bpp] } else { 0 };
                    let b = if y > 0 { up[x] } else { 0 };
                    let avg = ((a as u16 + b as u16) >> 1) as u8;
                    d[x] = src[x].wrapping_sub(avg);
                }
            }
            4 => {
                for x in 0..stride {
                    let a = if x >= bpp { src[x - bpp] } else { 0 };
                    let b = if y > 0 { up[x] } else { 0 };
                    let c = if y > 0 && x >= bpp { up[x - bpp] } else { 0 };
                    d[x] = src[x].wrapping_sub(paeth(a, b, c));
                }
            }
            _ => bail!("invalid png filter {f}"),
        }
    }
    Ok(out)
}

fn color_decorr_planar_paeth_fwd(raw: &[u8], width: usize, height: usize, bpp: usize) -> Vec<u8> {
    let npix = width * height;
    let mut planes = vec![0u8; npix * bpp];
    if bpp == 3 || bpp == 4 {
        for i in 0..npix {
            let p = &raw[i * bpp..i * bpp + bpp];
            let g = p[1];
            planes[i] = g;
            planes[npix + i] = p[0].wrapping_sub(g);
            planes[2 * npix + i] = p[2].wrapping_sub(g);
            if bpp == 4 {
                planes[3 * npix + i] = p[3];
            }
        }
    } else {
        for c in 0..bpp {
            for i in 0..npix {
                planes[c * npix + i] = raw[i * bpp + c];
            }
        }
    }
    let mut out = vec![0u8; npix * bpp];
    for ch in 0..bpp {
        let src = &planes[ch * npix..(ch + 1) * npix];
        let dst = &mut out[ch * npix..(ch + 1) * npix];
        for y in 0..height {
            let row = y * width;
            for x in 0..width {
                let a = if x > 0 { src[row + x - 1] } else { 0 };
                let b = if y > 0 { src[row - width + x] } else { 0 };
                let c = if x > 0 && y > 0 {
                    src[row - width + x - 1]
                } else {
                    0
                };
                dst[row + x] = src[row + x].wrapping_sub(paeth(a, b, c));
            }
        }
    }
    out
}

fn color_decorr_planar_paeth_inv(
    enc: &[u8],
    width: usize,
    height: usize,
    bpp: usize,
) -> Result<Vec<u8>> {
    let npix = width
        .checked_mul(height)
        .ok_or_else(|| anyhow::anyhow!("png pixel count overflow"))?;
    let expected = npix
        .checked_mul(bpp)
        .ok_or_else(|| anyhow::anyhow!("png plane size overflow"))?;
    ensure!(enc.len() == expected, "invalid planar buffer len");
    let mut planes = vec![0u8; expected];
    for ch in 0..bpp {
        let src = &enc[ch * npix..(ch + 1) * npix];
        let dst = &mut planes[ch * npix..(ch + 1) * npix];
        for y in 0..height {
            let row = y * width;
            for x in 0..width {
                let a = if x > 0 { dst[row + x - 1] } else { 0 };
                let b = if y > 0 { dst[row - width + x] } else { 0 };
                let c = if x > 0 && y > 0 {
                    dst[row - width + x - 1]
                } else {
                    0
                };
                dst[row + x] = src[row + x].wrapping_add(paeth(a, b, c));
            }
        }
    }
    let mut raw = vec![0u8; expected];
    if bpp == 3 || bpp == 4 {
        for i in 0..npix {
            let g = planes[i];
            let p = &mut raw[i * bpp..i * bpp + bpp];
            p[1] = g;
            p[0] = planes[npix + i].wrapping_add(g);
            p[2] = planes[2 * npix + i].wrapping_add(g);
            if bpp == 4 {
                p[3] = planes[3 * npix + i];
            }
        }
    } else {
        for c in 0..bpp {
            for i in 0..npix {
                raw[i * bpp + c] = planes[c * npix + i];
            }
        }
    }
    Ok(raw)
}

// ---- PNG parsing helpers

struct ParsedPng {
    png_end: usize,
    width: usize,
    height: usize,
    bit_depth: u8,
    color_type: u8,
    interlace: u8,
    idat_ranges: Vec<(usize, usize)>,
    idat_total: usize,
}

fn parse_png_structure(data: &[u8], start: usize) -> Option<ParsedPng> {
    if start + 8 > data.len() || &data[start..start + 8] != PNG_SIG {
        return None;
    }
    let mut pos = start + 8;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut saw_ihdr = false;
    let mut idat_ranges: Vec<(usize, usize)> = Vec::new();
    let mut idat_total = 0usize;
    let mut end_pos = None;

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes(data[pos..pos + 4].try_into().ok()?) as usize;
        let ctype = &data[pos + 4..pos + 8];
        let d_start = pos + 8;
        let d_end = d_start.checked_add(len)?;
        let next = d_end.checked_add(4)?;
        if next > data.len() {
            return None;
        }
        if ctype == b"IHDR" && len == 13 {
            width = u32::from_be_bytes(data[d_start..d_start + 4].try_into().ok()?) as usize;
            height = u32::from_be_bytes(data[d_start + 4..d_start + 8].try_into().ok()?) as usize;
            bit_depth = data[d_start + 8];
            color_type = data[d_start + 9];
            interlace = data[d_start + 12];
            saw_ihdr = true;
        } else if ctype == b"IDAT" {
            idat_ranges.push((d_start, d_end));
            idat_total = idat_total.checked_add(len)?;
        } else if ctype == b"IEND" && len == 0 {
            end_pos = Some(next);
            break;
        }
        pos = next;
    }
    let png_end = end_pos?;
    if !saw_ihdr || idat_ranges.is_empty() || idat_total < 24 {
        return None;
    }
    Some(ParsedPng {
        png_end,
        width,
        height,
        bit_depth,
        color_type,
        interlace,
        idat_ranges,
        idat_total,
    })
}

fn png_bpp(color_type: u8) -> usize {
    match color_type {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 0,
    }
}

fn try_parse_png_v3(
    data: &[u8],
    start: usize,
    rem_budget: usize,
    opts: V3ContainerOpts,
    hints: &mut DeflateHints,
) -> Option<(usize, u8, Vec<u8>, Vec<u8>)> {
    let parsed = parse_png_structure(data, start)?;
    let mut idat = Vec::with_capacity(parsed.idat_total);
    for &(s, e) in &parsed.idat_ranges {
        idat.extend_from_slice(&data[s..e]);
    }
    if idat.len() < 10 || !valid_zlib_header(idat[0], idat[1]) {
        return None;
    }
    let deflate_body = &idat[2..idat.len() - 4];
    let expected_adler = u32::from_be_bytes(idat[idat.len() - 4..].try_into().ok()?);

    let (plain, recon) = unwrap_deflate_exact(
        deflate_body,
        None,
        rem_budget,
        true,
        Some(idat[1]),
        None,
        opts,
        hints,
    )?;
    if zlib::adler32(&plain) != expected_adler {
        return None;
    }

    let mut chunk_meta = Vec::with_capacity(parsed.idat_ranges.len() * 8 + 64);
    put_uvarint(&mut chunk_meta, parsed.idat_ranges.len() as u64);
    for &(s, e) in &parsed.idat_ranges {
        put_uvarint(&mut chunk_meta, (e - s) as u64);
    }
    chunk_meta.extend_from_slice(&idat[..2]);
    chunk_meta.extend_from_slice(&idat[idat.len() - 4..]);
    let mut cur = start;
    for &(s, e) in &parsed.idat_ranges {
        put_bytes(&mut chunk_meta, &data[cur..s]);
        cur = e;
    }
    put_bytes(&mut chunk_meta, &data[cur..parsed.png_end]);

    let bpp = png_bpp(parsed.color_type);
    let mut out_kind = STREAM_PNG_FILTERED;
    let mut out_payload = plain;
    if bpp > 0
        && parsed.bit_depth == 8
        && parsed.interlace == 0
        && parsed.width > 0
        && parsed.height > 0
    {
        if let Some((unfiltered, filters)) =
            png_unfilter(&out_payload, parsed.width, parsed.height, bpp)
        {
            if unfiltered.len() <= 32 * 1024 * 1024 {
                let planar =
                    color_decorr_planar_paeth_fwd(&unfiltered, parsed.width, parsed.height, bpp);
                let sample_ok = if out_payload.len() <= 1024 * 1024 {
                    let s1 = zstd::bulk::compress(&out_payload, 1)
                        .map(|v| v.len())
                        .unwrap_or(usize::MAX);
                    let s2 = zstd::bulk::compress(&planar, 1)
                        .map(|v| v.len())
                        .unwrap_or(usize::MAX);
                    s2 + filters.len() / 2 + 16 < s1
                } else {
                    let rows = (262_144 / (parsed.width * bpp)).max(4).min(parsed.height);
                    let flen = (rows * (parsed.width * bpp + 1)).min(out_payload.len());
                    let plen = (rows * parsed.width * bpp).min(planar.len());
                    let s1 = zstd::bulk::compress(&out_payload[..flen], 1)
                        .map(|v| v.len())
                        .unwrap_or(usize::MAX);
                    let s2 = zstd::bulk::compress(&planar[..plen], 1)
                        .map(|v| v.len())
                        .unwrap_or(usize::MAX);
                    s2 + 64 < s1
                };
                if sample_ok {
                    out_kind = STREAM_PNG_PLANAR;
                    out_payload = planar;
                    put_uvarint(&mut chunk_meta, parsed.width as u64);
                    put_uvarint(&mut chunk_meta, parsed.height as u64);
                    chunk_meta.push(bpp as u8);
                    put_bytes(&mut chunk_meta, &filters);
                }
            }
        }
    }
    put_bytes(&mut chunk_meta, &recon);
    Some((parsed.png_end, out_kind, out_payload, chunk_meta))
}

// ---- v3 container forward & inverse

struct V3StreamEntry {
    gap_start: usize,
    gap_end: usize,
    stream_kind: u8,
    payload_len: usize,
    recon: Vec<u8>,
}

pub struct V3ContainerOut {
    pub data: Vec<u8>,
    pub used_png_planar: bool,
    pub hint_raw: Option<u8>,
    pub hint_zlib: Option<u8>,
}

/// Fast header check for files that may hold v3 container streams (including
/// PNG, ZIP, GZIP, `Z_SYNC_FLUSH`, VOX, and embedded zlib/gzip).
pub fn may_be_v3_container(head: &[u8]) -> bool {
    if head.len() < 16 {
        return false;
    }
    if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || head.starts_with(&[0xff, 0xd8, 0xff])
        || head.starts_with(b"OggS")
    {
        return false;
    }
    if head.starts_with(PNG_SIG)
        || head.starts_with(b"PK\x03\x04")
        || head.starts_with(&[0x1f, 0x8b, 0x08])
        || head.starts_with(b"VOX ")
        || valid_zlib_header(head[0], head[1])
    {
        return true;
    }
    !looks_text_like(head)
}

/// Unwraps ZIP (including prefix/ZIP64), GZIP (whole + embedded), PNG
/// (whole + embedded), deep embedded Adler-32 zlib, `Z_SYNC_FLUSH` zlib, and
/// VOX `TDCZ` streams.
pub fn try_container_v3(
    data: &[u8],
    opts: V3ContainerOpts,
    hints: &mut DeflateHints,
) -> Option<V3ContainerOut> {
    if data.len() < 32
        || data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || data.starts_with(&[0xff, 0xd8, 0xff])
        || data.starts_with(b"OggS")
    {
        return None;
    }

    let mut entries: Vec<V3StreamEntry> = Vec::new();
    let mut payload = Vec::new();
    let mut last_end = 0usize;
    let ratio_cap = data.len().saturating_mul(16).max(64 << 20);
    let mut budget = opts.max_inflated.min(ratio_cap);
    let mut used_png_planar = false;

    // 1. Whole PNG fast path
    if data.starts_with(PNG_SIG) {
        if let Some((png_end, skind, pbytes, meta)) = try_parse_png_v3(data, 0, budget, opts, hints)
        {
            if skind == STREAM_PNG_PLANAR {
                used_png_planar = true;
            }
            let plen = pbytes.len();
            payload.extend_from_slice(&pbytes);
            entries.push(V3StreamEntry {
                gap_start: 0,
                gap_end: 0,
                stream_kind: skind,
                payload_len: plen,
                recon: meta,
            });
            last_end = png_end;
        }
    }

    // 2. ZIP / prefix-ZIP / ZIP64 fast path
    if entries.is_empty() {
        let zlist = sorted_zip_entries(data);
        if !zlist.is_empty() {
            for (start, len, method, gp) in zlist {
                if budget < 512 || start < last_end {
                    continue;
                }
                if method == 8 && len >= 32 {
                    if let Some((plain, recon)) = unwrap_deflate_exact(
                        &data[start..start + len],
                        None,
                        budget,
                        false,
                        None,
                        Some(gp),
                        opts,
                        hints,
                    ) {
                        budget = budget.saturating_sub(plain.len());
                        let plen = plain.len();
                        payload.extend_from_slice(&plain);
                        entries.push(V3StreamEntry {
                            gap_start: last_end,
                            gap_end: start,
                            stream_kind: STREAM_RAW_DEFLATE,
                            payload_len: plen,
                            recon,
                        });
                        last_end = start + len;
                    }
                } else if method == 0 && len >= 24 {
                    let slice = &data[start..start + len];
                    if slice.starts_with(PNG_SIG) {
                        if let Some((png_end, skind, pbytes, meta)) =
                            try_parse_png_v3(data, start, budget, opts, hints)
                        {
                            if skind == STREAM_PNG_PLANAR {
                                used_png_planar = true;
                            }
                            budget = budget.saturating_sub(pbytes.len());
                            let plen = pbytes.len();
                            payload.extend_from_slice(&pbytes);
                            entries.push(V3StreamEntry {
                                gap_start: last_end,
                                gap_end: start,
                                stream_kind: skind,
                                payload_len: plen,
                                recon: meta,
                            });
                            last_end = png_end;
                        }
                    } else if valid_zlib_header(slice[0], slice[1]) {
                        let inner = &data[start + 2..start + len - 4];
                        let exp = u32::from_be_bytes(
                            data[start + len - 4..start + len].try_into().unwrap(),
                        );
                        if let Some((plain, recon)) = unwrap_deflate_exact(
                            inner,
                            None,
                            budget,
                            true,
                            Some(slice[1]),
                            None,
                            opts,
                            hints,
                        ) {
                            if zlib::adler32(&plain) == exp {
                                budget = budget.saturating_sub(plain.len());
                                let plen = plain.len();
                                payload.extend_from_slice(&plain);
                                entries.push(V3StreamEntry {
                                    gap_start: last_end,
                                    gap_end: start + 2,
                                    stream_kind: STREAM_RAW_DEFLATE,
                                    payload_len: plen,
                                    recon,
                                });
                                last_end = start + len - 4;
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Whole GZIP fast path
    if entries.is_empty() {
        if let Some(hlen) = parse_gzip_header_len(data) {
            let end = data.len() - 8;
            if end.saturating_sub(hlen) >= 16 {
                if let Some((plain, recon)) = unwrap_deflate_exact(
                    &data[hlen..end],
                    None,
                    budget,
                    false,
                    None,
                    None,
                    opts,
                    hints,
                ) {
                    let exp_crc = u32::from_le_bytes(data[end..end + 4].try_into().unwrap());
                    let exp_isize = u32::from_le_bytes(data[end + 4..end + 8].try_into().unwrap());
                    if zlib::crc32(&plain) == exp_crc && (plain.len() as u32) == exp_isize {
                        let plen = plain.len();
                        payload.extend_from_slice(&plain);
                        entries.push(V3StreamEntry {
                            gap_start: 0,
                            gap_end: hlen,
                            stream_kind: STREAM_RAW_DEFLATE,
                            payload_len: plen,
                            recon,
                        });
                        last_end = end;
                    }
                }
            }
        }
    }

    // 3b. Whole Z_SYNC_FLUSH zlib stream (78 xx ... 00 00 ff ff without Z_FINISH
    // or Adler-32 trailer). Appending a final empty block [0x03, 0x00] makes it a
    // valid RFC 1951 stream that preflate reconstructs bit-for-bit.
    if entries.is_empty()
        && opts.allow_preflate
        && opts.allow_sync_flush
        && data.len() >= 1024
        && data[0] == 0x78
        && matches!(data[1], 0x01 | 0x5e | 0x9c | 0xda)
        && data.ends_with(&[0x00, 0x00, 0xff, 0xff])
    {
        let mut aug = Vec::with_capacity(data.len());
        aug.extend_from_slice(&data[2..]);
        aug.extend_from_slice(&[0x03, 0x00]);
        let cfg = PreflateConfig {
            max_chain_length: opts.preflate_chain_len,
            plain_text_limit: budget,
            verify_compression: true,
        };
        let pref_res = preflate_whole_deflate_stream(&aug, &cfg);
        let aug_len = aug.len();
        drop(aug);
        if let Ok((res, plain)) = pref_res {
            let pt = plain.text();
            if res.compressed_size == aug_len
                && pt.len() >= 512
                && res.corrections.len() * 100 < data.len() * 45
            {
                let mut recon = Vec::with_capacity(1 + res.corrections.len());
                recon.push(RECON_TAG_PREFLATE);
                recon.extend_from_slice(&res.corrections);
                let plen = pt.len();
                payload.extend_from_slice(pt);
                entries.push(V3StreamEntry {
                    gap_start: 0,
                    gap_end: 2,
                    stream_kind: STREAM_ZLIB_SYNC_FLUSH,
                    payload_len: plen,
                    recon,
                });
                last_end = data.len();
            }
        }
    }

    // 3c. Whole headerless raw RFC 1951 deflate stream (exact EOF with 0 trailing bytes).
    if entries.is_empty() && data.len() >= 128 && !looks_text_like(data) && (data[0] & 0x06) != 0x06
    {
        if let Some((used, pre_plain)) = zlib::inflate_raw_vec(data, budget) {
            if used == data.len() && pre_plain.len() >= 256 {
                if let Some((plain, recon)) = unwrap_deflate_exact(
                    data,
                    Some(pre_plain),
                    budget,
                    false,
                    None,
                    None,
                    opts,
                    hints,
                ) {
                    let plen = plain.len();
                    payload.extend_from_slice(&plain);
                    entries.push(V3StreamEntry {
                        gap_start: 0,
                        gap_end: 0,
                        stream_kind: STREAM_RAW_DEFLATE,
                        payload_len: plen,
                        recon,
                    });
                    last_end = data.len();
                }
            }
        }
    }

    // 4. Deep scan for embedded PNG, GZIP, Adler-32 zlib, and VOX TDCZ chunks.
    if entries.is_empty() && !looks_text_like(data) {
        let is_vox = data.starts_with(b"VOX ");
        let mut pos = 0usize;
        let mut z_misses = 0usize;
        let mut z_scan_dead = false;
        let first_z_limit = data.len().saturating_sub(16).min(3 * 1024 * 1024);
        while pos + 16 < data.len() && budget >= 512 {
            let b0 = data[pos];
            if b0 == 0x89 && pos + 8 <= data.len() && &data[pos..pos + 8] == PNG_SIG {
                if let Some((png_end, skind, pbytes, meta)) =
                    try_parse_png_v3(data, pos, budget, opts, hints)
                {
                    if skind == STREAM_PNG_PLANAR {
                        used_png_planar = true;
                    }
                    budget = budget.saturating_sub(pbytes.len());
                    let plen = pbytes.len();
                    payload.extend_from_slice(&pbytes);
                    entries.push(V3StreamEntry {
                        gap_start: last_end,
                        gap_end: pos,
                        stream_kind: skind,
                        payload_len: plen,
                        recon: meta,
                    });
                    last_end = png_end;
                    pos = png_end;
                    z_misses = 0;
                    continue;
                }
            }
            if b0 == 0x1f
                && pos + 18 <= data.len()
                && data[pos + 1] == 0x8b
                && data[pos + 2] == 0x08
            {
                if let Some(hlen) = parse_gzip_header_len(&data[pos..]) {
                    let body_start = pos + hlen;
                    if let Some((used, pre_plain)) =
                        zlib::inflate_raw_vec(&data[body_start..], budget)
                    {
                        let tr = body_start + used;
                        if tr + 8 <= data.len() {
                            let exp_crc = u32::from_le_bytes(data[tr..tr + 4].try_into().unwrap());
                            let exp_isize =
                                u32::from_le_bytes(data[tr + 4..tr + 8].try_into().unwrap());
                            if zlib::crc32(&pre_plain) == exp_crc
                                && (pre_plain.len() as u32) == exp_isize
                            {
                                if let Some((plain, recon)) = unwrap_deflate_exact(
                                    &data[body_start..tr],
                                    Some(pre_plain),
                                    budget,
                                    false,
                                    None,
                                    None,
                                    opts,
                                    hints,
                                ) {
                                    budget = budget.saturating_sub(plain.len());
                                    let plen = plain.len();
                                    payload.extend_from_slice(&plain);
                                    entries.push(V3StreamEntry {
                                        gap_start: last_end,
                                        gap_end: body_start,
                                        stream_kind: STREAM_RAW_DEFLATE,
                                        payload_len: plen,
                                        recon,
                                    });
                                    last_end = tr;
                                    pos = tr + 8;
                                    z_misses = 0;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            if !z_scan_dead
                && b0 == 0x78
                && matches!(data[pos + 1], 0x01 | 0x5e | 0x9c | 0xda)
                && (!entries.is_empty() || pos <= first_z_limit)
            {
                let mut matched = false;
                if let Some((s, e, pre_plain)) = probe_embedded_zlib_at(data, pos, budget) {
                    if let Some((plain, recon)) = unwrap_deflate_exact(
                        &data[s..e],
                        Some(pre_plain),
                        budget,
                        true,
                        Some(data[pos + 1]),
                        None,
                        opts,
                        hints,
                    ) {
                        budget = budget.saturating_sub(plain.len());
                        let plen = plain.len();
                        payload.extend_from_slice(&plain);
                        entries.push(V3StreamEntry {
                            gap_start: last_end,
                            gap_end: s,
                            stream_kind: STREAM_RAW_DEFLATE,
                            payload_len: plen,
                            recon,
                        });
                        last_end = e;
                        pos = e + 4;
                        z_misses = 0;
                        matched = true;
                    }
                } else if is_vox && pos >= 24 && &data[pos - 24..pos - 20] == b"TDCZ" {
                    // VOX TDCZ chunks embed raw-terminated 78 da streams without Adler-32.
                    if let Some((used, pre_plain)) = zlib::inflate_raw_vec(&data[pos + 2..], budget)
                    {
                        if used >= 256 && pre_plain.len() >= 1024 {
                            let s = pos + 2;
                            let e = s + used;
                            if let Some((plain, recon)) = unwrap_deflate_exact(
                                &data[s..e],
                                Some(pre_plain),
                                budget,
                                true,
                                Some(data[pos + 1]),
                                None,
                                opts,
                                hints,
                            ) {
                                budget = budget.saturating_sub(plain.len());
                                let plen = plain.len();
                                payload.extend_from_slice(&plain);
                                entries.push(V3StreamEntry {
                                    gap_start: last_end,
                                    gap_end: s,
                                    stream_kind: STREAM_RAW_DEFLATE,
                                    payload_len: plen,
                                    recon,
                                });
                                last_end = e;
                                pos = e;
                                z_misses = 0;
                                matched = true;
                            }
                        }
                    }
                }
                if matched {
                    continue;
                }
                z_misses += 1;
                if (entries.is_empty() && z_misses >= 256) || z_misses >= 2048 {
                    z_scan_dead = true;
                }
            }
            pos += 1;
        }
    }

    if entries.is_empty() || payload.len() < 64 {
        return None;
    }

    let mut footer = Vec::new();
    put_uvarint(&mut footer, entries.len() as u64);
    for e in &entries {
        put_bytes(&mut footer, &data[e.gap_start..e.gap_end]);
        footer.push(e.stream_kind);
        put_uvarint(&mut footer, e.payload_len as u64);
        put_bytes(&mut footer, &e.recon);
    }
    put_bytes(&mut footer, &data[last_end..]);
    let flen = u32::try_from(footer.len()).ok()?;
    if payload.len().saturating_add(footer.len()).saturating_add(4) > opts.max_inflated {
        return None;
    }
    payload.extend_from_slice(&footer);
    payload.extend_from_slice(&flen.to_le_bytes());

    Some(V3ContainerOut {
        data: payload,
        used_png_planar,
        hint_raw: hints.raw_level,
        hint_zlib: hints.zlib_level,
    })
}

pub fn invert_container_v3(encoded: &[u8], max_out: usize) -> Result<Vec<u8>> {
    ensure!(encoded.len() >= 4, "truncated v3 container");
    let flen = u32::from_le_bytes(encoded[encoded.len() - 4..].try_into().unwrap()) as usize;
    ensure!(flen + 4 <= encoded.len(), "bad v3 container footer len");
    let payload_len = encoded.len() - 4 - flen;
    let payload = &encoded[..payload_len];
    let footer = &encoded[payload_len..encoded.len() - 4];

    let mut pos = 0usize;
    let num_entries = get_uvarint(footer, &mut pos)? as usize;
    let mut out = Vec::with_capacity((payload_len / 2 + 64).min(max_out));
    let mut p_off = 0usize;

    let push_capped = |out: &mut Vec<u8>, bytes: &[u8]| -> Result<()> {
        ensure!(
            out.len().saturating_add(bytes.len()) <= max_out,
            "v3 container output exceeds size cap"
        );
        out.extend_from_slice(bytes);
        Ok(())
    };

    for _ in 0..num_entries {
        let gap = get_bytes(footer, &mut pos)?;
        push_capped(&mut out, gap)?;
        ensure!(pos < footer.len(), "truncated stream kind");
        let skind = footer[pos];
        pos += 1;
        let plen = get_uvarint(footer, &mut pos)? as usize;
        let p_end = p_off
            .checked_add(plen)
            .ok_or_else(|| anyhow::anyhow!("payload len overflow"))?;
        ensure!(p_end <= payload.len(), "payload out of bounds");
        let pslice = &payload[p_off..p_end];
        p_off = p_end;
        let recon = get_bytes(footer, &mut pos)?;

        match skind {
            STREAM_RAW_DEFLATE => {
                let comp = rebuild_deflate_exact(pslice, recon)?;
                push_capped(&mut out, &comp)?;
            }
            STREAM_ZLIB_SYNC_FLUSH => {
                let comp = rebuild_deflate_exact(pslice, recon)?;
                ensure!(
                    comp.len() >= 2 && comp[comp.len() - 2..] == [0x03, 0x00],
                    "sync-flush deflate missing synthetic end block"
                );
                push_capped(&mut out, &comp[..comp.len() - 2])?;
            }
            STREAM_PNG_FILTERED | STREAM_PNG_PLANAR => {
                let mut mpos = 0usize;
                let n_idat = get_uvarint(recon, &mut mpos)? as usize;
                let mut idat_lens = Vec::with_capacity(n_idat.min(1024));
                for _ in 0..n_idat {
                    idat_lens.push(get_uvarint(recon, &mut mpos)? as usize);
                }
                ensure!(mpos + 6 <= recon.len(), "truncated png zlib hdr");
                let zhdr = &recon[mpos..mpos + 2];
                let zadler = &recon[mpos + 2..mpos + 6];
                mpos += 6;
                let mut shells = Vec::with_capacity(n_idat.min(1024) + 1);
                for _ in 0..=n_idat {
                    shells.push(get_bytes(recon, &mut mpos)?);
                }
                let scanlines = if skind == STREAM_PNG_PLANAR {
                    let width = get_uvarint(recon, &mut mpos)? as usize;
                    let height = get_uvarint(recon, &mut mpos)? as usize;
                    ensure!(mpos < recon.len(), "truncated png bpp");
                    let bpp = recon[mpos] as usize;
                    mpos += 1;
                    let filters = get_bytes(recon, &mut mpos)?;
                    let unfiltered = color_decorr_planar_paeth_inv(pslice, width, height, bpp)?;
                    png_refilter(&unfiltered, filters, width, height, bpp)?
                } else {
                    pslice.to_vec()
                };
                let def_recon = get_bytes(recon, &mut mpos)?;
                let comp = rebuild_deflate_exact(&scanlines, def_recon)?;
                let mut full_idat = Vec::with_capacity(2 + comp.len() + 4);
                full_idat.extend_from_slice(zhdr);
                full_idat.extend_from_slice(&comp);
                full_idat.extend_from_slice(zadler);
                let mut ioff = 0usize;
                for (i, &clen) in idat_lens.iter().enumerate() {
                    push_capped(&mut out, shells[i])?;
                    ensure!(ioff + clen <= full_idat.len(), "png idat slice mismatch");
                    push_capped(&mut out, &full_idat[ioff..ioff + clen])?;
                    ioff += clen;
                }
                ensure!(ioff == full_idat.len(), "png idat total len mismatch");
                push_capped(&mut out, shells[n_idat])?;
            }
            other => bail!("unknown v3 stream kind {other}"),
        }
    }
    let tail = get_bytes(footer, &mut pos)?;
    push_capped(&mut out, tail)?;
    Ok(out)
}

// ---- deterministic base reference recipe for v3 patches (zero preflate on restore)

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseStreamKind {
    RawDeflate {
        start: usize,
        len: usize,
    },
    SyncFlush {
        start: usize,
        len: usize,
    },
    PngFiltered {
        png_end: usize,
        idat_ranges: Vec<(usize, usize)>,
    },
    PngPlanar {
        png_end: usize,
        width: usize,
        height: usize,
        bpp: u8,
        idat_ranges: Vec<(usize, usize)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseStreamRef {
    pub gap_start: usize,
    pub gap_end: usize,
    pub kind: BaseStreamKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseContainerRecipe {
    pub entries: Vec<BaseStreamRef>,
    pub tail_start: usize,
}

impl BaseContainerRecipe {
    pub fn encode(&self, out: &mut Vec<u8>) {
        put_uvarint(out, self.entries.len() as u64);
        for e in &self.entries {
            put_uvarint(out, e.gap_start as u64);
            put_uvarint(out, e.gap_end as u64);
            match &e.kind {
                BaseStreamKind::RawDeflate { start, len } => {
                    out.push(0);
                    put_uvarint(out, *start as u64);
                    put_uvarint(out, *len as u64);
                }
                BaseStreamKind::SyncFlush { start, len } => {
                    out.push(1);
                    put_uvarint(out, *start as u64);
                    put_uvarint(out, *len as u64);
                }
                BaseStreamKind::PngFiltered {
                    png_end,
                    idat_ranges,
                } => {
                    out.push(2);
                    put_uvarint(out, *png_end as u64);
                    put_uvarint(out, idat_ranges.len() as u64);
                    for &(s, end) in idat_ranges {
                        put_uvarint(out, s as u64);
                        put_uvarint(out, (end - s) as u64);
                    }
                }
                BaseStreamKind::PngPlanar {
                    png_end,
                    width,
                    height,
                    bpp,
                    idat_ranges,
                } => {
                    out.push(3);
                    put_uvarint(out, *png_end as u64);
                    put_uvarint(out, *width as u64);
                    put_uvarint(out, *height as u64);
                    out.push(*bpp);
                    put_uvarint(out, idat_ranges.len() as u64);
                    for &(s, end) in idat_ranges {
                        put_uvarint(out, s as u64);
                        put_uvarint(out, (end - s) as u64);
                    }
                }
            }
        }
        put_uvarint(out, self.tail_start as u64);
    }

    pub fn decode(data: &[u8], pos: &mut usize) -> Result<Self> {
        let count = get_uvarint(data, pos)? as usize;
        ensure!(count <= 65_536, "too many base container entries");
        let mut entries = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let gap_start = get_uvarint(data, pos)? as usize;
            let gap_end = get_uvarint(data, pos)? as usize;
            ensure!(*pos < data.len(), "truncated base stream kind");
            let tag = data[*pos];
            *pos += 1;
            let kind = match tag {
                0 => {
                    let start = get_uvarint(data, pos)? as usize;
                    let len = get_uvarint(data, pos)? as usize;
                    BaseStreamKind::RawDeflate { start, len }
                }
                1 => {
                    let start = get_uvarint(data, pos)? as usize;
                    let len = get_uvarint(data, pos)? as usize;
                    BaseStreamKind::SyncFlush { start, len }
                }
                2 => {
                    let png_end = get_uvarint(data, pos)? as usize;
                    let n_idat = get_uvarint(data, pos)? as usize;
                    ensure!(n_idat <= 65_536, "too many png idat chunks");
                    let mut idat_ranges = Vec::with_capacity(n_idat.min(256));
                    for _ in 0..n_idat {
                        let s = get_uvarint(data, pos)? as usize;
                        let l = get_uvarint(data, pos)? as usize;
                        let e = s
                            .checked_add(l)
                            .ok_or_else(|| anyhow::anyhow!("png idat range overflow"))?;
                        idat_ranges.push((s, e));
                    }
                    BaseStreamKind::PngFiltered {
                        png_end,
                        idat_ranges,
                    }
                }
                3 => {
                    let png_end = get_uvarint(data, pos)? as usize;
                    let width = get_uvarint(data, pos)? as usize;
                    let height = get_uvarint(data, pos)? as usize;
                    ensure!(*pos < data.len(), "truncated png bpp");
                    let bpp = data[*pos];
                    *pos += 1;
                    let n_idat = get_uvarint(data, pos)? as usize;
                    ensure!(n_idat <= 65_536, "too many png idat chunks");
                    let mut idat_ranges = Vec::with_capacity(n_idat.min(256));
                    for _ in 0..n_idat {
                        let s = get_uvarint(data, pos)? as usize;
                        let l = get_uvarint(data, pos)? as usize;
                        let e = s
                            .checked_add(l)
                            .ok_or_else(|| anyhow::anyhow!("png idat range overflow"))?;
                        idat_ranges.push((s, e));
                    }
                    BaseStreamKind::PngPlanar {
                        png_end,
                        width,
                        height,
                        bpp,
                        idat_ranges,
                    }
                }
                other => bail!("unknown base stream kind {other}"),
            };
            entries.push(BaseStreamRef {
                gap_start,
                gap_end,
                kind,
            });
        }
        let tail_start = get_uvarint(data, pos)? as usize;
        Ok(Self {
            entries,
            tail_start,
        })
    }
}

fn inflate_png_base(
    data: &[u8],
    start: usize,
    budget: usize,
    prefer_planar: bool,
) -> Option<(usize, Vec<u8>, BaseStreamKind)> {
    let parsed = parse_png_structure(data, start)?;
    let mut idat = Vec::with_capacity(parsed.idat_total);
    for &(s, e) in &parsed.idat_ranges {
        idat.extend_from_slice(&data[s..e]);
    }
    if idat.len() < 10 || !valid_zlib_header(idat[0], idat[1]) {
        return None;
    }
    let (used, plain) = zlib::inflate_raw_vec(&idat[2..idat.len() - 4], budget)?;
    if used != idat.len() - 6 {
        return None;
    }
    let bpp = png_bpp(parsed.color_type);
    if prefer_planar
        && bpp > 0
        && parsed.bit_depth == 8
        && parsed.interlace == 0
        && parsed.width > 0
        && parsed.height > 0
    {
        if let Some((unfiltered, _)) = png_unfilter(&plain, parsed.width, parsed.height, bpp) {
            if unfiltered.len() <= 32 * 1024 * 1024 {
                let planar =
                    color_decorr_planar_paeth_fwd(&unfiltered, parsed.width, parsed.height, bpp);
                return Some((
                    parsed.png_end,
                    planar,
                    BaseStreamKind::PngPlanar {
                        png_end: parsed.png_end,
                        width: parsed.width,
                        height: parsed.height,
                        bpp: bpp as u8,
                        idat_ranges: parsed.idat_ranges,
                    },
                ));
            }
        }
    }
    Some((
        parsed.png_end,
        plain,
        BaseStreamKind::PngFiltered {
            png_end: parsed.png_end,
            idat_ranges: parsed.idat_ranges,
        },
    ))
}

fn append_png_shells(
    data: &[u8],
    png_start: usize,
    png_end: usize,
    idat_ranges: &[(usize, usize)],
    gaps: &mut Vec<u8>,
) -> Result<()> {
    ensure!(
        png_start <= png_end && png_end <= data.len(),
        "png range out of bounds"
    );
    let mut cur = png_start;
    for &(s, e) in idat_ranges {
        ensure!(
            s >= cur && s <= e && e <= png_end,
            "png idat range out of bounds"
        );
        gaps.extend_from_slice(&data[cur..s]);
        cur = e;
    }
    gaps.extend_from_slice(&data[cur..png_end]);
    Ok(())
}

/// Builds a `payload || gaps` reference buffer from `base_raw` using pure
/// RFC 1951 inflate (no trial re-deflation or `preflate`) and returns the
/// exact recipe needed to reproduce that buffer on restore.
pub fn build_container_base_ref(
    base_raw: &[u8],
    max_inflated: usize,
    allow_sync_flush: bool,
    prefer_png_planar: bool,
) -> Option<(Vec<u8>, BaseContainerRecipe)> {
    if base_raw.len() < 32
        || base_raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || base_raw.starts_with(&[0xff, 0xd8, 0xff])
        || base_raw.starts_with(b"OggS")
    {
        return None;
    }

    let mut entries = Vec::new();
    let mut payload = Vec::new();
    let mut gaps = Vec::new();
    let mut last_end = 0usize;
    let ratio_cap = base_raw.len().saturating_mul(16).max(64 << 20);
    let mut budget = max_inflated.min(ratio_cap);

    // 1. Whole PNG
    if base_raw.starts_with(PNG_SIG) {
        if let Some((png_end, pbytes, kind)) =
            inflate_png_base(base_raw, 0, budget, prefer_png_planar)
        {
            match &kind {
                BaseStreamKind::PngFiltered { idat_ranges, .. }
                | BaseStreamKind::PngPlanar { idat_ranges, .. } => {
                    let _ = append_png_shells(base_raw, 0, png_end, idat_ranges, &mut gaps);
                }
                _ => {}
            }
            payload.extend_from_slice(&pbytes);
            entries.push(BaseStreamRef {
                gap_start: 0,
                gap_end: 0,
                kind,
            });
            last_end = png_end;
        }
    }

    // 2. ZIP / prefix-ZIP / ZIP64
    if entries.is_empty() {
        let zlist = sorted_zip_entries(base_raw);
        if !zlist.is_empty() {
            for (start, len, method, _) in zlist {
                if budget < 512 || start < last_end {
                    continue;
                }
                if method == 8 && len >= 32 {
                    if let Some((used, plain)) =
                        zlib::inflate_raw_vec(&base_raw[start..start + len], budget)
                    {
                        if used == len {
                            budget = budget.saturating_sub(plain.len());
                            payload.extend_from_slice(&plain);
                            gaps.extend_from_slice(&base_raw[last_end..start]);
                            entries.push(BaseStreamRef {
                                gap_start: last_end,
                                gap_end: start,
                                kind: BaseStreamKind::RawDeflate { start, len },
                            });
                            last_end = start + len;
                        }
                    }
                } else if method == 0 && len >= 24 {
                    let slice = &base_raw[start..start + len];
                    if slice.starts_with(PNG_SIG) {
                        if let Some((png_end, pbytes, kind)) =
                            inflate_png_base(base_raw, start, budget, prefer_png_planar)
                        {
                            budget = budget.saturating_sub(pbytes.len());
                            payload.extend_from_slice(&pbytes);
                            gaps.extend_from_slice(&base_raw[last_end..start]);
                            match &kind {
                                BaseStreamKind::PngFiltered { idat_ranges, .. }
                                | BaseStreamKind::PngPlanar { idat_ranges, .. } => {
                                    let _ = append_png_shells(
                                        base_raw,
                                        start,
                                        png_end,
                                        idat_ranges,
                                        &mut gaps,
                                    );
                                }
                                _ => {}
                            }
                            entries.push(BaseStreamRef {
                                gap_start: last_end,
                                gap_end: start,
                                kind,
                            });
                            last_end = png_end;
                        }
                    } else if valid_zlib_header(slice[0], slice[1]) {
                        let inner_start = start + 2;
                        let inner_len = len - 6;
                        if let Some((used, plain)) = zlib::inflate_raw_vec(
                            &base_raw[inner_start..inner_start + inner_len],
                            budget,
                        ) {
                            let exp = u32::from_be_bytes(
                                base_raw[start + len - 4..start + len].try_into().unwrap(),
                            );
                            if used == inner_len && zlib::adler32(&plain) == exp {
                                budget = budget.saturating_sub(plain.len());
                                payload.extend_from_slice(&plain);
                                gaps.extend_from_slice(&base_raw[last_end..inner_start]);
                                entries.push(BaseStreamRef {
                                    gap_start: last_end,
                                    gap_end: inner_start,
                                    kind: BaseStreamKind::RawDeflate {
                                        start: inner_start,
                                        len: inner_len,
                                    },
                                });
                                last_end = inner_start + inner_len;
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Whole GZIP
    if entries.is_empty() {
        if let Some(hlen) = parse_gzip_header_len(base_raw) {
            let end = base_raw.len() - 8;
            if end.saturating_sub(hlen) >= 16 {
                if let Some((used, plain)) = zlib::inflate_raw_vec(&base_raw[hlen..end], budget) {
                    let exp_crc = u32::from_le_bytes(base_raw[end..end + 4].try_into().unwrap());
                    let exp_isize =
                        u32::from_le_bytes(base_raw[end + 4..end + 8].try_into().unwrap());
                    if used == end - hlen
                        && zlib::crc32(&plain) == exp_crc
                        && (plain.len() as u32) == exp_isize
                    {
                        payload.extend_from_slice(&plain);
                        gaps.extend_from_slice(&base_raw[..hlen]);
                        entries.push(BaseStreamRef {
                            gap_start: 0,
                            gap_end: hlen,
                            kind: BaseStreamKind::RawDeflate {
                                start: hlen,
                                len: end - hlen,
                            },
                        });
                        last_end = end;
                    }
                }
            }
        }
    }

    // 3b. Whole Z_SYNC_FLUSH zlib stream
    if entries.is_empty()
        && allow_sync_flush
        && base_raw.len() >= 1024
        && base_raw[0] == 0x78
        && matches!(base_raw[1], 0x01 | 0x5e | 0x9c | 0xda)
        && base_raw.ends_with(&[0x00, 0x00, 0xff, 0xff])
    {
        let mut aug = Vec::with_capacity(base_raw.len());
        aug.extend_from_slice(&base_raw[2..]);
        aug.extend_from_slice(&[0x03, 0x00]);
        if let Some((used, plain)) = zlib::inflate_raw_vec(&aug, budget) {
            if used == aug.len() && plain.len() >= 512 {
                payload.extend_from_slice(&plain);
                gaps.extend_from_slice(&base_raw[..2]);
                entries.push(BaseStreamRef {
                    gap_start: 0,
                    gap_end: 2,
                    kind: BaseStreamKind::SyncFlush {
                        start: 2,
                        len: base_raw.len() - 2,
                    },
                });
                last_end = base_raw.len();
            }
        }
    }

    // 3c. Whole headerless raw RFC 1951 deflate stream (exact EOF).
    if entries.is_empty()
        && base_raw.len() >= 128
        && !looks_text_like(base_raw)
        && (base_raw[0] & 0x06) != 0x06
    {
        if let Some((used, plain)) = zlib::inflate_raw_vec(base_raw, budget) {
            if used == base_raw.len() && plain.len() >= 256 {
                payload.extend_from_slice(&plain);
                entries.push(BaseStreamRef {
                    gap_start: 0,
                    gap_end: 0,
                    kind: BaseStreamKind::RawDeflate {
                        start: 0,
                        len: base_raw.len(),
                    },
                });
                last_end = base_raw.len();
            }
        }
    }

    // 4. Deep embedded scan
    if entries.is_empty() && !looks_text_like(base_raw) {
        let is_vox = base_raw.starts_with(b"VOX ");
        let mut pos = 0usize;
        let mut z_misses = 0usize;
        let mut z_scan_dead = false;
        let first_z_limit = base_raw.len().saturating_sub(16).min(3 * 1024 * 1024);
        while pos + 16 < base_raw.len() && budget >= 512 {
            let b0 = base_raw[pos];
            if b0 == 0x89 && pos + 8 <= base_raw.len() && &base_raw[pos..pos + 8] == PNG_SIG {
                if let Some((png_end, pbytes, kind)) =
                    inflate_png_base(base_raw, pos, budget, prefer_png_planar)
                {
                    budget = budget.saturating_sub(pbytes.len());
                    payload.extend_from_slice(&pbytes);
                    gaps.extend_from_slice(&base_raw[last_end..pos]);
                    match &kind {
                        BaseStreamKind::PngFiltered { idat_ranges, .. }
                        | BaseStreamKind::PngPlanar { idat_ranges, .. } => {
                            let _ =
                                append_png_shells(base_raw, pos, png_end, idat_ranges, &mut gaps);
                        }
                        _ => {}
                    }
                    entries.push(BaseStreamRef {
                        gap_start: last_end,
                        gap_end: pos,
                        kind,
                    });
                    last_end = png_end;
                    pos = png_end;
                    z_misses = 0;
                    continue;
                }
            }
            if b0 == 0x1f
                && pos + 18 <= base_raw.len()
                && base_raw[pos + 1] == 0x8b
                && base_raw[pos + 2] == 0x08
            {
                if let Some(hlen) = parse_gzip_header_len(&base_raw[pos..]) {
                    let body_start = pos + hlen;
                    if let Some((used, plain)) =
                        zlib::inflate_raw_vec(&base_raw[body_start..], budget)
                    {
                        let tr = body_start + used;
                        if tr + 8 <= base_raw.len() {
                            let exp_crc =
                                u32::from_le_bytes(base_raw[tr..tr + 4].try_into().unwrap());
                            let exp_isize =
                                u32::from_le_bytes(base_raw[tr + 4..tr + 8].try_into().unwrap());
                            if zlib::crc32(&plain) == exp_crc && (plain.len() as u32) == exp_isize {
                                budget = budget.saturating_sub(plain.len());
                                payload.extend_from_slice(&plain);
                                gaps.extend_from_slice(&base_raw[last_end..body_start]);
                                entries.push(BaseStreamRef {
                                    gap_start: last_end,
                                    gap_end: body_start,
                                    kind: BaseStreamKind::RawDeflate {
                                        start: body_start,
                                        len: used,
                                    },
                                });
                                last_end = tr;
                                pos = tr + 8;
                                z_misses = 0;
                                continue;
                            }
                        }
                    }
                }
            }
            if !z_scan_dead
                && b0 == 0x78
                && matches!(base_raw[pos + 1], 0x01 | 0x5e | 0x9c | 0xda)
                && (!entries.is_empty() || pos <= first_z_limit)
            {
                let mut matched = false;
                if let Some((s, e, plain)) = probe_embedded_zlib_at(base_raw, pos, budget) {
                    budget = budget.saturating_sub(plain.len());
                    payload.extend_from_slice(&plain);
                    gaps.extend_from_slice(&base_raw[last_end..s]);
                    entries.push(BaseStreamRef {
                        gap_start: last_end,
                        gap_end: s,
                        kind: BaseStreamKind::RawDeflate {
                            start: s,
                            len: e - s,
                        },
                    });
                    last_end = e;
                    pos = e + 4;
                    z_misses = 0;
                    matched = true;
                } else if is_vox && pos >= 24 && &base_raw[pos - 24..pos - 20] == b"TDCZ" {
                    if let Some((used, plain)) = zlib::inflate_raw_vec(&base_raw[pos + 2..], budget)
                    {
                        if used >= 256 && plain.len() >= 1024 {
                            let s = pos + 2;
                            let e = s + used;
                            budget = budget.saturating_sub(plain.len());
                            payload.extend_from_slice(&plain);
                            gaps.extend_from_slice(&base_raw[last_end..s]);
                            entries.push(BaseStreamRef {
                                gap_start: last_end,
                                gap_end: s,
                                kind: BaseStreamKind::RawDeflate {
                                    start: s,
                                    len: used,
                                },
                            });
                            last_end = e;
                            pos = e;
                            z_misses = 0;
                            matched = true;
                        }
                    }
                }
                if matched {
                    continue;
                }
                z_misses += 1;
                if (entries.is_empty() && z_misses >= 256) || z_misses >= 2048 {
                    z_scan_dead = true;
                }
            }
            pos += 1;
        }
    }

    if entries.is_empty() || payload.len() < 64 {
        return None;
    }
    let tail_len = base_raw.len().saturating_sub(last_end);
    if payload
        .len()
        .saturating_add(gaps.len())
        .saturating_add(tail_len)
        > max_inflated
    {
        return None;
    }
    gaps.extend_from_slice(&base_raw[last_end..]);
    payload.extend_from_slice(&gaps);
    Some((
        payload,
        BaseContainerRecipe {
            entries,
            tail_start: last_end,
        },
    ))
}

/// Reproduces the exact `payload || gaps` reference buffer from `base_raw`
/// using the serialized `BaseContainerRecipe` stored in a `hoard-patch-v3` header.
pub fn rebuild_container_base_ref(
    base_raw: &[u8],
    recipe: &BaseContainerRecipe,
    max_inflated: usize,
) -> Result<Vec<u8>> {
    let mut payload = Vec::new();
    let mut gaps = Vec::new();
    let mut budget = max_inflated;

    for e in &recipe.entries {
        ensure!(
            e.gap_start <= e.gap_end && e.gap_end <= base_raw.len(),
            "base recipe gap out of bounds"
        );
        gaps.extend_from_slice(&base_raw[e.gap_start..e.gap_end]);
        match &e.kind {
            BaseStreamKind::RawDeflate { start, len } => {
                let end = start
                    .checked_add(*len)
                    .ok_or_else(|| anyhow::anyhow!("base stream range overflow"))?;
                ensure!(end <= base_raw.len(), "base raw deflate out of bounds");
                let (used, plain) = zlib::inflate_raw_vec(&base_raw[*start..end], budget)
                    .ok_or_else(|| anyhow::anyhow!("base raw deflate inflate failed"))?;
                ensure!(used == *len, "base raw deflate consumed length mismatch");
                budget = budget.saturating_sub(plain.len());
                payload.extend_from_slice(&plain);
            }
            BaseStreamKind::SyncFlush { start, len } => {
                let end = start
                    .checked_add(*len)
                    .ok_or_else(|| anyhow::anyhow!("base sync-flush range overflow"))?;
                ensure!(end <= base_raw.len(), "base sync-flush out of bounds");
                let mut aug = Vec::with_capacity(len.saturating_add(2));
                aug.extend_from_slice(&base_raw[*start..end]);
                aug.extend_from_slice(&[0x03, 0x00]);
                let (used, plain) = zlib::inflate_raw_vec(&aug, budget)
                    .ok_or_else(|| anyhow::anyhow!("base sync-flush inflate failed"))?;
                ensure!(
                    used == aug.len(),
                    "base sync-flush consumed length mismatch"
                );
                budget = budget.saturating_sub(plain.len());
                payload.extend_from_slice(&plain);
            }
            BaseStreamKind::PngFiltered {
                png_end,
                idat_ranges,
            } => {
                append_png_shells(base_raw, e.gap_end, *png_end, idat_ranges, &mut gaps)?;
                let mut idat = Vec::new();
                for &(s, end) in idat_ranges {
                    ensure!(
                        s <= end && end <= base_raw.len(),
                        "base png idat out of bounds"
                    );
                    idat.extend_from_slice(&base_raw[s..end]);
                }
                ensure!(idat.len() >= 10, "base png idat too short");
                let (used, plain) = zlib::inflate_raw_vec(&idat[2..idat.len() - 4], budget)
                    .ok_or_else(|| anyhow::anyhow!("base png idat inflate failed"))?;
                ensure!(
                    used == idat.len() - 6,
                    "base png idat consumed len mismatch"
                );
                budget = budget.saturating_sub(plain.len());
                payload.extend_from_slice(&plain);
            }
            BaseStreamKind::PngPlanar {
                png_end,
                width,
                height,
                bpp,
                idat_ranges,
            } => {
                append_png_shells(base_raw, e.gap_end, *png_end, idat_ranges, &mut gaps)?;
                let mut idat = Vec::new();
                for &(s, end) in idat_ranges {
                    ensure!(
                        s <= end && end <= base_raw.len(),
                        "base png idat out of bounds"
                    );
                    idat.extend_from_slice(&base_raw[s..end]);
                }
                ensure!(idat.len() >= 10, "base png idat too short");
                let (used, plain) = zlib::inflate_raw_vec(&idat[2..idat.len() - 4], budget)
                    .ok_or_else(|| anyhow::anyhow!("base png idat inflate failed"))?;
                ensure!(
                    used == idat.len() - 6,
                    "base png idat consumed len mismatch"
                );
                let (unfiltered, _) = png_unfilter(&plain, *width, *height, *bpp as usize)
                    .ok_or_else(|| anyhow::anyhow!("base png unfilter failed"))?;
                let planar =
                    color_decorr_planar_paeth_fwd(&unfiltered, *width, *height, *bpp as usize);
                budget = budget.saturating_sub(planar.len());
                payload.extend_from_slice(&planar);
            }
        }
    }
    ensure!(
        recipe.tail_start <= base_raw.len(),
        "base recipe tail out of bounds"
    );
    gaps.extend_from_slice(&base_raw[recipe.tail_start..]);
    payload.extend_from_slice(&gaps);
    Ok(payload)
}

/// Fast plaintext-only inflation for building inflated-space base sketches
/// without paying `preflate` cost up front. Includes PNG ancillary chunks and
/// gaps so non-IDAT save payloads are sketched too.
pub fn quick_inflate_for_sketch(data: &[u8], max_plain: usize) -> Option<Vec<u8>> {
    build_container_base_ref(data, max_plain, false, false).map(|(buf, _)| buf)
}
