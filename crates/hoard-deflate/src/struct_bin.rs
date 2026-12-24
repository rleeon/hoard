//! Guarded auto-stride transform for structured binary saves.
//!
//! Detects periodic record strides (2..=64 plus 72, 80, 96, 128), applies
//! byte or little-endian 16/32/64-bit inter-record deltas with optional zigzag
//! coding, and transposes columns so zstd sees uniform byte planes.

use anyhow::{bail, ensure, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructBinParams {
    pub mode: u8,
    pub stride: u8,
    pub phase: u8,
}

impl StructBinParams {
    pub fn validate(self) -> Result<()> {
        ensure!(
            self.stride >= 2,
            "invalid struct-bin stride {}",
            self.stride
        );
        ensure!(
            matches!(self.mode, 0 | 1 | 2 | 3 | 4 | 6 | 7 | 8),
            "invalid struct-bin mode {}",
            self.mode
        );
        Ok(())
    }
}

pub fn looks_text_like(data: &[u8]) -> bool {
    let n = data.len().min(4096);
    if n < 16 {
        return false;
    }
    let mut printable = 0usize;
    for &b in &data[..n] {
        if b == 0 {
            return false;
        }
        if (32..=126).contains(&b) || b == 9 || b == 10 || b == 13 || b >= 0x80 {
            printable += 1;
        }
    }
    printable * 100 >= n * 92
}

fn shannon_entropy(chunk: &[u8]) -> f64 {
    if chunk.is_empty() {
        return 0.0;
    }
    let mut counts = [0u32; 256];
    for &b in chunk {
        counts[b as usize] += 1;
    }
    let inv = 1.0 / (chunk.len() as f64);
    let mut ent = 0.0f64;
    for &c in &counts {
        if c > 0 {
            let p = (c as f64) * inv;
            ent -= p * p.log2();
        }
    }
    ent
}

#[inline]
fn zz16(v: i16) -> u16 {
    ((v << 1) ^ (v >> 15)) as u16
}

#[inline]
fn unzz16(v: u16) -> i16 {
    ((v >> 1) as i16) ^ (-((v & 1) as i16))
}

#[inline]
fn zz32(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

#[inline]
fn unzz32(v: u32) -> i32 {
    ((v >> 1) as i32) ^ (-((v & 1) as i32))
}

#[inline]
fn zz64(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

#[inline]
fn unzz64(v: u64) -> i64 {
    ((v >> 1) as i64) ^ (-((v & 1) as i64))
}

// ---- forward and inverse transforms

pub fn apply_struct_bin(data: &[u8], params: StructBinParams) -> Vec<u8> {
    let s = params.stride as usize;
    let p = (params.phase as usize).min(data.len());
    if s < 2 || data.len() < p + s * 2 {
        return data.to_vec();
    }
    let body = &data[p..];
    let nrec = body.len() / s;
    let blen = nrec * s;
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..p]);

    let mut work = vec![0u8; blen];
    match params.mode {
        0 => work.copy_from_slice(&body[..blen]),
        1 => {
            work[..s].copy_from_slice(&body[..s]);
            for i in s..blen {
                work[i] = body[i].wrapping_sub(body[i - s]);
            }
        }
        2 | 6 if s.is_multiple_of(2) => {
            let zz = params.mode == 6;
            work[..s].copy_from_slice(&body[..s]);
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let a = u16::from_le_bytes([body[cur + o], body[cur + o + 1]]);
                    let b = u16::from_le_bytes([body[prev + o], body[prev + o + 1]]);
                    let d = a.wrapping_sub(b);
                    let u = if zz { zz16(d as i16) } else { d };
                    work[cur + o..cur + o + 2].copy_from_slice(&u.to_le_bytes());
                    o += 2;
                }
            }
        }
        3 | 7 if s.is_multiple_of(4) => {
            let zz = params.mode == 7;
            work[..s].copy_from_slice(&body[..s]);
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let a = u32::from_le_bytes(body[cur + o..cur + o + 4].try_into().unwrap());
                    let b = u32::from_le_bytes(body[prev + o..prev + o + 4].try_into().unwrap());
                    let d = a.wrapping_sub(b);
                    let u = if zz { zz32(d as i32) } else { d };
                    work[cur + o..cur + o + 4].copy_from_slice(&u.to_le_bytes());
                    o += 4;
                }
            }
        }
        4 | 8 if s.is_multiple_of(8) => {
            let zz = params.mode == 8;
            work[..s].copy_from_slice(&body[..s]);
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let a = u64::from_le_bytes(body[cur + o..cur + o + 8].try_into().unwrap());
                    let b = u64::from_le_bytes(body[prev + o..prev + o + 8].try_into().unwrap());
                    let d = a.wrapping_sub(b);
                    let u = if zz { zz64(d as i64) } else { d };
                    work[cur + o..cur + o + 8].copy_from_slice(&u.to_le_bytes());
                    o += 8;
                }
            }
        }
        _ => work.copy_from_slice(&body[..blen]),
    }

    out.resize(p + blen, 0);
    for col in 0..s {
        let plane = p + col * nrec;
        for r in 0..nrec {
            out[plane + r] = work[r * s + col];
        }
    }
    out.extend_from_slice(&body[blen..]);
    out
}

