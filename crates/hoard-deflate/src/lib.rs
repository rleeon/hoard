//! A zip save changes everywhere after its first changed byte once deflated,
//! so a patch against the previous one saves nothing: Stellaris, 8.5 MB a
//! version, patches to 8.3 MB. Inflated, the two versions share most of their
//! content and the patch drops to 0.7-1.0 MB (Factorio: 8.8 MB to 0.6-0.8).
//!
//! The patch (`zstd-patch-inflated`) is made from the base's [`reference`] to
//! the new file's [`inflate`]d form, and is only worth anything if
//! [`deflate`] then gives back the exact original bytes. It does when the
//! game used zlib and some level and memory setting reproduce each stream,
//! which this checks per stream before inflating it. A stream that doesn't
//! reproduce stays deflated.

use std::io::Write;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use preflate_rs::{preflate_whole_deflate_stream, recreate_whole_deflate_stream, PreflateConfig};

pub mod delta5;
mod lepton;
pub mod struct_bin;
pub mod v3;
pub mod v3_container;
mod zip;
mod zlib;

pub use lepton::{
    decode_jpeg as decode_lepton_jpeg, encode_jpeg as encode_lepton_jpeg, is_jpeg_head,
    ENCODING_LEPTON,
};
pub use v3::{ENCODING_PATCH_V3, ENCODING_V3};
pub use zlib::Wrap;

/// Decompresses a gzip buffer up to `limit` output bytes, returning `None` if
/// invalid or larger than the budget.
pub fn gunzip(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    zlib::inflate(data, Wrap::Gzip, limit).map(|(out, _)| out)
}

pub const ENCODING: &str = "zstd-patch-inflated";
pub const ENCODING_V2: &str = "zstd-patch-inflated-v2";

/// Inflated bytes allowed per file for HDF1: a zip bomb stops here.
pub const MAX_INFLATED: usize = 256 << 20;
/// Inflated bytes allowed per file for HDF2 (covers large strategy saves).
pub const MAX_INFLATED_V2: usize = 384 << 20;

/// A deflate stream at `offset`, `len` bytes long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    pub offset: u64,
    pub len: u64,
    pub wrap: Wrap,
}

/// The deflate streams a zip holds: its deflated entries, and zlib streams
/// stored as entries (Factorio keeps its level that way).
pub fn streams(d: &[u8]) -> Vec<Stream> {
    let mut out: Vec<Stream> = zip::entries(d)
        .into_iter()
        .filter_map(|(offset, len, method, _)| {
            let wrap = match method {
                8 => Wrap::Raw,
                0 if zlib_header(&d[offset as usize..(offset + len) as usize]) => Wrap::Zlib,
                _ => return None,
            };
            Some(Stream { offset, len, wrap })
        })
        .collect();
    out.sort_by_key(|s| s.offset);
    // Overlapping entries are a crafted zip, not a save.
    let mut end = 0;
    out.retain(|s| {
        let ok = s.offset >= end;
        if ok {
            end = s.offset + s.len;
        }
        ok
    });
    out
}

