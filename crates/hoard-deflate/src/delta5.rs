//! Selective 5-stream `COPY/INSERT/ADD` delta and `WholeAdd` residual encoder.
//!
//! Splits delta opcodes, relative base offsets, lengths, literals, and bytewise
//! additive residuals into separate zstd-coded streams. Used selectively when
//! standard `zstd --patch-from` cannot match dense in-place edits or exceeds
//! its fast window.

use anyhow::{bail, ensure, Result};

const OP_COPY_CONTIG: u8 = 0;
const OP_COPY_SEEK: u8 = 1;
const OP_INSERT: u8 = 2;
const OP_ADD_CONTIG: u8 = 3;
const OP_ADD_SEEK: u8 = 4;

// ---- Buzhash rolling tables (shared with sketchers)

const fn make_buz_table() -> [u64; 256] {
    let mut t = [0u64; 256];
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut i = 0;
    while i < 256 {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        t[i] = x.wrapping_mul(0x2545_f491_4f6c_dd1d);
        i += 1;
    }
    t
}

pub const BUZ: [u64; 256] = make_buz_table();

const fn make_buz_rot(w: u32) -> [u64; 256] {
    let mut t = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = BUZ[i].rotate_left(w);
        i += 1;
    }
    t
}

pub const BUZ_R8: [u64; 256] = make_buz_rot(8);
pub const BUZ_R16: [u64; 256] = make_buz_rot(16);
pub const BUZ_R24: [u64; 256] = make_buz_rot(24);
pub const BUZ_R32: [u64; 256] = make_buz_rot(32);

#[inline]
pub fn buz_init(slice: &[u8]) -> u64 {
    let mut h = 0u64;
    for &b in slice {
        h = h.rotate_left(1) ^ BUZ[b as usize];
    }
    h
}

#[inline]
pub fn is_constant_bytes(bytes: &[u8]) -> bool {
    if bytes.len() <= 1 {
        return true;
    }
    let first = bytes[0];
    bytes.iter().all(|&b| b == first)
}

// ---- varint helpers

fn put_uvarint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_uvarint(data: &[u8], pos: &mut usize) -> Result<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() {
            bail!("truncated uvarint");
        }
        let b = data[*pos];
        *pos += 1;
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
        if shift >= 64 {
            bail!("uvarint overflow");
        }
    }
}

fn put_ivarint(out: &mut Vec<u8>, v: i64) {
    let zz = ((v << 1) ^ (v >> 63)) as u64;
    put_uvarint(out, zz);
}

fn get_ivarint(data: &[u8], pos: &mut usize) -> Result<i64> {
    let zz = get_uvarint(data, pos)?;
    Ok(((zz >> 1) as i64) ^ (-((zz & 1) as i64)))
}

#[inline]
fn match_forward(a: &[u8], mut ia: usize, b: &[u8], mut ib: usize) -> usize {
    let start = ia;
    let lim_a = a.len();
    let lim_b = b.len();
    while ia + 8 <= lim_a && ib + 8 <= lim_b {
        if a[ia..ia + 8] == b[ib..ib + 8] {
            ia += 8;
            ib += 8;
        } else {
            break;
        }
    }
    while ia < lim_a && ib < lim_b && a[ia] == b[ib] {
        ia += 1;
        ib += 1;
    }
    ia - start
}

#[inline]
fn match_backward(a: &[u8], mut ia: usize, limit_a: usize, b: &[u8], mut ib: usize) -> usize {
    let start = ia;
    while ia > limit_a && ib > 0 && a[ia - 1] == b[ib - 1] {
        ia -= 1;
        ib -= 1;
    }
    start - ia
}

fn should_use_add(target_gap: &[u8], base_gap: &[u8]) -> bool {
    if target_gap.len() != base_gap.len() || target_gap.len() < 4 {
        return false;
    }
    let mut small = 0usize;
    let mut eq = 0usize;
    for i in 0..target_gap.len() {
        let d = target_gap[i].wrapping_sub(base_gap[i]);
        if d == 0 {
            eq += 1;
        }
        if d <= 16 || d >= 240 {
            small += 1;
        }
    }
    eq * 100 >= target_gap.len() * 20 || small * 100 >= target_gap.len() * 55
}

struct DeltaStreams {
    ops: Vec<u8>,
    offs: Vec<u8>,
    lens: Vec<u8>,
    lits: Vec<u8>,
    resids: Vec<u8>,
}