pub fn invert_struct_bin(data: &[u8], params: StructBinParams) -> Result<Vec<u8>> {
    params.validate()?;
    let s = params.stride as usize;
    let p = (params.phase as usize).min(data.len());
    if s < 2 || data.len() < p + s * 2 {
        return Ok(data.to_vec());
    }
    let body = &data[p..];
    let nrec = body.len() / s;
    let blen = nrec * s;
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..p]);

    let mut work = vec![0u8; blen];
    for col in 0..s {
        let plane = col * nrec;
        for r in 0..nrec {
            work[r * s + col] = body[plane + r];
        }
    }

    match params.mode {
        0 => {}
        1 => {
            for i in s..blen {
                work[i] = work[i].wrapping_add(work[i - s]);
            }
        }
        2 | 6 if s.is_multiple_of(2) => {
            let zz = params.mode == 6;
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let u = u16::from_le_bytes([work[cur + o], work[cur + o + 1]]);
                    let a = if zz { unzz16(u) as u16 } else { u };
                    let b = u16::from_le_bytes([work[prev + o], work[prev + o + 1]]);
                    work[cur + o..cur + o + 2].copy_from_slice(&a.wrapping_add(b).to_le_bytes());
                    o += 2;
                }
            }
        }
        3 | 7 if s.is_multiple_of(4) => {
            let zz = params.mode == 7;
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let u = u32::from_le_bytes(work[cur + o..cur + o + 4].try_into().unwrap());
                    let a = if zz { unzz32(u) as u32 } else { u };
                    let b = u32::from_le_bytes(work[prev + o..prev + o + 4].try_into().unwrap());
                    work[cur + o..cur + o + 4].copy_from_slice(&a.wrapping_add(b).to_le_bytes());
                    o += 4;
                }
            }
        }
        4 | 8 if s.is_multiple_of(8) => {
            let zz = params.mode == 8;
            for r in 1..nrec {
                let cur = r * s;
                let prev = cur - s;
                let mut o = 0;
                while o < s {
                    let u = u64::from_le_bytes(work[cur + o..cur + o + 8].try_into().unwrap());
                    let a = if zz { unzz64(u) as u64 } else { u };
                    let b = u64::from_le_bytes(work[prev + o..prev + o + 8].try_into().unwrap());
                    work[cur + o..cur + o + 8].copy_from_slice(&a.wrapping_add(b).to_le_bytes());
                    o += 8;
                }
            }
        }
        m => bail!("incompatible struct-bin mode {m} for stride {s}"),
    }

    out.extend_from_slice(&work);
    out.extend_from_slice(&body[blen..]);
    Ok(out)
}

// ---- guarded detector

