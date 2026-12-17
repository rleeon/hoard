//! Multi-window byte probe for client-side compression and delta selection.
//!
//! Reads at most 3 x 4 KiB windows (head, middle, tail) and computes a
//! zero-dependency 4-byte hash LZ compressibility estimate in microseconds.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const COMPRESS_SCHEMA_VERSION: u32 = 3;
pub const COMPRESS_FEATURE_COUNT: usize = 20;
pub const WINDOW_BYTES: usize = 4096;
pub const SMALL_FILE_FLOOR: u64 = 16 * 1024;
pub const SOLID_PACK_MAX_BYTES: u64 = 128 * 1024;
pub const DELTA_MIN_BYTES: u64 = 16 * 1024;
pub const DELTA_MAX_BYTES: u64 = 512 << 20;
pub const FASTCDC_MIN_BYTES: u64 = 512 * 1024;

pub const MAGIC_UNKNOWN: u8 = 0;
pub const MAGIC_ZIP: u8 = 1;
pub const MAGIC_GZIP: u8 = 2;
pub const MAGIC_ZSTD: u8 = 3;
pub const MAGIC_ZLIB: u8 = 4;
pub const MAGIC_ARCHIVE_OTHER: u8 = 5;
pub const MAGIC_IMAGE: u8 = 6;
pub const MAGIC_MEDIA: u8 = 7;
pub const MAGIC_SQLITE: u8 = 8;
pub const MAGIC_UNREAL_GVAS: u8 = 9;
pub const MAGIC_TEXT: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum CompressAction {
    Raw = 0,
    SolidPack = 1,
    ZstdFast = 2,
    HighRatio = 3,
    DeltaRaw = 4,
    FastCdc = 5,
    UnwrapPreflate = 6,
}

