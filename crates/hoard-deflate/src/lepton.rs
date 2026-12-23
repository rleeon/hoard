//! Bit-exact JPEG transcoding via Lepton, strictly on the caller's thread so
//! background compression never spawns extra threads while a game is running.

use std::io::Cursor;

use anyhow::{anyhow, ensure, Result};
use lepton_jpeg::{decode_lepton, encode_lepton_verify, EnabledFeatures, SingleThreadPool};

pub const ENCODING_LEPTON: &str = "lepton-jpeg";

const MIN_JPEG_BYTES: usize = 4096;

pub fn is_jpeg_head(data: &[u8]) -> bool {
    data.len() >= MIN_JPEG_BYTES && data.starts_with(&[0xff, 0xd8, 0xff])
}

/// Transcodes a JPEG bit-exactly and verifies the round-trip before returning.
/// Returns `Ok(None)` when the input isn't a qualifying JPEG or saves under 5%.
pub fn encode_jpeg(raw: &[u8]) -> Result<Option<Vec<u8>>> {
    if !is_jpeg_head(raw) {
        return Ok(None);
    }
    let feats = EnabledFeatures::compat_lepton_vector_write();
    let Ok((encoded, _)) = encode_lepton_verify(raw, &feats, &SingleThreadPool {}) else {
        return Ok(None);
    };
    if encoded.len().saturating_mul(100) < raw.len().saturating_mul(95) {
        Ok(Some(encoded))
    } else {
        Ok(None)
    }
}

/// Restores the exact original JPEG bytes from a `lepton-jpeg` blob.
pub fn decode_jpeg(encoded: &[u8], max_out: usize) -> Result<Vec<u8>> {
    let mut feats = EnabledFeatures::compat_lepton_vector_read();
    feats.max_jpeg_height = 32768;
    feats.max_jpeg_width = 32768;
    let mut out = Vec::with_capacity(encoded.len().saturating_mul(2).min(max_out));
    let mut reader = Cursor::new(encoded);
    decode_lepton(&mut reader, &mut out, &feats, &SingleThreadPool {})
        .map_err(|e| anyhow!("lepton decode failed: {e}"))?;
    ensure!(out.len() <= max_out, "lepton output exceeds size cap");
    Ok(out)
}