/// Detects structured record strides, checking `cached_hint` first and
/// requiring at least a 5% sample zstd reduction before transforming the full file.
pub fn try_detect_struct_bin_guarded(
    data: &[u8],
    cached_hint: Option<StructBinParams>,
) -> Option<(StructBinParams, Vec<u8>)> {
    if data.len() < 4096 || data.len() > 32 * 1024 * 1024 || looks_text_like(data) {
        return None;
    }
    let sample_len = data.len().min(32 * 1024);
    let base_sample_off = if data.len() > sample_len * 2 {
        data.len() / 3
    } else if data.len() > sample_len {
        data.len() - sample_len
    } else {
        0
    };
    let sample = &data[base_sample_off..base_sample_off + sample_len];
    let raw_ent = shannon_entropy(sample);
    if raw_ent > 7.95 {
        return None;
    }
    let raw_z = zstd::bulk::compress(sample, 1).ok()?.len();

    // Fast path: try the format's previously winning parameters first.
    if let Some(hp) = cached_hint {
        let s = hp.stride as usize;
        if s >= 2 && data.len() >= s * 4 {
            let aligned_off = (base_sample_off / s) * s;
            let s_end = (aligned_off + sample_len).min(data.len());
            if s_end - aligned_off >= s * 4 {
                let s_slice = &data[aligned_off..s_end];
                let s_raw_z = if aligned_off == base_sample_off && s_end - aligned_off == sample_len
                {
                    raw_z
                } else {
                    zstd::bulk::compress(s_slice, 1).ok()?.len()
                };
                let cand = apply_struct_bin(s_slice, hp);
                if let Ok(cz) = zstd::bulk::compress(&cand, 1) {
                    if cz.len() * 100 < s_raw_z * 95 {
                        let full = apply_struct_bin(data, hp);
                        return Some((hp, full));
                    }
                }
            }
        }
    }

    const EXTRA_STRIDES: &[usize] = &[72, 80, 96, 128];
    let probe_len = sample.len().min(12 * 1024);
    let probe = &sample[..probe_len];
    let mut scored: Vec<(f64, usize)> = Vec::with_capacity(68);
    for s in (2usize..=64).chain(EXTRA_STRIDES.iter().copied()) {
        if probe.len() < s * 16 {
            continue;
        }
        let mut diff_counts = [0u32; 256];
        let mut n = 0usize;
        let step = if probe.len() >= 12000 { 2 } else { 1 };
        let mut i = s;
        while i < probe.len() {
            diff_counts[probe[i].wrapping_sub(probe[i - s]) as usize] += 1;
            n += 1;
            i += step;
        }
        let inv = 1.0 / (n.max(1) as f64);
        let mut dent = 0.0f64;
        for &c in &diff_counts {
            if c > 0 {
                let p = (c as f64) * inv;
                dent -= p * p.log2();
            }
        }
        let check_cols = s.min(4);
        let cstep = (s / check_cols).max(1);
        let mut col_ent = 0.0f64;
        let mut cols_done = 0usize;
        for col in (0..s).step_by(cstep).take(check_cols) {
            let mut cc = [0u32; 256];
            let mut cn = 0usize;
            let mut j = col;
            while j < probe.len() {
                cc[probe[j] as usize] += 1;
                cn += 1;
                j += s;
            }
            let cinv = 1.0 / (cn.max(1) as f64);
            let mut e = 0.0f64;
            for &c in &cc {
                if c > 0 {
                    let p = (c as f64) * cinv;
                    e -= p * p.log2();
                }
            }
            col_ent += e;
            cols_done += 1;
        }
        if cols_done > 0 {
            col_ent /= cols_done as f64;
        }
        let score = dent.min(col_ent);
        if score + 0.35 < raw_ent {
            scored.push((score, s));
        }
    }
    if scored.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut best_ratio = 1.0f64;
    let mut best_params: Option<StructBinParams> = None;
    for &(_, s) in scored.iter().take(3) {
        let aligned_off = (base_sample_off / s) * s;
        let s_end = (aligned_off + sample_len).min(data.len());
        if s_end - aligned_off < s * 4 {
            continue;
        }
        let s_slice = &data[aligned_off..s_end];
        let s_raw_z = if aligned_off == base_sample_off && s_end - aligned_off == sample_len {
            raw_z
        } else {
            zstd::bulk::compress(s_slice, 1).ok()?.len()
        };
        if s_raw_z == 0 {
            continue;
        }
        let mut modes: Vec<u8> = vec![0, 1];
        if s % 2 == 0 {
            modes.push(6);
        }
        if s % 4 == 0 {
            modes.push(7);
        }
        if s % 8 == 0 {
            modes.push(8);
        }
        for mode in modes {
            let p = StructBinParams {
                mode,
                stride: s as u8,
                phase: 0,
            };
            let cand = apply_struct_bin(s_slice, p);
            if let Ok(cz) = zstd::bulk::compress(&cand, 1) {
                let r = cz.len() as f64 / s_raw_z as f64;
                if r < best_ratio {
                    best_ratio = r;
                    best_params = Some(p);
                }
            }
        }
    }

    // Refine byte phase for word-aligned delta modes.
    let mut bp = best_params?;
    let ws = bp.stride as usize;
    if bp.mode >= 2 && (4..=64).contains(&ws) {
        let aligned_off = (base_sample_off / ws) * ws;
        let s_end = (aligned_off + sample_len).min(data.len());
        let s_slice = &data[aligned_off..s_end];
        let s_raw_z = zstd::bulk::compress(s_slice, 1).ok()?.len().max(1);
        let word = match bp.mode {
            2 | 6 => 2usize,
            3 | 7 => 4usize,
            _ => 8usize,
        };
        for ph in 1..word.min(ws) {
            let p = StructBinParams {
                mode: bp.mode,
                stride: bp.stride,
                phase: ph as u8,
            };
            let cand = apply_struct_bin(s_slice, p);
            if let Ok(cz) = zstd::bulk::compress(&cand, 1) {
                let r = cz.len() as f64 / s_raw_z as f64;
                if r + 0.01 < best_ratio {
                    best_ratio = r;
                    bp = p;
                }
            }
        }
    }

    if best_ratio >= 0.95 {
        return None;
    }
    let full = apply_struct_bin(data, bp);
    Some((bp, full))
}