impl CompressAction {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::SolidPack,
            2 => Self::ZstdFast,
            3 => Self::HighRatio,
            4 => Self::DeltaRaw,
            5 => Self::FastCdc,
            6 => Self::UnwrapPreflate,
            _ => Self::Raw,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "RAW",
            Self::SolidPack => "SOLID_PACK",
            Self::ZstdFast => "ZSTD_FAST",
            Self::HighRatio => "HIGH_RATIO",
            Self::DeltaRaw => "DELTA_RAW",
            Self::FastCdc => "FASTCDC",
            Self::UnwrapPreflate => "UNWRAP_PREFLATE",
        }
    }

    /// Zstd level for whole-file compression: 3 for fast, 4 for high-ratio.
    pub fn zstd_level(self) -> Option<i32> {
        match self {
            Self::ZstdFast => Some(3),
            Self::HighRatio => Some(4),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileProbe {
    pub size_bytes: u64,
    pub ext: String,
    pub magic_kind: u8,
    pub mem_magic_tag: u8,
    pub ent_bucket: u8,
    pub has_embedded_deflate: bool,
    pub is_jpeg: bool,
    pub entropy_head: f64,
    pub entropy_mid: f64,
    pub entropy_tail: f64,
    pub ascii_ratio_mean: f64,
    pub zero_ratio_mean: f64,
    pub unique_bytes_min: f64,
    pub fast_probe_ratio: f64,
}

// ---- byte statistics

pub fn shannon_entropy(chunk: &[u8]) -> f64 {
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

pub fn entropy_bucket_from_value(ent: f64) -> u8 {
    if ent < 6.4 {
        0
    } else if ent < 7.55 {
        1
    } else {
        2
    }
}

pub fn entropy_bucket(head: &[u8]) -> u8 {
    entropy_bucket_from_value(shannon_entropy(head))
}

pub fn size_class(size_bytes: u64) -> u8 {
    if size_bytes < 256 * 1024 {
        0
    } else if size_bytes < 2 * 1024 * 1024 {
        1
    } else if size_bytes < 32 * 1024 * 1024 {
        2
    } else {
        3
    }
}

fn ascii_ratio(chunk: &[u8]) -> f64 {
    if chunk.is_empty() {
        return 0.0;
    }
    let printable = chunk
        .iter()
        .filter(|&&b| (32..=126).contains(&b) || b == 9 || b == 10 || b == 13)
        .count();
    (printable as f64) / (chunk.len() as f64)
}

fn zero_ratio(chunk: &[u8]) -> f64 {
    if chunk.is_empty() {
        return 0.0;
    }
    let zeros = chunk.iter().filter(|&&b| b == 0).count();
    (zeros as f64) / (chunk.len() as f64)
}

fn unique_ratio(chunk: &[u8]) -> f64 {
    if chunk.is_empty() {
        return 0.0;
    }
    let mut seen = [false; 256];
    let mut count = 0usize;
    for &b in chunk {
        if !seen[b as usize] {
            seen[b as usize] = true;
            count += 1;
        }
    }
    (count as f64) / 256.0
}

fn is_zlib_header(b0: u8, b1: u8) -> bool {
    (b0 & 0x0F) == 8
        && (b0 >> 4) <= 7
        && (b1 & 0x20) == 0
        && (((b0 as u16) << 8) | (b1 as u16)).is_multiple_of(31)
}

fn is_canonical_zlib_pair(b0: u8, b1: u8) -> bool {
    b0 == 0x78 && matches!(b1, 0x01 | 0x5E | 0x9C | 0xDA)
}

fn contains_pk_magic(slice: &[u8]) -> bool {
    slice.windows(4).any(|w| w == b"PK\x03\x04")
}

pub fn detect_magic_kind(head: &[u8]) -> u8 {
    if head.len() < 4 {
        return MAGIC_UNKNOWN;
    }
    if head.starts_with(b"PK\x03\x04") {
        return MAGIC_ZIP;
    }
    if head.starts_with(&[0x1f, 0x8b]) {
        return MAGIC_GZIP;
    }
    if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return MAGIC_ZSTD;
    }
    if is_zlib_header(head[0], head[1]) {
        return MAGIC_ZLIB;
    }
    if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00])
        || head.starts_with(b"BZh")
        || head.starts_with(&[b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c])
        || head.starts_with(b"Rar!")
        || head.starts_with(&[0x04, 0x22, 0x4d, 0x18])
    {
        return MAGIC_ARCHIVE_OTHER;
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n")
        || head.starts_with(&[0xff, 0xd8, 0xff])
        || head.starts_with(b"GIF8")
        || (head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP")
    {
        return MAGIC_IMAGE;
    }
    if head.starts_with(b"OggS")
        || head.starts_with(b"ID3")
        || head.starts_with(b"KB2")
        || head.starts_with(b"BIK")
        || head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        || (head.len() >= 8 && &head[4..8] == b"ftyp")
    {
        return MAGIC_MEDIA;
    }
    if head.starts_with(b"SQLite format 3\x00") {
        return MAGIC_SQLITE;
    }
    if head.starts_with(b"GVAS") {
        return MAGIC_UNREAL_GVAS;
    }
    if head.len() > 4 && contains_pk_magic(&head[1..]) {
        return MAGIC_ZIP;
    }
    let prefix = &head[..head.len().min(256)];
    if ascii_ratio(prefix) >= 0.90 {
        return MAGIC_TEXT;
    }
    MAGIC_UNKNOWN
}

pub fn detect_embedded_deflate(head: &[u8], mid: &[u8], tail: &[u8], magic_kind: u8) -> bool {
    if matches!(magic_kind, MAGIC_ZIP | MAGIC_GZIP | MAGIC_ZLIB) {
        return true;
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return true;
    }
    if contains_pk_magic(head) {
        return true;
    }
    let head_lim = head.len().saturating_sub(4).min(64);
    for i in 0..head_lim {
        if is_canonical_zlib_pair(head[i], head[i + 1]) {
            let b2 = head[i + 2];
            if (b2 & 0x06) != 0x06 && (b2 != 0 || head[i + 3] != 0) {
                return true;
            }
        }
    }
    for w in [head, mid, tail] {
        if w.len() >= 8 {
            for i in 0..(w.len() - 7) {
                if w[i + 4] == 2 && is_canonical_zlib_pair(w[i + 5], w[i + 6]) {
                    let clen = u32::from_be_bytes([w[i], w[i + 1], w[i + 2], w[i + 3]]);
                    if (16..=1_048_576).contains(&clen) && (w[i + 7] & 0x06) != 0x06 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Zero-dependency 4-byte hash LZ compressibility estimate.
pub fn lz_fast_ratio(sample: &[u8]) -> f64 {
    let n = sample.len();
    if n < 16 {
        return 1.0;
    }
    let mut ht = [-1i32; 4096];
    let mut literals = 0usize;
    let mut matches = 0usize;
    let mut i = 0usize;
    let limit = n - 4;

    while i <= limit {
        let v = (sample[i] as u32)
            | ((sample[i + 1] as u32) << 8)
            | ((sample[i + 2] as u32) << 16)
            | ((sample[i + 3] as u32) << 24);
        let h = (v.wrapping_mul(2_654_435_761u32) >> 20) as usize;
        let prev = ht[h];
        ht[h] = i as i32;
        if prev >= 0 {
            let p = prev as usize;
            if (i - p) <= 65535
                && sample[p] == sample[i]
                && sample[p + 1] == sample[i + 1]
                && sample[p + 2] == sample[i + 2]
                && sample[p + 3] == sample[i + 3]
            {
                let mut mlen = 4usize;
                let max_len = (n - i).min(258);
                while mlen < max_len && sample[p + mlen] == sample[i + mlen] {
                    mlen += 1;
                }
                matches += 1;
                i += mlen;
                continue;
            }
        }
        literals += 1;
        i += 1;
    }
    literals += n - i;
    let est = literals + matches * 3;
    ((est as f64) / (n as f64)).min(1.05)
}

pub fn is_known_compressed_ext(ext: &str) -> bool {
    matches!(
        ext,
        "zst"
            | "gz"
            | "bz2"
            | "xz"
            | "zip"
            | "7z"
            | "rar"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "mp3"
            | "ogg"
            | "opus"
            | "mp4"
            | "webm"
            | "bk2"
    )
}

/// Memory-key format discriminator: preserves standard `magic_kind` (1..=10)
/// and hashes printable 4-byte custom binary headers into `32..=255` so
/// distinct custom formats sharing an extension never collide in memory.
pub fn memory_magic_tag(head: &[u8], magic_kind: u8) -> u8 {
    if magic_kind != MAGIC_UNKNOWN || head.len() < 4 {
        return magic_kind;
    }
    let b = &head[..4];
    let printable = b.iter().filter(|&&c| (32..=126).contains(&c)).count();
    let non_trivial = !(b == [0, 0, 0, 0] || b == [0xff, 0xff, 0xff, 0xff]);
    if printable >= 3 && non_trivial {
        let mut h: u32 = 2_166_136_261;
        for &x in b {
            h ^= x as u32;
            h = h.wrapping_mul(16_777_619);
        }
        32u8 + (h % 224) as u8
    } else {
        MAGIC_UNKNOWN
    }
}

fn build_probe(
    head: &[u8],
    mid: &[u8],
    tail: &[u8],
    sample: &[u8],
    size_bytes: u64,
    ext: &str,
) -> FileProbe {
    let eh = shannon_entropy(head);
    let em = shannon_entropy(mid);
    let et = shannon_entropy(tail);
    let ascii_m = (ascii_ratio(head) + ascii_ratio(mid) + ascii_ratio(tail)) / 3.0;
    let zero_m = (zero_ratio(head) + zero_ratio(mid) + zero_ratio(tail)) / 3.0;
    let uniq_min = unique_ratio(head)
        .min(unique_ratio(mid))
        .min(unique_ratio(tail));
    let fast_ratio = if sample.is_empty() {
        1.0
    } else {
        lz_fast_ratio(sample)
    };
    let mk = detect_magic_kind(head);
    let emb = detect_embedded_deflate(head, mid, tail, mk);
    FileProbe {
        size_bytes,
        ext: ext.trim_start_matches('.').to_ascii_lowercase(),
        magic_kind: mk,
        mem_magic_tag: memory_magic_tag(head, mk),
        ent_bucket: entropy_bucket_from_value(eh),
        has_embedded_deflate: emb,
        is_jpeg: hoard_deflate::is_jpeg_head(head),
        entropy_head: eh,
        entropy_mid: em,
        entropy_tail: et,
        ascii_ratio_mean: ascii_m,
        zero_ratio_mean: zero_m,
        unique_bytes_min: uniq_min,
        fast_probe_ratio: fast_ratio,
    }
}

pub fn probe_bytes(data: &[u8], ext: &str) -> FileProbe {
    let n = data.len();
    let head = &data[..n.min(WINDOW_BYTES)];
    if n <= WINDOW_BYTES {
        return build_probe(head, head, head, head, n as u64, ext);
    }
    if n <= WINDOW_BYTES * 2 {
        let tail = &data[n - WINDOW_BYTES..];
        let mut sample = Vec::with_capacity(head.len() + tail.len());
        sample.extend_from_slice(head);
        sample.extend_from_slice(tail);
        return build_probe(head, head, tail, &sample, n as u64, ext);
    }
    let mid_off = (n - WINDOW_BYTES) / 2;
    let mid = &data[mid_off..mid_off + WINDOW_BYTES];
    let tail = &data[n - WINDOW_BYTES..];
    let mut sample = Vec::with_capacity(WINDOW_BYTES * 3);
    sample.extend_from_slice(head);
    sample.extend_from_slice(mid);
    sample.extend_from_slice(tail);
    build_probe(head, mid, tail, &sample, n as u64, ext)
}

fn read_up_to(file: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// Single 4 KiB read returning `(mem_magic_tag, ent_bucket, is_jpeg)` for fast memory lookups.
pub fn read_head_sig(path: &Path) -> std::io::Result<(u8, u8, bool)> {
    let mut f = File::open(path)?;
    let mut buf = [0u8; WINDOW_BYTES];
    let n = read_up_to(&mut f, &mut buf)?;
    let head = &buf[..n];
    let mk = detect_magic_kind(head);
    Ok((
        memory_magic_tag(head, mk),
        entropy_bucket(head),
        hoard_deflate::is_jpeg_head(head),
    ))
}

/// Multi-window probe reading at most 3 x 4 KiB from disk via seek.
pub fn probe_file(path: &Path) -> std::io::Result<FileProbe> {
    let meta = std::fs::metadata(path)?;
    let size = meta.len();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut f = File::open(path)?;
    let mut head_buf = [0u8; WINDOW_BYTES];
    let h_len = read_up_to(&mut f, &mut head_buf)?;
    let head = &head_buf[..h_len];

    if size <= WINDOW_BYTES as u64 {
        return Ok(build_probe(head, head, head, head, size, &ext));
    }
    if size <= (WINDOW_BYTES * 2) as u64 {
        f.seek(SeekFrom::Start(size.saturating_sub(WINDOW_BYTES as u64)))?;
        let mut tail_buf = [0u8; WINDOW_BYTES];
        let t_len = read_up_to(&mut f, &mut tail_buf)?;
        let tail = &tail_buf[..t_len];
        let mut sample = Vec::with_capacity(h_len + t_len);
        sample.extend_from_slice(head);
        sample.extend_from_slice(tail);
        return Ok(build_probe(head, head, tail, &sample, size, &ext));
    }

    let mid_off = (size - WINDOW_BYTES as u64) / 2;
    f.seek(SeekFrom::Start(mid_off))?;
    let mut mid_buf = [0u8; WINDOW_BYTES];
    let m_len = read_up_to(&mut f, &mut mid_buf)?;
    let mid = &mid_buf[..m_len];

    f.seek(SeekFrom::Start(size - WINDOW_BYTES as u64))?;
    let mut tail_buf = [0u8; WINDOW_BYTES];
    let t_len = read_up_to(&mut f, &mut tail_buf)?;
    let tail = &tail_buf[..t_len];

    let mut sample = Vec::with_capacity(h_len + m_len + t_len);
    sample.extend_from_slice(head);
    sample.extend_from_slice(mid);
    sample.extend_from_slice(tail);
    Ok(build_probe(head, mid, tail, &sample, size, &ext))
}

pub fn extract_compress_features(
    probe: &FileProbe,
    has_similar_base: bool,
    base_size_bytes: f32,
    is_constrained_device: bool,
    batch_small_siblings: usize,
    base_similarity: f32,
) -> [f32; COMPRESS_FEATURE_COUNT] {
    let in_delta_range = if (DELTA_MIN_BYTES..=DELTA_MAX_BYTES).contains(&probe.size_bytes) {
        1.0f32
    } else {
        0.0f32
    };
    let size_ratio = if has_similar_base && base_size_bytes > 0.0 && !base_size_bytes.is_nan() {
        ((probe.size_bytes as f64) / (base_size_bytes as f64)).ln_1p() as f32
    } else {
        f32::NAN
    };
    let sim_val = if has_similar_base && !base_similarity.is_nan() {
        base_similarity
    } else {
        f32::NAN
    };
    let ent_min = probe
        .entropy_head
        .min(probe.entropy_mid)
        .min(probe.entropy_tail);
    let ent_max = probe
        .entropy_head
        .max(probe.entropy_mid)
        .max(probe.entropy_tail);

    [
        (probe.size_bytes as f64).ln_1p() as f32,
        if probe.size_bytes < SMALL_FILE_FLOOR {
            1.0
        } else {
            0.0
        },
        in_delta_range,
        if has_similar_base { 1.0 } else { 0.0 },
        size_ratio,
        probe.magic_kind as f32,
        if is_known_compressed_ext(&probe.ext) {
            1.0
        } else {
            0.0
        },
        probe.entropy_head as f32,
        probe.entropy_mid as f32,
        probe.entropy_tail as f32,
        ent_min as f32,
        (ent_max - ent_min) as f32,
        probe.ascii_ratio_mean as f32,
        probe.zero_ratio_mean as f32,
        probe.unique_bytes_min as f32,
        probe.fast_probe_ratio as f32,
        if is_constrained_device { 1.0 } else { 0.0 },
        if probe.has_embedded_deflate { 1.0 } else { 0.0 },
        (batch_small_siblings as f64).ln_1p() as f32,
        sim_val,
    ]
}