impl DeltaStreams {
    fn new() -> Self {
        Self {
            ops: Vec::new(),
            offs: Vec::new(),
            lens: Vec::new(),
            lits: Vec::new(),
            resids: Vec::new(),
        }
    }

    fn emit_copy(&mut self, b_cursor: &mut usize, b_start: usize, len: usize) {
        if len == 0 {
            return;
        }
        if b_start == *b_cursor {
            self.ops.push(OP_COPY_CONTIG);
        } else {
            self.ops.push(OP_COPY_SEEK);
            put_ivarint(&mut self.offs, b_start as i64 - *b_cursor as i64);
        }
        put_uvarint(&mut self.lens, len as u64);
        *b_cursor = b_start + len;
    }

    fn emit_insert(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.ops.push(OP_INSERT);
        put_uvarint(&mut self.lens, bytes.len() as u64);
        self.lits.extend_from_slice(bytes);
    }

    fn emit_add(&mut self, b_cursor: &mut usize, b_start: usize, target_s: &[u8], base_s: &[u8]) {
        let len = target_s.len();
        if len == 0 {
            return;
        }
        if b_start == *b_cursor {
            self.ops.push(OP_ADD_CONTIG);
        } else {
            self.ops.push(OP_ADD_SEEK);
            put_ivarint(&mut self.offs, b_start as i64 - *b_cursor as i64);
        }
        put_uvarint(&mut self.lens, len as u64);
        self.resids.reserve(len);
        for i in 0..len {
            self.resids.push(target_s[i].wrapping_sub(base_s[i]));
        }
        *b_cursor = b_start + len;
    }

    fn compress(&self, target_len: usize, zstd_level: i32) -> Result<Vec<u8>> {
        let raw_tot = self.ops.len()
            + self.offs.len()
            + self.lens.len()
            + self.lits.len()
            + self.resids.len();
        let mut out = Vec::with_capacity(raw_tot / 2 + 64);
        put_uvarint(&mut out, target_len as u64);
        let streams: [&[u8]; 5] = [
            &self.ops,
            &self.offs,
            &self.lens,
            &self.lits,
            &self.resids,
        ];
        let mut flags_byte = 0u8;
        let mut entries: Vec<Vec<u8>> = Vec::with_capacity(5);
        for (i, s) in streams.iter().enumerate() {
            if s.is_empty() {
                entries.push(Vec::new());
                continue;
            }
            let (codec_bit, payload): (u64, Vec<u8>) = if s.len() <= 24 {
                (0, s.to_vec())
            } else {
                let z = zstd::bulk::compress(s, zstd_level)?;
                if z.len() < s.len() {
                    (1, z)
                } else {
                    (0, s.to_vec())
                }
            };
            let mut e = Vec::with_capacity(payload.len() + 10);
            put_uvarint(&mut e, ((payload.len() as u64) << 1) | codec_bit);
            e.extend_from_slice(&payload);
            entries.push(e);
            flags_byte |= 1 << i;
        }
        out.push(flags_byte);
        for e in entries {
            if !e.is_empty() {
                out.extend_from_slice(&e);
            }
        }
        Ok(out)
    }
}

// ---- encoders and decoder

