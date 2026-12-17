//! zstd patches: a file encoded with an earlier version of it as the
//! reference prefix (what `zstd --patch-from` does). Fallout 4 saves 4 s to
//! 11 min apart: 21 MB of plain zstd become 0.7-1.9 MB, in 0.13-0.2 s.

use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};

pub(crate) const ENCODING: &str = "zstd-patch";
pub(crate) const INFLATED: &str = hoard_deflate::ENCODING;
pub(crate) const INFLATED_V2: &str = hoard_deflate::ENCODING_V2;
pub(crate) const LEPTON_JPEG: &str = hoard_deflate::ENCODING_LEPTON;

/// Fast, and the measured sweet spot: level 9 only shaved 10% off a patch.
const LEVEL: i32 = 3;

fn zerr(code: usize) -> anyhow::Error {
    anyhow::anyhow!("zstd: {}", zstd::zstd_safe::get_error_name(code))
}

/// Patch `new` against `base`. Both whole in memory: the reference has to be,
/// and the caller caps the sizes. One shot, so zstd doesn't buffer a second
/// copy of `new` the size of its window.
pub(crate) fn make(base: &[u8], new: &[u8]) -> Result<Vec<u8>> {
    use zstd::zstd_safe::{compress_bound, CCtx, CParameter};
    let mut cctx = CCtx::create();
    cctx.set_parameter(CParameter::CompressionLevel(LEVEL))
        .map_err(zerr)?;
    cctx.set_parameter(CParameter::WindowLog(window_log(base.len() + new.len())))
        .map_err(zerr)?;
    // LDM pays off for multi-hundred-KiB files and saves RAM/CPU on small saves.
    if base.len() + new.len() >= 256 * 1024 {
        cctx.set_parameter(CParameter::EnableLongDistanceMatching(true))
            .map_err(zerr)?;
    }
    cctx.ref_prefix(base).map_err(zerr)?;
    let mut out = Vec::with_capacity(compress_bound(new.len()));
    cctx.compress2(&mut out, new).map_err(zerr)?;
    Ok(out)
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
    pub hint_raw: Option<(u8, u8)>,
    pub hint_zlib: Option<(u8, u8)>,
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
    let frame = make(&reference, &inflated.form)?;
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
