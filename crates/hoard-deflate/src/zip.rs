//! Where the entries of a zip keep their data, from its central directory.

fn u16_at(d: &[u8], at: usize) -> Option<u64> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?).into())
}

fn u32_at(d: &[u8], at: usize) -> Option<u64> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?).into())
}

fn u64_at(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// (offset, length, method, gp_flags) of each entry's data.
/// Supports plain zips, zip64 EOCD, and zips preceded by a short metadata prefix.
pub fn entries(d: &[u8]) -> Vec<(u64, u64, u64, u16)> {
    try_entries(d, false).unwrap_or_default()
}

pub fn entries_v2(d: &[u8]) -> Vec<(u64, u64, u64, u16)> {
    try_entries(d, true).unwrap_or_default()
}

fn try_entries(d: &[u8], allow_prefix_and_z64: bool) -> Option<Vec<(u64, u64, u64, u16)>> {
    if d.len() < 22 {
        return None;
    }
    if !allow_prefix_and_z64 && !d.starts_with(b"PK\x03\x04") {
        return None;
    }
    let from = d.len().saturating_sub(22 + 0xFFFF);
    let eocd = (from..=d.len() - 22).rev().find(|&i| {
        if !d[i..].starts_with(b"PK\x05\x06") {
            return false;
        }
        let comment = u16_at(d, i + 20).unwrap_or(u64::MAX) as usize;
        i + 22 + comment == d.len()
    })?;

    let mut count = u16_at(d, eocd + 10)?;
    let mut cd_size = u32_at(d, eocd + 12)?;
    let mut cd_offset = u32_at(d, eocd + 16)?;
    let mut cd_end = eocd as u64;

    if allow_prefix_and_z64 && eocd >= 20 && d[eocd - 20..eocd - 16] == *b"PK\x06\x07" {
        let z64_off = u64_at(d, eocd - 12)? as usize;
        if z64_off + 56 <= eocd && d[z64_off..z64_off + 4] == *b"PK\x06\x06" {
            count = u64_at(d, z64_off + 32)?;
            cd_size = u64_at(d, z64_off + 40)?;
            cd_offset = u64_at(d, z64_off + 48)?;
            cd_end = z64_off as u64;
        }
    }

    if count == 0 || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return None;
    }
    let cd_start = cd_end.checked_sub(cd_size)?;
    let base_off = if allow_prefix_and_z64 {
        cd_start.checked_sub(cd_offset)?
    } else {
        if cd_start != cd_offset {
            return None;
        }
        0
    };
    let mut at = usize::try_from(cd_start).ok()?;
    let mut out = Vec::with_capacity((count as usize).min(4096));
    for _ in 0..count {
        if !d.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let gp_flags = u16_at(d, at + 8)? as u16;
        let method = u16_at(d, at + 10)?;
        let len = u32_at(d, at + 20)?;
        let rel_local = u32_at(d, at + 42)?;
        let next_at =
            at + 46 + (u16_at(d, at + 28)? + u16_at(d, at + 30)? + u16_at(d, at + 32)?) as usize;
        at = next_at;

        if len == 0 || len == 0xFFFF_FFFF || rel_local == 0xFFFF_FFFF {
            if !allow_prefix_and_z64 {
                return None;
            }
            continue;
        }
        let local = base_off.checked_add(rel_local)?;
        let l = usize::try_from(local).ok()?;
        if !d.get(l..)?.starts_with(b"PK\x03\x04") {
            continue;
        }
        // The local header's own name and extra lengths, which may differ
        // from the directory's.
        let start = local + 30 + u16_at(d, l + 26)? + u16_at(d, l + 28)?;
        if start.checked_add(len)? > cd_start {
            continue;
        }
        out.push((start, len, method, gp_flags));
    }
    Some(out)
}