pub fn encode_anchor_delta(base: &[u8], target: &[u8], zstd_level: i32) -> Result<Vec<u8>> {
    let mut ds = DeltaStreams::new();
    if base.is_empty() || target.is_empty() {
        ds.emit_insert(target);
        return ds.compress(target.len(), zstd_level);
    }

    let (w, mask, max_buckets, min_match): (usize, u64, usize, usize) = if base.len() <= 32 * 1024
    {
        (8, 0, 1 << 16, 8)
    } else if base.len() <= 256 * 1024 {
        (8, 0x03, 1 << 17, 10)
    } else if base.len() <= 2 * 1024 * 1024 {
        (16, 0x07, 1 << 19, 14)
    } else if base.len() <= 16 * 1024 * 1024 {
        (16, 0x0f, 1 << 21, 16)
    } else {
        (24, 0x1f, 1 << 22, 20)
    };

    if base.len() < w || target.len() < w {
        ds.emit_insert(target);
        return ds.compress(target.len(), zstd_level);
    }

    let rot_tbl = match w {
        8 => &BUZ_R8,
        16 => &BUZ_R16,
        _ => &BUZ_R24,
    };

    let bucket_bits = max_buckets.trailing_zeros();
    let shift = 64 - bucket_bits;
    let max_anchors = 2_000_000usize;
    let est_anchors = (base.len() / ((mask + 1) as usize))
        .min(max_anchors)
        .max(16);
    let mut head: Vec<u32> = vec![u32::MAX; max_buckets];
    let mut anc_pos: Vec<u32> = Vec::with_capacity(est_anchors);
    let mut anc_prev: Vec<u32> = Vec::with_capacity(est_anchors);

    let mut h = buz_init(&base[..w]);
    let mut last_const_h = u64::MAX;
    let mut i = 0usize;
    let b_limit = base.len() - w;
    while i <= b_limit {
        if (h & mask) == 0 && anc_pos.len() < max_anchors {
            let skip = h == last_const_h && is_constant_bytes(&base[i..i + w]);
            if !skip {
                if is_constant_bytes(&base[i..i + w]) {
                    last_const_h = h;
                }
                let bkt = (h.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> shift) as usize;
                let idx = anc_pos.len() as u32;
                anc_pos.push(i as u32);
                anc_prev.push(head[bkt]);
                head[bkt] = idx;
            }
        }
        if i == b_limit {
            break;
        }
        h = h.rotate_left(1) ^ rot_tbl[base[i] as usize] ^ BUZ[base[i + w] as usize];
        i += 1;
    }

    let mut t_pos = 0usize;
    let mut b_cursor = 0usize;
    let mut scan = 0usize;
    let mut th = buz_init(&target[..w]);
    let mut th_pos = 0usize;
    let t_limit = target.len() - w;

    while t_pos < target.len() {
        if t_pos + 8 <= target.len() && b_cursor < base.len() {
            let mut bridged = false;
            if b_cursor + 8 <= base.len()
                && target[t_pos..t_pos + 8] == base[b_cursor..b_cursor + 8]
            {
                let flen = match_forward(target, t_pos, base, b_cursor);
                if flen >= 8 {
                    let bc = b_cursor;
                    ds.emit_copy(&mut b_cursor, bc, flen);
                    t_pos += flen;
                    scan = t_pos;
                    continue;
                }
            }
            let max_k = 64usize
                .min(target.len().saturating_sub(t_pos + 8))
                .min(base.len().saturating_sub(b_cursor + 8));
            for k in 1..=max_k {
                if target[t_pos + k..t_pos + k + 8] == base[b_cursor + k..b_cursor + k + 8] {
                    let flen = match_forward(target, t_pos + k, base, b_cursor + k);
                    if flen >= 8 {
                        let bc = b_cursor;
                        let tg = &target[t_pos..t_pos + k];
                        let bg = &base[bc..bc + k];
                        if should_use_add(tg, bg) {
                            ds.emit_add(&mut b_cursor, bc, tg, bg);
                        } else {
                            ds.emit_insert(tg);
                        }
                        ds.emit_copy(&mut b_cursor, bc + k, flen);
                        t_pos += k + flen;
                        scan = t_pos;
                        bridged = true;
                        break;
                    }
                }
            }
            if bridged {
                continue;
            }
            let max_del = 48usize.min(base.len().saturating_sub(b_cursor + 8));
            for k in 1..=max_del {
                if target[t_pos..t_pos + 8] == base[b_cursor + k..b_cursor + k + 8] {
                    let flen = match_forward(target, t_pos, base, b_cursor + k);
                    if flen >= 10 {
                        let bc = b_cursor;
                        ds.emit_copy(&mut b_cursor, bc + k, flen);
                        t_pos += flen;
                        scan = t_pos;
                        bridged = true;
                        break;
                    }
                }
            }
            if bridged {
                continue;
            }
            let max_ins = 48usize.min(target.len().saturating_sub(t_pos + 8));
            if b_cursor + 8 <= base.len() {
                for k in 1..=max_ins {
                    if target[t_pos + k..t_pos + k + 8] == base[b_cursor..b_cursor + 8] {
                        let flen = match_forward(target, t_pos + k, base, b_cursor);
                        if flen >= 10 {
                            let bc = b_cursor;
                            ds.emit_insert(&target[t_pos..t_pos + k]);
                            ds.emit_copy(&mut b_cursor, bc, flen);
                            t_pos += k + flen;
                            scan = t_pos;
                            bridged = true;
                            break;
                        }
                    }
                }
            }
            if bridged {
                continue;
            }
        }

        if scan > t_limit {
            break;
        }
        if th_pos != scan {
            th = buz_init(&target[scan..scan + w]);
            th_pos = scan;
        }

        let mut best_match: Option<(usize, usize, usize)> = None;
        while scan <= t_limit {
            if (th & mask) == 0 {
                let bkt = (th.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> shift) as usize;
                let mut cur = head[bkt];
                let mut probes = 0usize;
                let mut best_score = 0usize;
                while cur != u32::MAX && probes < 6 {
                    let bp = anc_pos[cur as usize] as usize;
                    cur = anc_prev[cur as usize];
                    probes += 1;
                    if target[scan..scan + w] != base[bp..bp + w] {
                        continue;
                    }
                    let back = match_backward(target, scan, t_pos, base, bp);
                    let fwd = match_forward(target, scan + w, base, bp + w);
                    let t_s = scan - back;
                    let b_s = bp - back;
                    let mlen = back + w + fwd;
                    if mlen < min_match {
                        continue;
                    }
                    let expected_b = b_cursor + (t_s - t_pos);
                    let bonus = if b_s == expected_b {
                        32
                    } else if b_s.abs_diff(expected_b) < 4096 {
                        8
                    } else {
                        0
                    };
                    let score = mlen + bonus;
                    if score > best_score {
                        best_score = score;
                        best_match = Some((t_s, b_s, mlen));
                    }
                }
                if best_match.is_some() {
                    break;
                }
            }
            if scan == t_limit {
                break;
            }
            th = th.rotate_left(1) ^ rot_tbl[target[scan] as usize] ^ BUZ[target[scan + w] as usize];
            scan += 1;
            th_pos = scan;
        }

        if let Some((t_s, b_s, mlen)) = best_match {
            let gap = t_s - t_pos;
            if gap > 0 {
                let tg = &target[t_pos..t_s];
                if b_s >= gap && gap <= 4096 && should_use_add(tg, &base[b_s - gap..b_s]) {
                    let tmp_b = b_s - gap;
                    ds.emit_add(&mut b_cursor, tmp_b, tg, &base[tmp_b..b_s]);
                } else if b_cursor + gap <= base.len()
                    && gap <= 256
                    && should_use_add(tg, &base[b_cursor..b_cursor + gap])
                {
                    let bc = b_cursor;
                    ds.emit_add(&mut b_cursor, bc, tg, &base[bc..bc + gap]);
                } else {
                    ds.emit_insert(tg);
                }
            }
            ds.emit_copy(&mut b_cursor, b_s, mlen);
            t_pos = t_s + mlen;
            scan = t_pos;
        } else {
            break;
        }
    }

    if t_pos < target.len() {
        let gap = target.len() - t_pos;
        let tg = &target[t_pos..];
        let bc = b_cursor;
        if bc + gap <= base.len() && gap <= 4096 && should_use_add(tg, &base[bc..bc + gap]) {
            ds.emit_add(&mut b_cursor, bc, tg, &base[bc..bc + gap]);
        } else {
            ds.emit_insert(tg);
        }
    }

    ds.compress(target.len(), zstd_level)
}