/// Fast header check for files that may hold deflate streams (ZIP, GZIP, or embedded zlib).
pub fn has_embedded_streams(head: &[u8]) -> bool {
    if head.len() < 16 {
        return false;
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(&[0x1f, 0x8b, 0x08]) || zlib_header(head)
    {
        return true;
    }
    if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || head.starts_with(&[0xff, 0xd8, 0xff])
        || head.starts_with(b"\x89PNG\r\n\x1a\n")
        || head.starts_with(b"OggS")
    {
        return false;
    }
    if head[1..].windows(4).any(|w| w == b"PK\x03\x04") {
        return true;
    }
    if head[1..].windows(3).any(|w| w == [0x1f, 0x8b, 0x08]) {
        return true;
    }
    let lim = head.len().saturating_sub(4);
    (0..lim).any(|i| head[i] == 0x78 && matches!(head[i + 1], 0x01 | 0x5e | 0x9c | 0xda))
}

fn gzip_span(d: &[u8]) -> Option<Stream> {
    if d.len() < 18 || d[0] != 0x1f || d[1] != 0x8b || d[2] != 8 {
        return None;
    }
    let flg = d[3];
    let mut pos = 10usize;
    if (flg & 0x04) != 0 {
        if pos + 2 > d.len() {
            return None;
        }
        let xlen = u16::from_le_bytes([d[pos], d[pos + 1]]) as usize;
        pos += 2 + xlen;
    }
    if (flg & 0x08) != 0 {
        while pos < d.len() && d[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x10) != 0 {
        while pos < d.len() && d[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if (flg & 0x02) != 0 {
        pos += 2;
    }
    if pos + 8 >= d.len() {
        return None;
    }
    let end = d.len() - 8;
    if end.saturating_sub(pos) < 32 {
        return None;
    }
    Some(Stream {
        offset: pos as u64,
        len: (end - pos) as u64,
        wrap: Wrap::Raw,
    })
}

fn probe_embedded_zlib(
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
    let mut out = Vec::with_capacity(4096);
    let (consumed, ended) =
        zlib::inflate_into(&data[pos + 2..], Wrap::Raw, max_plain, false, |p| {
            out.extend_from_slice(p);
        })?;
    if !ended || consumed < 24 || out.len() < 64 || pos + 2 + consumed + 4 > data.len() {
        return None;
    }
    let expected = u32::from_be_bytes([
        data[pos + 2 + consumed],
        data[pos + 2 + consumed + 1],
        data[pos + 2 + consumed + 2],
        data[pos + 2 + consumed + 3],
    ]);
    if zlib::adler32(&out) != expected {
        return None;
    }
    Some((pos + 2, pos + 2 + consumed, out))
}

/// Discovers deflate streams for HDF2: ZIP (including prefix-header and ZIP64),
/// GZIP, or embedded Adler-32-verified zlib streams inside custom containers.
pub fn streams_v2(d: &[u8], max_inflated: usize) -> Vec<Stream> {
    if d.len() < 64
        || d.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || d.starts_with(&[0xff, 0xd8, 0xff])
        || d.starts_with(b"\x89PNG\r\n\x1a\n")
        || d.starts_with(b"OggS")
    {
        return Vec::new();
    }

    let mut out: Vec<Stream> = zip::entries_v2(d)
        .into_iter()
        .filter_map(|(offset, len, method, _)| {
            let wrap = match method {
                8 => Wrap::Raw,
                0 if zlib_header(&d[offset as usize..(offset + len) as usize]) => Wrap::Zlib,
                _ => return None,
            };
            Some(Stream { offset, len, wrap })
        })
        .collect();
    if !out.is_empty() {
        out.sort_by_key(|s| s.offset);
        let mut end = 0;
        out.retain(|s| {
            let ok = s.offset >= end;
            if ok {
                end = s.offset + s.len;
            }
            ok
        });
        return out;
    }

    if let Some(gz) = gzip_span(d) {
        return vec![gz];
    }
    if struct_bin::looks_text_like(d) {
        return Vec::new();
    }

    let mut embedded = Vec::new();
    let mut plain_used = 0usize;
    let mut pos = 0usize;
    let mut consecutive_misses = 0usize;
    let mut z_scan_dead = false;
    let first_z_limit = if d.len() <= (16 << 20) {
        d.len().saturating_sub(16)
    } else {
        d.len().saturating_sub(16).min(4 * 1024 * 1024)
    };
    while pos + 16 < d.len() && plain_used < max_inflated {
        if d[pos] == 0x1f && pos + 18 <= d.len() && d[pos + 1] == 0x8b && d[pos + 2] == 0x08 {
            if let Some(hlen) = v3_container::parse_gzip_header_len(&d[pos..]) {
                let body_start = pos + hlen;
                let rem = max_inflated - plain_used;
                if let Some((used, plain)) = zlib::inflate_raw_vec(&d[body_start..], rem) {
                    let tr = body_start + used;
                    if tr + 8 <= d.len() {
                        let exp_crc = u32::from_le_bytes(d[tr..tr + 4].try_into().unwrap());
                        let exp_isize = u32::from_le_bytes(d[tr + 4..tr + 8].try_into().unwrap());
                        if zlib::crc32(&plain) == exp_crc && (plain.len() as u32) == exp_isize {
                            plain_used += plain.len();
                            embedded.push(Stream {
                                offset: body_start as u64,
                                len: used as u64,
                                wrap: Wrap::Raw,
                            });
                            pos = tr + 8;
                            consecutive_misses = 0;
                            continue;
                        }
                    }
                }
            }
        }
        if !z_scan_dead
            && d[pos] == 0x78
            && matches!(d[pos + 1], 0x01 | 0x5e | 0x9c | 0xda)
            && (!embedded.is_empty() || pos <= first_z_limit)
        {
            let rem = max_inflated - plain_used;
            if let Some((_, e, plain)) = probe_embedded_zlib(d, pos, rem) {
                plain_used += plain.len();
                embedded.push(Stream {
                    offset: pos as u64,
                    len: (e + 4 - pos) as u64,
                    wrap: Wrap::Zlib,
                });
                pos = e + 4;
                consecutive_misses = 0;
                continue;
            }
            consecutive_misses += 1;
            if (embedded.is_empty() && consecutive_misses >= 1024) || consecutive_misses >= 4096 {
                z_scan_dead = true;
            }
        }
        pos += 1;
    }
    embedded
}

fn zlib_header(d: &[u8]) -> bool {
    d.len() >= 2
        && d[0] & 0x0F == 8
        && d[0] >> 4 <= 7
        && d[1] & 0x20 == 0
        && (u16::from(d[0]) << 8 | u16::from(d[1])) % 31 == 0
}

/// `d` with `streams` inflated in place: what a patch is made against. Only
/// ever inflates, so any zlib gives the same bytes. `streams` may come from a
/// patch blob, so it's checked against `d` rather than trusted.
pub fn reference(d: &[u8], streams: &[Stream], out: &mut impl Write) -> Result<()> {
    reference_capped(d, streams, MAX_INFLATED, out)
}

pub fn reference_v2(
    d: &[u8],
    streams: &[Stream],
    max_inflated: usize,
    out: &mut impl Write,
) -> Result<()> {
    reference_capped(d, streams, max_inflated, out)
}

fn reference_capped(
    d: &[u8],
    streams: &[Stream],
    max_inflated: usize,
    out: &mut impl Write,
) -> Result<()> {
    let mut at = 0usize;
    let mut budget = max_inflated;
    for s in streams {
        let start = usize::try_from(s.offset).ok();
        let end = s
            .offset
            .checked_add(s.len)
            .and_then(|e| usize::try_from(e).ok());
        let (Some(start), Some(end)) = (start, end) else {
            bail!("stream outside the file");
        };
        ensure!(start >= at && end <= d.len(), "stream outside the file");
        out.write_all(&d[at..start])?;
        let mut produced = 0usize;
        let mut failed = None;
        let got = zlib::inflate_into(&d[start..end], s.wrap, budget, false, |piece| {
            produced += piece.len();
            if failed.is_none() {
                failed = out.write_all(piece).err();
            }
        });
        if let Some(e) = failed {
            return Err(e.into());
        }
        budget = budget.saturating_sub(produced);
        // Not a stream after all, or past the budget: what came out stays,
        // followed by the bytes as they are. Both sides do the same.
        if got.is_none() {
            out.write_all(&d[start..end])?;
        }
        at = end;
    }
    out.write_all(&d[at..])?;
    Ok(())
}

// ---- the inflated form
//
// "HDF1", then pieces: 0, u64 length, bytes kept as they are; or 1, level,
// memory level, wrap (0 bare, 1 zlib), u64 deflated length, u64 inflated
// length, the inflated bytes. 0xFF ends it. Frozen: a patch made with it has
// to rebuild for as long as the version is kept.
//
// "HDF2" extends "HDF1" with piece type 2 (preflate fallback): wrap (0 bare),
// u64 deflated length, u64 recon length, u64 inflated length, recon bytes,
// inflated bytes.

const FORM: &[u8; 4] = b"HDF1";
const FORM_V2: &[u8; 4] = b"HDF2";
const KEPT: u8 = 0;
const INFLATED: u8 = 1;
const PREFLATE: u8 = 2;
const END: u8 = 0xFF;

/// The order saves use them in. Level 0 is stored blocks, kept as they are.
const LEVELS: [u8; 9] = [6, 9, 1, 5, 4, 3, 2, 7, 8];

fn flevel_levels(flg: u8) -> &'static [u8] {
    match (flg >> 6) & 3 {
        0 => &[1],
        1 => &[4, 5, 3, 2],
        2 => &[6],
        _ => &[9, 8, 7],
    }
}

fn zip_flag_levels(gp_flags: u16) -> &'static [u8] {
    match (gp_flags >> 1) & 3 {
        1 => &[9, 8, 7, 6],
        2 => &[4, 3, 2, 1],
        3 => &[1, 2, 3],
        _ => &LEVELS,
    }
}

fn build_tries(
    last: (u8, u8),
    wrap: Wrap,
    comp: &[u8],
    gp_flags: Option<u16>,
    allow_slow: bool,
) -> Vec<(u8, u8)> {
    let mut out = Vec::with_capacity(18);
    let mut push = |l: u8, m: u8| {
        if !allow_slow && l >= 7 {
            return;
        }
        if !out.contains(&(l, m)) {
            out.push((l, m));
        }
    };

    if wrap == Wrap::Zlib && comp.len() >= 2 {
        let f_lvls = flevel_levels(comp[1]);
        if f_lvls.contains(&last.0) {
            push(last.0, last.1);
        }
        for &l in f_lvls {
            push(l, 8);
            push(l, 9);
        }
        return out;
    }

    push(last.0, last.1);
    let ordered = gp_flags.map(zip_flag_levels).unwrap_or(&LEVELS);
    for &l in ordered {
        push(l, 8);
        push(l, 9);
    }
    if gp_flags.is_some() {
        for &l in &LEVELS {
            push(l, 8);
            push(l, 9);
        }
    }
    out
}

/// Controls CPU and memory ceilings for HDF2 inflation.
#[derive(Clone, Copy, Debug)]
pub struct InflateOpts {
    pub max_inflated: usize,
    /// When `false` (LIVE mode while a game is running), skips slow level 7-9
    /// trials and preflate fallback so the background thread stays lightweight.
    pub allow_slow: bool,
    pub preflate_chain_len: u32,
    pub hint_raw: Option<(u8, u8)>,
    pub hint_zlib: Option<(u8, u8)>,
}

impl Default for InflateOpts {
    fn default() -> Self {
        Self {
            max_inflated: MAX_INFLATED_V2,
            allow_slow: true,
            preflate_chain_len: 4096,
            hint_raw: None,
            hint_zlib: None,
        }
    }
}

pub struct InflateV2Out {
    pub form: Vec<u8>,
    pub hint_raw: Option<(u8, u8)>,
    pub hint_zlib: Option<(u8, u8)>,
    pub libz_streams: usize,
    pub preflate_streams: usize,
    pub elapsed_ms: f64,
}

/// Inflated bytes each setting is first tried on. Victoria 3 and EU5 streams
/// (133 and 213 MB inflated) match none and are ruled out within this.
const PROBE: usize = 4 << 20;

/// `d` with every stream zlib re-deflates bit for bit inflated, plus what it
/// takes to deflate it back. `None` when no stream qualifies.
pub fn inflate(d: &[u8]) -> Result<Option<Vec<u8>>> {
    let found = streams(d);
    if found.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(d.len().saturating_mul(4).min(MAX_INFLATED));
    out.extend_from_slice(FORM);
    let mut at = 0usize;
    let mut budget = MAX_INFLATED;
    let mut hits = 0usize;
    // Entries of one file share their settings: try the last ones first,
    // guided by RFC 1950 FLEVEL when available.
    let mut last = (6u8, 8u8);
    for s in &found {
        let start = s.offset as usize;
        let comp = &d[start..(s.offset + s.len) as usize];
        let Some((head, used, whole)) = zlib::inflate_head(comp, s.wrap, PROBE.min(budget)) else {
            continue;
        };
        let probed = if whole { &comp[..used] } else { comp };
        let tries = build_tries(last, s.wrap, comp, None, true);
        // The piece goes in with a blank header, filled in once a setting
        // checks out, and comes out again if none does.
        let mark = out.len();
        kept(&mut out, &d[at..start]);
        let header = out.len();
        out.extend_from_slice(&[INFLATED, 0, 0, (s.wrap == Wrap::Zlib) as u8]);
        out.extend_from_slice(&[0; 16]);
        let body = out.len();
        // A stream that fit in the probe is checked whole by it. A bigger one
        // is inflated once, on the first setting that gets past the probe, and
        // checked whole against each that does.
        let mut inflated = whole.then_some(used);
        if whole {
            out.extend_from_slice(&head);
        }
        let mut hit = None;
        for (l, m) in tries {
            if !zlib::starts_like(&head, whole, probed, l, m, s.wrap) {
                continue;
            }
            if whole {
                hit = Some((l, m));
                break;
            }
            if inflated.is_none() {
                match zlib::inflate_into(comp, s.wrap, budget, false, |p| out.extend_from_slice(p))
                {
                    Some((used, true)) => inflated = Some(used),
                    _ => break,
                }
            }
            let used = inflated.unwrap_or_default();
            if deflates_to(&out[body..], &comp[..used], l, m, s.wrap) {
                hit = Some((l, m));
                break;
            }
        }
        drop(head);
        let (Some((level, mem)), Some(used)) = (hit, inflated) else {
            out.truncate(mark);
            continue;
        };
        let raw_len = out.len() - body;
        out[header + 1] = level;
        out[header + 2] = mem;
        out[header + 4..header + 12].copy_from_slice(&(used as u64).to_le_bytes());
        out[header + 12..header + 20].copy_from_slice(&(raw_len as u64).to_le_bytes());
        last = (level, mem);
        budget -= raw_len;
        hits += 1;
        at = start + used;
    }
    if hits == 0 {
        return Ok(None);
    }
    kept(&mut out, &d[at..]);
    out.push(END);
    Ok(Some(out))
}

/// Inflates ZIP, GZIP, or embedded-zlib streams using classic `libz` fastpath
/// with optional `zthaw-preflate` fallback (`HDF2` format).
pub fn inflate_v2(d: &[u8], opts: InflateOpts) -> Result<Option<InflateV2Out>> {
    let t0 = Instant::now();
    let zip_list = zip::entries_v2(d);
    let mut flagged: Vec<(Stream, Option<u16>)> = if !zip_list.is_empty() {
        let mut v: Vec<(Stream, Option<u16>)> = zip_list
            .into_iter()
            .filter_map(|(offset, len, method, gp)| {
                let wrap = match method {
                    8 => Wrap::Raw,
                    0 if zlib_header(&d[offset as usize..(offset + len) as usize]) => Wrap::Zlib,
                    _ => return None,
                };
                let flags = (method == 8).then_some(gp);
                Some((Stream { offset, len, wrap }, flags))
            })
            .collect();
        v.sort_by_key(|(s, _)| s.offset);
        let mut end = 0u64;
        v.retain(|(s, _)| {
            let ok = s.offset >= end;
            if ok {
                end = s.offset + s.len;
            }
            ok
        });
        v
    } else {
        streams_v2(d, opts.max_inflated)
            .into_iter()
            .map(|s| (s, None))
            .collect()
    };

    if flagged.is_empty() {
        return Ok(None);
    }

    let mut out = Vec::with_capacity(d.len().saturating_mul(3).min(opts.max_inflated));
    out.extend_from_slice(FORM_V2);
    let mut at = 0usize;
    let mut budget = opts.max_inflated;
    let mut libz_streams = 0usize;
    let mut preflate_streams = 0usize;
    let mut hint_raw = opts.hint_raw;
    let mut hint_zlib = opts.hint_zlib;
    let mut raw_consec_fails = 0u8;
    let mut zlib_consec_fails = 0u8;
    let mut raw_libz_dead = false;
    let mut zlib_libz_dead = false;

    for (s, gp_flags) in flagged.drain(..) {
        if budget < 512 {
            break;
        }
        let start = s.offset as usize;
        let end = (s.offset + s.len) as usize;
        if start < at || end > d.len() {
            continue;
        }
        let comp = &d[start..end];
        if comp.len() < 32 {
            continue;
        }

        // In LIVE mode, reject streams whose header already declares slow level 7-9.
        if !opts.allow_slow {
            if s.wrap == Wrap::Zlib && comp.len() >= 2 && ((comp[1] >> 6) & 3) == 3 {
                continue;
            }
            if let Some(gp) = gp_flags {
                if ((gp >> 1) & 3) == 1 {
                    continue;
                }
            }
        }

        let is_zlib = s.wrap == Wrap::Zlib;
        let libz_dead = if is_zlib {
            zlib_libz_dead
        } else {
            raw_libz_dead
        };
        let last = if is_zlib {
            hint_zlib.unwrap_or((1, 8))
        } else {
            hint_raw.unwrap_or((6, 8))
        };

        let mut matched_libz = false;
        if !libz_dead {
            if let Some((head, used, whole)) = zlib::inflate_head(comp, s.wrap, PROBE.min(budget)) {
                let probed = if whole { &comp[..used] } else { comp };
                let tries = build_tries(last, s.wrap, comp, gp_flags, opts.allow_slow);
                let mark = out.len();
                kept(&mut out, &d[at..start]);
                let header = out.len();
                out.extend_from_slice(&[INFLATED, 0, 0, is_zlib as u8]);
                out.extend_from_slice(&[0; 16]);
                let body = out.len();
                let mut inflated = whole.then_some(used);
                if whole {
                    out.extend_from_slice(&head);
                }
                let mut hit = None;
                for (l, m) in tries {
                    if !zlib::starts_like(&head, whole, probed, l, m, s.wrap) {
                        continue;
                    }
                    if whole {
                        hit = Some((l, m));
                        break;
                    }
                    if inflated.is_none() {
                        match zlib::inflate_into(comp, s.wrap, budget, false, |p| {
                            out.extend_from_slice(p);
                        }) {
                            Some((u, true)) => inflated = Some(u),
                            _ => break,
                        }
                    }
                    let u = inflated.unwrap_or_default();
                    if deflates_to(&out[body..], &comp[..u], l, m, s.wrap) {
                        hit = Some((l, m));
                        break;
                    }
                }
                drop(head);

                if let (Some((level, mem)), Some(u)) = (hit, inflated) {
                    let raw_len = out.len() - body;
                    out[header + 1] = level;
                    out[header + 2] = mem;
                    out[header + 4..header + 12].copy_from_slice(&(u as u64).to_le_bytes());
                    out[header + 12..header + 20].copy_from_slice(&(raw_len as u64).to_le_bytes());
                    if is_zlib {
                        hint_zlib = Some((level, mem));
                        zlib_consec_fails = 0;
                    } else {
                        hint_raw = Some((level, mem));
                        raw_consec_fails = 0;
                    }
                    budget -= raw_len;
                    libz_streams += 1;
                    at = start + u;
                    matched_libz = true;
                } else {
                    out.truncate(mark);
                    if is_zlib {
                        zlib_consec_fails = zlib_consec_fails.saturating_add(1);
                        let lim = if hint_zlib.is_none() { 2 } else { 4 };
                        if zlib_consec_fails >= lim {
                            zlib_libz_dead = true;
                        }
                    } else {
                        raw_consec_fails = raw_consec_fails.saturating_add(1);
                        let lim = if hint_raw.is_none() { 2 } else { 4 };
                        if raw_consec_fails >= lim {
                            raw_libz_dead = true;
                        }
                    }
                }
            }
        }

        if matched_libz || !opts.allow_slow {
            continue;
        }

        // Preflate fallback operates strictly on the raw deflate span so zlib
        // headers and Adler-32 trailers stay verbatim in KEPT.
        let (raw_start, raw_end) = if is_zlib {
            if comp.len() < 16 {
                continue;
            }
            (start + 2, end - 4)
        } else {
            (start, end)
        };
        let raw_comp = &d[raw_start..raw_end];
        if raw_comp.len() < 512 {
            continue;
        }
        let cfg = PreflateConfig {
            max_chain_length: opts.preflate_chain_len,
            plain_text_limit: budget,
            verify_compression: false,
        };
        let Ok((res, plain)) = preflate_whole_deflate_stream(raw_comp, &cfg) else {
            continue;
        };
        let plain_bytes = plain.text();
        if res.compressed_size != raw_comp.len()
            || plain_bytes.len() < 512
            || plain_bytes.len() > budget
        {
            continue;
        }
        kept(&mut out, &d[at..raw_start]);
        out.push(PREFLATE);
        out.push(0); // bare raw deflate
        out.extend_from_slice(&(raw_comp.len() as u64).to_le_bytes());
        out.extend_from_slice(&(res.corrections.len() as u64).to_le_bytes());
        out.extend_from_slice(&(plain_bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(&res.corrections);
        out.extend_from_slice(plain_bytes);
        budget -= plain_bytes.len();
        preflate_streams += 1;
        at = raw_end;
    }

    if libz_streams + preflate_streams == 0 {
        return Ok(None);
    }
    kept(&mut out, &d[at..]);
    out.push(END);
    Ok(Some(InflateV2Out {
        form: out,
        hint_raw,
        hint_zlib,
        libz_streams,
        preflate_streams,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }))
}

fn kept(out: &mut Vec<u8>, bytes: &[u8]) {
    if !bytes.is_empty() {
        out.push(KEPT);
        out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(bytes);
    }
}

/// Whether zlib at `level`/`mem` turns `raw` back into exactly `comp`.
fn deflates_to(raw: &[u8], comp: &[u8], level: u8, mem: u8, wrap: Wrap) -> bool {
    let mut at = 0usize;
    let done = zlib::deflate(raw, level, mem, wrap, |piece| {
        let same = comp.get(at..at + piece.len()) == Some(piece);
        at += piece.len();
        same
    });
    matches!(done, Ok(true)) && at == comp.len()
}

/// Back from what [`inflate`] or [`inflate_v2`] made to the original bytes.
pub fn deflate(mut form: &[u8], out: &mut impl Write) -> Result<()> {
    let magic = take(&mut form, 4)?;
    let allow_v2 = match magic {
        m if m == FORM => false,
        m if m == FORM_V2 => true,
        _ => bail!("not an inflated form"),
    };
    loop {
        match take(&mut form, 1)?[0] {
            KEPT => {
                let n = take_len(&mut form)?;
                out.write_all(take(&mut form, n)?)?;
            }
            INFLATED => {
                let p = take(&mut form, 3)?;
                let wrap = match p[2] {
                    0 => Wrap::Raw,
                    1 => Wrap::Zlib,
                    w => bail!("unknown wrap {w}"),
                };
                let comp_len = take_len(&mut form)?;
                let n = take_len(&mut form)?;
                let raw = take(&mut form, n)?;
                let mut wrote = 0usize;
                let mut failed = None;
                zlib::deflate(raw, p[0], p[1], wrap, |piece| {
                    wrote += piece.len();
                    if wrote > comp_len {
                        return false;
                    }
                    match out.write_all(piece) {
                        Ok(()) => true,
                        Err(e) => {
                            failed = Some(e);
                            false
                        }
                    }
                })?;
                if let Some(e) = failed {
                    return Err(e.into());
                }
                ensure!(
                    wrote == comp_len,
                    "deflated back to {wrote} bytes, not {comp_len}"
                );
            }
            PREFLATE if allow_v2 => {
                let wrap = take(&mut form, 1)?[0];
                ensure!(wrap == 0, "unsupported preflate wrap {wrap}");
                let comp_len = take_len(&mut form)?;
                let recon_len = take_len(&mut form)?;
                let raw_len = take_len(&mut form)?;
                let recon = take(&mut form, recon_len)?;
                let raw = take(&mut form, raw_len)?;
                let comp = recreate_whole_deflate_stream(raw, recon)
                    .map_err(|e| anyhow::anyhow!("preflate recreate failed: {e:?}"))?;
                ensure!(
                    comp.len() == comp_len,
                    "preflate recreated {} bytes, not {comp_len}",
                    comp.len()
                );
                out.write_all(&comp)?;
            }
            END => return Ok(()),
            t => bail!("unknown piece {t}"),
        }
    }
}

fn take<'a>(d: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    ensure!(d.len() >= n, "cut short");
    let (head, rest) = d.split_at(n);
    *d = rest;
    Ok(head)
}

fn take_len(d: &mut &[u8]) -> Result<usize> {
    let b = take(d, 8)?;
    usize::try_from(u64::from_le_bytes(b.try_into()?)).context("length")
}

/// The most an inflated form of a `file_len`-byte file can take: the file,
/// what its streams inflate to, and a piece header for each of them.
pub fn max_form_len(file_len: u64) -> u64 {
    file_len
        .saturating_mul(2)
        .saturating_add(MAX_INFLATED as u64 + 64)
}

pub fn max_form_len_v2(file_len: u64) -> u64 {
    file_len
        .saturating_mul(2)
        .saturating_add(MAX_INFLATED_V2 as u64 + 64)
}

// ---- the patch blob
//
// "HDP1" (or "HDP2" for v2), u32 stream count, then per stream of the base:
// u64 offset, u64 length, wrap; then the zstd frame. The restoring side
// rebuilds the base's reference from these without searching for anything.

const BLOB: &[u8; 4] = b"HDP1";
const BLOB_V2: &[u8; 4] = b"HDP2";

pub fn pack(base_streams: &[Stream], frame: &[u8]) -> Vec<u8> {
    pack_with_magic(BLOB, base_streams, frame)
}

pub fn pack_v2(base_streams: &[Stream], frame: &[u8]) -> Vec<u8> {
    pack_with_magic(BLOB_V2, base_streams, frame)
}

fn pack_with_magic(magic: &[u8; 4], base_streams: &[Stream], frame: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + base_streams.len() * 17 + frame.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&(base_streams.len() as u32).to_le_bytes());
    for s in base_streams {
        out.extend_from_slice(&s.offset.to_le_bytes());
        out.extend_from_slice(&s.len.to_le_bytes());
        out.push((s.wrap == Wrap::Zlib) as u8);
    }
    out.extend_from_slice(frame);
    out
}

/// The base's streams and the zstd frame of a patch blob (`HDP1` or `HDP2`).
pub fn unpack(mut blob: &[u8]) -> Result<(Vec<Stream>, &[u8])> {
    let magic = take(&mut blob, 4)?;
    ensure!(magic == BLOB || magic == BLOB_V2, "not an inflated patch");
    let n = u32::from_le_bytes(take(&mut blob, 4)?.try_into()?) as usize;
    ensure!(n <= blob.len() / 17, "more streams than the blob holds");
    let mut streams = Vec::with_capacity(n);
    for _ in 0..n {
        let offset = u64::from_le_bytes(take(&mut blob, 8)?.try_into()?);
        let len = u64::from_le_bytes(take(&mut blob, 8)?.try_into()?);
        let wrap = match take(&mut blob, 1)?[0] {
            0 => Wrap::Raw,
            1 => Wrap::Zlib,
            w => bail!("unknown wrap {w}"),
        };
        streams.push(Stream { offset, len, wrap });
    }
    Ok((streams, blob))
}

pub fn zlib_version() -> String {
    zlib::version()
}

#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::*;

    pub fn deflated(raw: &[u8], level: u8, mem: u8, wrap: Wrap) -> Vec<u8> {
        let mut out = Vec::new();
        zlib::deflate(raw, level, mem, wrap, |p| {
            out.extend_from_slice(p);
            true
        })
        .unwrap();
        out
    }

    /// A zip by hand: (name, method, data as stored).
    pub fn zip_of(entries: &[(&str, u16, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dir = Vec::new();
        for (name, method, data) in entries {
            let offset = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0; 2]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            dir.extend_from_slice(b"PK\x01\x02");
            dir.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            dir.extend_from_slice(&method.to_le_bytes());
            dir.extend_from_slice(&[0; 8]);
            dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
            dir.extend_from_slice(&[0; 4]);
            dir.extend_from_slice(&(name.len() as u16).to_le_bytes());
            dir.extend_from_slice(&[0; 12]);
            dir.extend_from_slice(&offset.to_le_bytes());
            dir.extend_from_slice(name.as_bytes());
        }
        let cd = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd.to_le_bytes());
        out.extend_from_slice(&[0; 2]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{deflated, zip_of};
    use super::*;

    fn text(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed;
        let words = [
            &b"fleet "[..],
            b"planet ",
            b"empire ",
            b"= { ",
            b"} ",
            b"\n\t",
        ];
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            out.extend_from_slice(words[(x >> 16) as usize % words.len()]);
            out.extend_from_slice((x >> 20).to_string().as_bytes());
        }
        out.truncate(len);
        out
    }

    /// One stored deflate block: valid, and no level from 1 to 9 makes it.
    fn stored_block(raw: &[u8]) -> Vec<u8> {
        let mut out = vec![1];
        out.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
        out.extend_from_slice(raw);
        out
    }

    fn save(seed: u32) -> Vec<u8> {
        zip_of(&[
            ("meta", 8, deflated(&text(4_000, seed), 6, 8, Wrap::Raw)),
            (
                "gamestate",
                8,
                deflated(&text(300_000, seed + 1), 9, 9, Wrap::Raw),
            ),
            (
                "level.dat0",
                0,
                deflated(&text(200_000, seed + 2), 1, 8, Wrap::Zlib),
            ),
            ("odd", 8, stored_block(&text(3_000, seed + 3))),
            ("readme", 0, b"plain".to_vec()),
        ])
    }

    #[test]
    fn a_zip_deflates_back_bit_for_bit() {
        let zip = save(1);
        let s = streams(&zip);
        assert_eq!(
            s.len(),
            4,
            "three deflated entries and one zlib inside a stored one"
        );
        let form = inflate(&zip).unwrap().unwrap();
        assert!(form.len() > 400_000, "inflated: {} bytes", form.len());
        let mut back = Vec::new();
        deflate(&form, &mut back).unwrap();
        assert_eq!(back, zip);
    }

    #[test]
    fn a_stream_zlib_cant_redo_stays_deflated() {
        let raw = text(3_000, 9);
        let zip = zip_of(&[("odd", 8, stored_block(&raw))]);
        assert_eq!(streams(&zip).len(), 1);
        assert_eq!(inflate(&zip).unwrap(), None);
        // The reference still inflates it: nothing there has to deflate back.
        let mut r = Vec::new();
        reference(&zip, &streams(&zip), &mut r).unwrap();
        assert!(r.windows(raw.len()).any(|w| w == raw));
    }

    #[test]
    fn what_isnt_a_zip_has_no_streams() {
        assert!(streams(b"just a save").is_empty());
        assert_eq!(inflate(&text(10_000, 3)).unwrap(), None);
        let mut cut = save(1);
        cut.truncate(cut.len() - 30);
        assert!(streams(&cut).is_empty(), "no central directory, no streams");
    }

    #[test]
    fn a_bomb_stops_at_the_budget() {
        let bomb = deflated(&vec![0u8; 8 << 20], 9, 9, Wrap::Raw);
        assert!(zlib::inflate(&bomb, Wrap::Raw, 1 << 20).is_none());
        assert_eq!(
            zlib::inflate(&bomb, Wrap::Raw, 8 << 20).unwrap().0.len(),
            8 << 20
        );
    }

    #[test]
    fn a_damaged_form_fails_instead_of_writing_junk() {
        let form = inflate(&save(2)).unwrap().unwrap();
        assert!(deflate(&form[..form.len() - 1], &mut Vec::new()).is_err());
        let mut bent = form.clone();
        let at = bent.len() / 2;
        bent[at] ^= 0xFF;
        let mut back = Vec::new();
        if deflate(&bent, &mut back).is_ok() {
            assert_ne!(back, save(2));
        }
    }

    #[test]
    fn a_stream_table_from_outside_is_checked() {
        let zip = save(1);
        let bad = |offset: u64, len: u64| {
            reference(
                &zip,
                &[Stream {
                    offset,
                    len,
                    wrap: Wrap::Raw,
                }],
                &mut Vec::new(),
            )
        };
        assert!(bad(u64::MAX - 5, 10).is_err());
        assert!(bad(10, zip.len() as u64).is_err());
        assert!(bad(zip.len() as u64 + 1, 0).is_err());
    }

    #[test]
    fn a_blob_carries_the_base_streams() {
        let s = streams(&save(1));
        let blob = pack(&s, b"frame");
        let (got, frame) = unpack(&blob).unwrap();
        assert_eq!((got, frame), (s, &b"frame"[..]));
        assert!(unpack(&blob[..10]).is_err());
        assert!(unpack(b"zstd frame").is_err());
    }

    /// zlib's output for fixed settings, from Python's zlib 1.3.1. If a libz-sys
    /// bump changes it, every inflated patch already stored stops restoring.
    #[test]
    fn zlib_still_deflates_the_same() {
        use std::fmt::Write as _;
        // Three times the piece `zlib::deflate` feeds, so the pieces are tested too.
        let raw = text(3 << 20, 42);
        let digest = |b: &[u8]| {
            // FNV-1a: enough to tell outputs apart, and no hash crate for it.
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for &x in b {
                h = (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3);
            }
            let mut s = String::new();
            let _ = write!(s, "{h:016x}");
            s
        };
        let got: Vec<String> = [(6, 8, Wrap::Raw), (9, 9, Wrap::Raw), (1, 8, Wrap::Zlib)]
            .iter()
            .map(|&(l, m, w)| digest(&deflated(&raw, l, m, w)))
            .collect();
        assert_eq!(got, GOLDEN, "zlib {}", zlib_version());
    }

    const GOLDEN: [&str; 3] = ["b60bd44ad84c56e9", "5bc6177131aeee60", "c2bdbda8e52a17c8"];

    #[test]
    fn hdf2_handles_embedded_zlib_gzip_and_preflate_fallback() {
        // 1. Custom container with embedded zlib stream.
        let payload = text(80_000, 11);
        let z = deflated(&payload, 6, 8, Wrap::Zlib);
        let mut embedded = Vec::new();
        embedded.extend_from_slice(b"CUST0001\x00\x00\x00\x10\xaa\xbb\xcc\xdd");
        embedded.extend_from_slice(&z);
        embedded.extend_from_slice(b"TAIL_END");
        assert!(has_embedded_streams(&embedded));
        let st = streams_v2(&embedded, MAX_INFLATED_V2);
        assert_eq!(st.len(), 1);
        let res = inflate_v2(&embedded, InflateOpts::default())
            .unwrap()
            .unwrap();
        assert_eq!(res.libz_streams, 1);
        assert_eq!(res.preflate_streams, 0);
        let mut back = Vec::new();
        deflate(&res.form, &mut back).unwrap();
        assert_eq!(back, embedded);

        // 2. Non-standard deflate stream (stored block) falls back to preflate in BG,
        // and is skipped cleanly in LIVE mode.
        let raw_odd = text(4_000, 22);
        let zip_odd = zip_of(&[("odd", 8, stored_block(&raw_odd))]);
        let live_opts = InflateOpts {
            allow_slow: false,
            ..InflateOpts::default()
        };
        assert!(inflate_v2(&zip_odd, live_opts).unwrap().is_none());
        let bg_res = inflate_v2(&zip_odd, InflateOpts::default())
            .unwrap()
            .unwrap();
        assert_eq!(bg_res.preflate_streams, 1);
        let mut back_odd = Vec::new();
        deflate(&bg_res.form, &mut back_odd).unwrap();
        assert_eq!(back_odd, zip_odd);

        // 3. GZIP container round-trips bit-exact.
        let mut gz = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
        gz.extend_from_slice(&deflated(&payload, 1, 8, Wrap::Raw));
        gz.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
        let gz_res = inflate_v2(&gz, InflateOpts::default()).unwrap().unwrap();
        assert_eq!(gz_res.libz_streams, 1);
        let mut back_gz = Vec::new();
        deflate(&gz_res.form, &mut back_gz).unwrap();
        assert_eq!(back_gz, gz);
    }

    #[test]
    fn lepton_rejects_non_jpeg_cleanly() {
        assert!(!is_jpeg_head(b"not a jpeg"));
        assert_eq!(encode_lepton_jpeg(b"not a jpeg").unwrap(), None);
        assert!(decode_lepton_jpeg(b"junk", 1024).is_err());
    }

    fn make_png(
        width: u32,
        height: u32,
        color_type: u8,
        filter: u8,
        extra_chunk: &[u8],
    ) -> Vec<u8> {
        let bpp = match color_type {
            0 => 1usize,
            2 => 3,
            4 => 2,
            6 => 4,
            _ => unreachable!(),
        };
        let stride = width as usize * bpp;
        let mut scanlines = Vec::with_capacity(height as usize * (stride + 1));
        for y in 0..height as usize {
            scanlines.push(filter);
            for x in 0..stride {
                let v = ((x * 3 + y * 5) & 0xff) as u8;
                scanlines.push(v);
            }
        }
        let idat = deflated(&scanlines, 6, 8, Wrap::Zlib);

        fn push_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], body: &[u8]) {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(ctype);
            out.extend_from_slice(body);
            let crc = zlib::crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        }

        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&height.to_be_bytes());
        ihdr[8] = 8;
        ihdr[9] = color_type;
        push_chunk(&mut png, b"IHDR", &ihdr);
        if !extra_chunk.is_empty() {
            push_chunk(&mut png, b"faTh", extra_chunk);
        }
        // Split IDAT across two chunks to cover multi-IDAT reassembly.
        let mid = idat.len() / 2;
        push_chunk(&mut png, b"IDAT", &idat[..mid]);
        push_chunk(&mut png, b"IDAT", &idat[mid..]);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn v3_container_round_trips_png_gzip_sync_flush_and_deep_zlib() {
        let mut hints = v3_container::DeflateHints::default();
        let opts = v3_container::V3ContainerOpts::default();

        // 1. PNG across color types 0/2/4/6 and filters 0..=4 with ancillary chunk.
        let extra = text(4_096, 77);
        for &ct in &[0u8, 2, 4, 6] {
            for filter in 0u8..=4 {
                let png = make_png(64, 48, ct, filter, &extra);
                hints.begin_file();
                let c = v3_container::try_container_v3(&png, opts, &mut hints).unwrap();
                let packed = v3::encode_v3_container(&c.data, 5).unwrap();
                let back = v3::decode_v3_standalone(&packed, png.len()).unwrap();
                assert_eq!(back, png, "PNG ct={ct} filter={filter}");
            }
        }

        // 2. Embedded GZIP past a binary header.
        let payload = text(40_000, 33);
        let mut gz_wrap = vec![0x00u8; 64];
        gz_wrap.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff]);
        gz_wrap.extend_from_slice(&deflated(&payload, 6, 8, Wrap::Raw));
        gz_wrap.extend_from_slice(&zlib::crc32(&payload).to_le_bytes());
        gz_wrap.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        gz_wrap.extend_from_slice(b"END_GZIP");
        hints.begin_file();
        let c = v3_container::try_container_v3(&gz_wrap, opts, &mut hints).unwrap();
        let packed = v3::encode_v3_container(&c.data, 5).unwrap();
        let back = v3::decode_v3_standalone(&packed, gz_wrap.len()).unwrap();
        assert_eq!(back, gz_wrap);

        // 3. Deep embedded zlib past 200 KiB binary header.
        let mut deep = vec![0x00u8; 200 * 1024];
        deep[..16].copy_from_slice(b"SQLite format 3\x00");
        deep.extend_from_slice(&deflated(&payload, 6, 8, Wrap::Zlib));
        deep.extend_from_slice(b"TAIL");
        let found = streams_v2(&deep, MAX_INFLATED_V2);
        assert_eq!(found.len(), 1);
        hints.begin_file();
        let c = v3_container::try_container_v3(&deep, opts, &mut hints).unwrap();
        let packed = v3::encode_v3_container(&c.data, 5).unwrap();
        let back = v3::decode_v3_standalone(&packed, deep.len()).unwrap();
        assert_eq!(back, deep);

        // 4. Whole Z_SYNC_FLUSH stream (78 9c ... 00 00 ff ff without final block).
        let raw_plain = text(12_000, 91);
        // Stored non-final block followed by an empty sync-flush block (00 00 ff ff).
        let mut sf = vec![0x78, 0x9c];
        let mut rem = raw_plain.as_slice();
        while !rem.is_empty() {
            let take = rem.len().min(4096);
            sf.push(0x00); // BFINAL=0, BTYPE=00 (stored)
            sf.extend_from_slice(&(take as u16).to_le_bytes());
            sf.extend_from_slice(&(!(take as u16)).to_le_bytes());
            sf.extend_from_slice(&rem[..take]);
            rem = &rem[take..];
        }
        sf.extend_from_slice(&[0x00, 0x00, 0x00, 0xff, 0xff]);
        hints.begin_file();
        let c = v3_container::try_container_v3(&sf, opts, &mut hints).unwrap();
        let packed = v3::encode_v3_container(&c.data, 5).unwrap();
        let back = v3::decode_v3_standalone(&packed, sf.len()).unwrap();
        assert_eq!(back, sf);

        // 5. Whole headerless raw deflate stream (exact EOF, 0 trailing bytes).
        let raw_def_plain = text(16_000, 123);
        let raw_def = deflated(&raw_def_plain, 6, 8, Wrap::Raw);
        hints.begin_file();
        let c = v3_container::try_container_v3(&raw_def, opts, &mut hints).unwrap();
        let packed = v3::encode_v3_container(&c.data, 5).unwrap();
        let back = v3::decode_v3_standalone(&packed, raw_def.len()).unwrap();
        assert_eq!(back, raw_def);

        // 6. Deep small embedded zlib past a 1 MiB binary prefix (Fallout 4 layout).
        let mut fo4 = vec![0x00u8; 1024 * 1024];
        fo4[..12].copy_from_slice(b"FO4_SAVEGAME");
        let small_chunk = text(300, 55);
        fo4.extend_from_slice(&deflated(&small_chunk, 6, 8, Wrap::Zlib));
        fo4.extend_from_slice(b"END");
        hints.begin_file();
        let c = v3_container::try_container_v3(&fo4, opts, &mut hints).unwrap();
        let packed = v3::encode_v3_container(&c.data, 5).unwrap();
        let back = v3::decode_v3_standalone(&packed, fo4.len()).unwrap();
        assert_eq!(back, fo4);
    }

    #[test]
    fn struct_bin_detects_and_round_trips_all_modes() {
        let mut data = Vec::with_capacity(64 * 1024);
        // 32-byte records: monotonic u32, slowly varying i16, constant tags.
        for r in 0u32..2048 {
            data.extend_from_slice(&(1000u32.wrapping_add(r * 7)).to_le_bytes());
            data.extend_from_slice(&(r as i16 * 3).to_le_bytes());
            data.extend_from_slice(&[0x10, 0x20]);
            data.extend_from_slice(&(r as u64 * 13).to_le_bytes());
            data.extend_from_slice(&[0xaa; 16]);
        }
        let (params, xformed) = struct_bin::try_detect_struct_bin_guarded(&data, None).unwrap();
        let packed = v3::encode_v3_struct_bin(&xformed, params, 5).unwrap();
        let plain_z = zstd::bulk::compress(&data, 5).unwrap();
        assert!(
            packed.len() < plain_z.len(),
            "struct-bin {} should beat plain zstd {}",
            packed.len(),
            plain_z.len()
        );
        let back = v3::decode_v3_standalone(&packed, data.len()).unwrap();
        assert_eq!(back, data);

        // Verify every supported mode and phase round-trips.
        for &(mode, stride, phase) in &[
            (0, 16, 0),
            (1, 16, 0),
            (2, 16, 1),
            (6, 16, 1),
            (3, 16, 2),
            (7, 16, 2),
            (4, 16, 3),
            (8, 16, 3),
        ] {
            let p = struct_bin::StructBinParams {
                mode,
                stride,
                phase,
            };
            let fwd = struct_bin::apply_struct_bin(&data, p);
            let inv = struct_bin::invert_struct_bin(&fwd, p).unwrap();
            assert_eq!(inv, data, "mode={mode} stride={stride} phase={phase}");
        }
    }

    #[test]
    fn v3_patch_round_trips_container_struct_bin_and_delta5() {
        // 1. PNG container patch (including ancillary faTh chunk diff) via ZstdPatch.
        let extra1 = text(8_000, 101);
        let mut extra2 = extra1.clone();
        extra2[500..540].fill(b'Z');
        let png1 = make_png(96, 64, 6, 4, &extra1);
        let png2 = make_png(96, 64, 6, 4, &extra2);

        let mut hints = v3_container::DeflateHints::default();
        let opts = v3_container::V3ContainerOpts::default();
        let c2 = v3_container::try_container_v3(&png2, opts, &mut hints).unwrap();
        let (base_ref, base_recipe) = v3_container::build_container_base_ref(
            &png1,
            MAX_INFLATED_V2,
            true,
            c2.used_png_planar,
        )
        .unwrap();
        let zp = v3::zstd_patch_make(&base_ref, &c2.data, 5).unwrap();
        let patch_blob = v3::pack_v3_patch(
            c2.data.len(),
            v3::TargetTransform::V3Container,
            &v3::BaseRecipe::Container(base_recipe),
            v3::DeltaCodec::ZstdPatch,
            &zp,
        );
        let rebuilt = v3::apply_v3_patch(&png1, &patch_blob, png2.len()).unwrap();
        assert_eq!(rebuilt, png2);
        assert!(patch_blob.len() * 2 < png2.len());

        // 2. Delta5 WholeAdd patch on dense in-place byte tweaks (every 5th byte +1).
        let mut x = 0x1234_5678_9abc_def0u64;
        let base_rand: Vec<u8> = (0..65_536)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                (x >> 33) as u8
            })
            .collect();
        let mut target_rand = base_rand.clone();
        for i in (0..target_rand.len()).step_by(5) {
            target_rand[i] = target_rand[i].wrapping_add(1);
        }
        let wa = delta5::try_whole_add_delta(&base_rand, &target_rand, 6)
            .unwrap()
            .unwrap();
        assert!(
            wa.len() < 1024,
            "WholeAdd should crush regular tweaks: {}",
            wa.len()
        );
        let p_wa = v3::pack_v3_patch(
            target_rand.len(),
            v3::TargetTransform::None,
            &v3::BaseRecipe::Raw,
            v3::DeltaCodec::Delta5,
            &wa,
        );
        assert_eq!(
            v3::apply_v3_patch(&base_rand, &p_wa, target_rand.len()).unwrap(),
            target_rand
        );

        // 3. Delta5 anchor delta on shifted + edited buffer.
        let mut shifted = vec![0x42u8; 320];
        shifted.extend_from_slice(&base_rand);
        shifted[10_000..10_050].fill(0x99);
        let d5 = delta5::encode_anchor_delta(&base_rand, &shifted, 5).unwrap();
        let p_d5 = v3::pack_v3_patch(
            shifted.len(),
            v3::TargetTransform::None,
            &v3::BaseRecipe::Raw,
            v3::DeltaCodec::Delta5,
            &d5,
        );
        assert_eq!(
            v3::apply_v3_patch(&base_rand, &p_d5, shifted.len()).unwrap(),
            shifted
        );

        // 4. Cap enforcement rejects oversized target.
        assert!(v3::apply_v3_patch(&base_rand, &p_d5, 1024).is_err());
    }
}