pub fn try_whole_add_delta(
    base: &[u8],
    target: &[u8],
    zstd_level: i32,
) -> Result<Option<Vec<u8>>> {
    if base.is_empty() || target.is_empty() || base.len().abs_diff(target.len()) > 4096 {
        return Ok(None);
    }
    let common = base.len().min(target.len());
    let check_len = common.min(4096);
    let offs: &[usize] = if common <= 4096 {
        &[0]
    } else {
        &[
            common / 7,
            common / 2 - check_len / 2,
            (common * 6) / 7 - check_len,
        ]
    };
    let mut eq = 0usize;
    let mut small = 0usize;
    let mut tot = 0usize;
    for &off in offs {
        let end = (off + check_len).min(common);
        for i in off..end {
            let d = target[i].wrapping_sub(base[i]);
            if d == 0 {
                eq += 1;
            }
            if d <= 16 || d >= 240 {
                small += 1;
            }
            tot += 1;
        }
    }
    if tot > 0 && (eq * 100 >= tot * 16 || small * 100 >= tot * 45) {
        let mut wds = DeltaStreams::new();
        let mut b_cursor = 0usize;
        wds.emit_add(&mut b_cursor, 0, &target[..common], &base[..common]);
        if target.len() > common {
            wds.emit_insert(&target[common..]);
        }
        return Ok(Some(wds.compress(target.len(), zstd_level)?));
    }
    Ok(None)
}

pub fn decode_delta5(delta_blob: &[u8], base: &[u8], max_target: usize) -> Result<Vec<u8>> {
    let mut pos = 0usize;
    let target_len = get_uvarint(delta_blob, &mut pos)? as usize;
    ensure!(target_len <= max_target, "delta5 target exceeds cap");
    ensure!(pos < delta_blob.len(), "missing delta5 flags");
    let flags = delta_blob[pos];
    pos += 1;
    let mut parts: [Vec<u8>; 5] = Default::default();
    let stream_cap = max_target.saturating_add(1 << 20);
    for (i, part) in parts.iter_mut().enumerate() {
        if (flags & (1 << i)) != 0 {
            let tag = get_uvarint(delta_blob, &mut pos)?;
            let is_zstd = (tag & 1) != 0;
            let blen = (tag >> 1) as usize;
            let end = pos
                .checked_add(blen)
                .ok_or_else(|| anyhow::anyhow!("delta5 len overflow"))?;
            ensure!(end <= delta_blob.len(), "delta5 stream truncated");
            *part = if is_zstd {
                crate::v3::zstd_decompress_capped(&delta_blob[pos..end], stream_cap)?
            } else {
                ensure!(blen <= stream_cap, "delta5 raw stream exceeds cap");
                delta_blob[pos..end].to_vec()
            };
            pos = end;
        }
    }

    let ops = &parts[0];
    let offs = &parts[1];
    let lens = &parts[2];
    let lits = &parts[3];
    let resids = &parts[4];

    let mut out = Vec::with_capacity(target_len);
    let mut opos = 0usize;
    let mut lpos = 0usize;
    let mut lit_pos = 0usize;
    let mut r_pos = 0usize;
    let mut b_cursor = 0usize;

    for &op in ops {
        match op {
            OP_COPY_CONTIG | OP_COPY_SEEK => {
                let b_start = if op == OP_COPY_SEEK {
                    let d = get_ivarint(offs, &mut opos)?;
                    let nb = (b_cursor as i64)
                        .checked_add(d)
                        .ok_or_else(|| anyhow::anyhow!("off overflow"))?;
                    ensure!(nb >= 0, "negative base offset");
                    nb as usize
                } else {
                    b_cursor
                };
                let len = get_uvarint(lens, &mut lpos)? as usize;
                let bend = b_start
                    .checked_add(len)
                    .ok_or_else(|| anyhow::anyhow!("base end overflow"))?;
                ensure!(bend <= base.len(), "copy out of bounds");
                ensure!(
                    out.len().saturating_add(len) <= target_len,
                    "delta5 output overflow"
                );
                out.extend_from_slice(&base[b_start..bend]);
                b_cursor = bend;
            }
            OP_INSERT => {
                let len = get_uvarint(lens, &mut lpos)? as usize;
                let lend = lit_pos
                    .checked_add(len)
                    .ok_or_else(|| anyhow::anyhow!("lit overflow"))?;
                ensure!(lend <= lits.len(), "lits truncated");
                ensure!(
                    out.len().saturating_add(len) <= target_len,
                    "delta5 output overflow"
                );
                out.extend_from_slice(&lits[lit_pos..lend]);
                lit_pos = lend;
            }
            OP_ADD_CONTIG | OP_ADD_SEEK => {
                let b_start = if op == OP_ADD_SEEK {
                    let d = get_ivarint(offs, &mut opos)?;
                    let nb = (b_cursor as i64)
                        .checked_add(d)
                        .ok_or_else(|| anyhow::anyhow!("off overflow"))?;
                    ensure!(nb >= 0, "negative add offset");
                    nb as usize
                } else {
                    b_cursor
                };
                let len = get_uvarint(lens, &mut lpos)? as usize;
                let bend = b_start
                    .checked_add(len)
                    .ok_or_else(|| anyhow::anyhow!("add bend overflow"))?;
                let rend = r_pos
                    .checked_add(len)
                    .ok_or_else(|| anyhow::anyhow!("add rend overflow"))?;
                ensure!(
                    bend <= base.len() && rend <= resids.len(),
                    "add out of bounds"
                );
                ensure!(
                    out.len().saturating_add(len) <= target_len,
                    "delta5 output overflow"
                );
                let bs = &base[b_start..bend];
                let rs = &resids[r_pos..rend];
                out.reserve(len);
                for k in 0..len {
                    out.push(bs[k].wrapping_add(rs[k]));
                }
                b_cursor = bend;
                r_pos = rend;
            }
            _ => bail!("unknown delta5 op {op}"),
        }
    }
    ensure!(
        out.len() == target_len,
        "delta5 rebuilt {} bytes, expected {target_len}",
        out.len()
    );
    Ok(out)
}
