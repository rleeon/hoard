//! Whole copies of recent blobs, zstd-compressed (zips raw: zstd can't shrink
//! them), for the next upload to patch against and for a restore to apply a
//! patch to. Kept by sha under the cache
//! dir, with a small index per save folder of which copy each file last went
//! up (or came down) as. A copy is checked against its sha every time it's
//! used: a patch made against a damaged base can't be applied anywhere else.

use std::collections::{BinaryHeap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Files worth a patch: below 4 KiB a whole blob is already tiny, and above
/// 512 MiB base and file together get heavy to hold in memory.
pub(crate) const PATCH_MIN_BYTES: u64 = 4 << 10;
pub(crate) const PATCH_MAX_BYTES: u64 = 512 << 20;

/// Content-defined 12-lane MinHash fingerprint kept for legacy index compatibility.
pub(crate) type SimHash = [u64; 12];
const SIMHASH_MIN_OVERLAP: f32 = 0.12;
const SIMHASH_SLICE_BYTES: usize = 4 << 20;

const CDC_SKETCH_K: usize = 64;
const CDC_SKETCH_SLICE_BYTES: usize = 4 << 20;
const MAX_RECENT_DELTAS: usize = 32;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(crate) struct BaseMeta {
    pub raw_len: u64,
    pub kind_tag: u8,
    pub delta_count: u32,
}

/// The least recently used copies go past this.
const STORE_CAP_BYTES: u64 = 2 << 30;

#[derive(Clone)]
pub(crate) struct BaseStore {
    dir: PathBuf,
}

impl BaseStore {
    pub(crate) fn open() -> Option<Self> {
        let dir = crate::config::CliConfig::cache_dir().ok()?.join("bases");
        std::fs::create_dir_all(&dir).ok()?;
        Some(Self { dir })
    }

    fn file(&self, sha: &str) -> PathBuf {
        self.dir.join(format!("{sha}.zst"))
    }

    fn raw_file(&self, sha: &str) -> PathBuf {
        self.dir.join(format!("{sha}.raw"))
    }

    pub(crate) fn has(&self, sha: &str) -> bool {
        self.file(sha).is_file() || self.raw_file(sha).is_file()
    }

    /// A fresh path in the store to write a compressed copy of `sha` into,
    /// for [`Self::adopt`] once it checks out.
    pub(crate) fn incoming(&self, sha: &str) -> PathBuf {
        self.dir
            .join(format!("{sha}.{}.zst.part", uuid::Uuid::new_v4().simple()))
    }

    fn incoming_raw(&self, sha: &str) -> PathBuf {
        self.dir
            .join(format!("{sha}.{}.raw.part", uuid::Uuid::new_v4().simple()))
    }

    /// Take in an already compressed copy of `sha`'s content.
    pub(crate) fn adopt(&self, sha: &str, zst: &Path) {
        let dest = self.file(sha);
        if std::fs::rename(zst, &dest).is_err() {
            let tmp = self.incoming(sha);
            let ok = std::fs::copy(zst, &tmp).is_ok() && std::fs::rename(&tmp, &dest).is_ok();
            if !ok {
                let _ = std::fs::remove_file(&tmp);
            }
            let _ = std::fs::remove_file(zst);
        }
    }

    /// The raw content of `sha`, if a copy is here and still hashes to it.
    pub(crate) fn load(&self, sha: &str) -> Option<Vec<u8>> {
        let (path, raw) = match std::fs::read(self.file(sha)) {
            Ok(packed) => (self.file(sha), zstd::decode_all(&packed[..]).ok()),
            Err(_) => (self.raw_file(sha), std::fs::read(self.raw_file(sha)).ok()),
        };
        if raw.is_none() && !path.exists() {
            return None;
        }
        match raw {
            Some(raw) if hex::encode(Sha256::digest(&raw)) == sha => {
                // Touched, so the cap evicts what nobody used.
                let _ = std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.set_modified(SystemTime::now()));
                Some(raw)
            }
            _ => {
                tracing::warn!(sha, "base copy unreadable or damaged, dropped");
                let _ = std::fs::remove_file(&path);
                None
            }
        }
    }

    /// Keep `zst`, a compressed copy of `sha`'s content held in memory.
    pub(crate) fn keep_bytes(&self, sha: &str, zst: &[u8]) {
        let tmp = self.incoming(sha);
        if std::fs::write(&tmp, zst).is_ok() {
            self.adopt(sha, &tmp);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Keep `raw`, `sha`'s content as it is.
    pub(crate) fn keep_raw(&self, sha: &str, raw: &[u8]) {
        let tmp = self.incoming_raw(sha);
        let ok = std::fs::write(&tmp, raw).is_ok()
            && std::fs::rename(&tmp, self.raw_file(sha)).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Copy in a file that went up or came down raw. Not checked here: `load`
    /// checks every copy before it's used.
    pub(crate) async fn keep_file(&self, sha: &str, path: &Path) {
        let tmp = self.incoming_raw(sha);
        let ok = tokio::fs::copy(path, &tmp).await.is_ok()
            && tokio::fs::rename(&tmp, self.raw_file(sha)).await.is_ok();
        if !ok {
            let _ = tokio::fs::remove_file(&tmp).await;
        }
    }

    pub(crate) fn forget(&self, sha: &str) {
        let _ = std::fs::remove_file(self.file(sha));
        let _ = std::fs::remove_file(self.raw_file(sha));
    }

    /// Evict the least recently used copies past the cap.
    pub(crate) fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                m.is_file()
                    .then(|| (m.modified().unwrap_or(UNIX_EPOCH), m.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        for (_, len, path) in files {
            if total <= STORE_CAP_BYTES {
                break;
            }
            let _ = std::fs::remove_file(path);
            total -= len;
        }
    }
}

/// Which stored copy each file of one save folder last went up or came down
/// as, and when, plus compact Buzhash CDC bottom-64 MinHash sketches and
/// legacy SimHash fingerprints for content-based base selection.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Keyframes {
    #[serde(skip)]
    path: Option<PathBuf>,
    by_path: HashMap<String, (String, i64)>,
    #[serde(default)]
    fingerprints: HashMap<String, SimHash>,
    #[serde(default)]
    sketches: HashMap<String, Vec<u64>>,
    #[serde(default)]
    base_meta: HashMap<String, BaseMeta>,
    #[serde(default)]
    recent_deltas: Vec<(String, Vec<u64>)>,
    #[serde(skip)]
    dirty: bool,
}

impl Keyframes {
    pub(crate) fn open(root: &Path) -> Self {
        let path = index_path(root);
        let mut kf: Self = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        kf.path = path;
        kf
    }

    /// Ranked candidate base selection using Buzhash CDC bottom-64 MinHash,
    /// exact path, normalized stem, and same-dir+ext near-size fallback.
    /// Returns `(base_sha, sketch_hits)`.
    pub(crate) fn best_candidate_cdc(
        &self,
        rel: &str,
        cur_sha: &str,
        cur_raw_len: u64,
        cdc_sketch: Option<&[u64]>,
        legacy_fp: Option<&SimHash>,
        store: &BaseStore,
    ) -> Option<(String, usize)> {
        let mut scored: Vec<(f64, usize, u64, i64, String)> = Vec::new();
        let (norm_full, norm_base) = normalize_stem(rel);
        let de = dir_ext_key(rel);
        let exact_sha = self
            .by_path
            .get(rel)
            .filter(|(s, _)| s != cur_sha && store.has(s))
            .map(|(s, _)| s.as_str());

        let mut seen = std::collections::HashSet::new();
        let mut consider = |p: &str, sha: &str, at: i64| {
            if sha == cur_sha || !store.has(sha) || !seen.insert(sha.to_string()) {
                return;
            }
            let is_exact = exact_sha == Some(sha);
            let mut hits = 0usize;
            let mut sim = 0.0f64;
            if let (Some(ts), Some(bs)) = (cdc_sketch, self.sketches.get(sha)) {
                if !ts.is_empty() && !bs.is_empty() {
                    hits = cdc_sketch_overlap(ts, bs);
                    let min_k = ts.len().min(bs.len()).max(1);
                    let min_hits = if min_k <= 6 { 1 } else { 2 };
                    if hits >= min_hits {
                        sim = hits as f64 / min_k as f64;
                    }
                }
            } else if let (Some(tfp), Some(bfp)) = (legacy_fp, self.fingerprints.get(sha)) {
                let s = simhash_overlap(tfp, bfp);
                if s >= SIMHASH_MIN_OVERLAP {
                    sim = f64::from(s);
                }
            }
            let (pnf, pnb) = normalize_stem(p);
            let stem_match = pnf == norm_full || pnb == norm_base;
            let dir_ext_near = dir_ext_key(p) == de
                && self
                    .base_meta
                    .get(sha)
                    .is_some_and(|m| m.raw_len.abs_diff(cur_raw_len) <= 4096);
            if !is_exact && sim <= 0.0 && !stem_match && !dir_ext_near {
                return;
            }
            let mut rank = sim;
            if is_exact {
                rank += 0.15;
            } else if stem_match {
                rank += 0.05;
            } else if dir_ext_near {
                rank += 0.02;
            }
            let size_diff = self
                .base_meta
                .get(sha)
                .map(|m| m.raw_len.abs_diff(cur_raw_len))
                .unwrap_or(u64::MAX / 2);
            scored.push((rank, hits, size_diff, at, sha.to_string()));
        };

        for (p, (sha, at)) in &self.by_path {
            consider(p, sha, *at);
        }

        if !scored.is_empty() {
            scored.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.2.cmp(&b.2))
                    .then_with(|| b.3.cmp(&a.3))
            });
            let best = scored.into_iter().next().unwrap();
            return Some((best.4, best.1));
        }

        // Legacy fallback: newest copy with the same extension.
        let ext = extension(rel)?;
        self.by_path
            .iter()
            .filter(|(p, (s, _))| s != cur_sha && extension(p) == Some(ext) && store.has(s))
            .max_by_key(|(_, (_, at))| *at)
            .map(|(_, (sha, _))| (sha.clone(), 0))
    }

    /// What `rel` should patch against: its own last copy, else the best
    /// SimHash-similar stored copy (when `fp` is given), else the newest copy
    /// with the same extension.
    pub(crate) fn candidate_for(
        &self,
        rel: &str,
        fp: Option<&SimHash>,
        store: &BaseStore,
    ) -> Option<String> {
        if let Some((sha, _)) = self.by_path.get(rel).filter(|(s, _)| store.has(s)) {
            return Some(sha.clone());
        }
        let ext = extension(rel);
        if let Some(target) = fp {
            let mut best: Option<(f32, bool, i64, &str)> = None;
            for (p, (sha, at)) in &self.by_path {
                if !store.has(sha) {
                    continue;
                }
                let Some(cand_fp) = self.fingerprints.get(sha) else {
                    continue;
                };
                let score = simhash_overlap(target, cand_fp);
                if score < SIMHASH_MIN_OVERLAP {
                    continue;
                }
                let same_ext = ext.is_some() && extension(p) == ext;
                let better = match best {
                    None => true,
                    Some((bs, be, bat, _)) => {
                        score > bs + 1e-6
                            || ((score - bs).abs() <= 1e-6
                                && (same_ext > be || (same_ext == be && *at > bat)))
                    }
                };
                if better {
                    best = Some((score, same_ext, *at, sha.as_str()));
                }
            }
            if let Some((_, _, _, sha)) = best {
                return Some(sha.to_string());
            }
        }
        let ext = ext?;
        self.by_path
            .iter()
            .filter(|(p, (s, _))| extension(p) == Some(ext) && store.has(s))
            .max_by_key(|(_, (_, at))| *at)
            .map(|(_, (sha, _))| sha.clone())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn candidate(&self, rel: &str, store: &BaseStore) -> Option<String> {
        self.candidate_for(rel, None, store)
    }

    pub(crate) fn has_exact(&self, rel: &str, store: &BaseStore) -> bool {
        self.by_path
            .get(rel)
            .is_some_and(|(sha, _)| store.has(sha))
    }

    pub(crate) fn has_fingerprints(&self) -> bool {
        !self.fingerprints.is_empty() || !self.sketches.is_empty()
    }

    pub(crate) fn base_sketch(&self, sha: &str) -> Option<&[u64]> {
        self.sketches.get(sha).map(Vec::as_slice)
    }

    /// Adaptive depth-1 base promotion policy (ski-rental + branch divergence +
    /// cross-type / 2x size-gap guard) to avoid poisoning future saves.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn should_use_delta(
        &self,
        rel: &str,
        base_sha: &str,
        cur_raw_len: u64,
        cur_kind_tag: u8,
        cur_sketch: &[u64],
        delta_len: u64,
        standalone_len: u64,
    ) -> bool {
        let min_saving = if cur_raw_len >= 64 * 1024 { 2048 } else { 256 };
        if delta_len.saturating_add(min_saving) >= standalone_len {
            return false;
        }
        let same_path = self
            .by_path
            .get(rel)
            .is_some_and(|(s, _)| s == base_sha);
        let meta = self.base_meta.get(base_sha);
        let diff_kind = meta.is_some_and(|m| m.kind_tag != cur_kind_tag);
        let big_size_gap = meta.is_some_and(|m| {
            m.raw_len > cur_raw_len.saturating_mul(2) || cur_raw_len > m.raw_len.saturating_mul(2)
        });
        let delta_count = meta.map(|m| m.delta_count).unwrap_or(0);

        if delta_len.saturating_mul(100) >= standalone_len.saturating_mul(85) {
            return false;
        }
        if !same_path
            && (diff_kind || big_size_gap)
            && delta_len.saturating_mul(100) >= standalone_len.saturating_mul(55)
        {
            return false;
        }
        if !same_path && delta_len.saturating_mul(100) >= standalone_len.saturating_mul(72) {
            return false;
        }
        if delta_count >= 2 && delta_len.saturating_mul(100) >= standalone_len.saturating_mul(52) {
            return false;
        }
        if delta_count >= 6 && delta_len.saturating_mul(100) >= standalone_len.saturating_mul(35) {
            return false;
        }
        if delta_count >= 1
            && delta_len.saturating_mul(100) >= standalone_len.saturating_mul(42)
            && self.resembles_delta_more_than_base(base_sha, cur_sketch)
        {
            return false;
        }
        true
    }

    fn resembles_delta_more_than_base(&self, base_sha: &str, cur_sketch: &[u64]) -> bool {
        if cur_sketch.len() < 8 {
            return false;
        }
        let Some(base_sk) = self.sketches.get(base_sha) else {
            return false;
        };
        let denom = cur_sketch.len() as f64;
        let base_sim = cdc_sketch_overlap(cur_sketch, base_sk) as f64 / denom;
        for (bsha, ds) in self.recent_deltas.iter().rev() {
            if bsha == base_sha && ds.len() >= 8 {
                let dh = cdc_sketch_overlap(cur_sketch, ds) as f64 / denom;
                if dh > base_sim + 0.16 {
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn set(&mut self, rel: &str, sha: &str) {
        self.set_with_fp(rel, sha, None);
    }

    pub(crate) fn set_with_fp(&mut self, rel: &str, sha: &str, fp: Option<SimHash>) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.by_path.insert(rel.to_string(), (sha.to_string(), at));
        if let Some(fp) = fp {
            self.fingerprints.insert(sha.to_string(), fp);
        }
        self.dirty = true;
    }

    pub(crate) fn set_with_cdc(
        &mut self,
        rel: &str,
        sha: &str,
        sketch: Vec<u64>,
        raw_len: u64,
        kind_tag: u8,
    ) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.by_path.insert(rel.to_string(), (sha.to_string(), at));
        if !sketch.is_empty() {
            self.sketches.insert(sha.to_string(), sketch);
        }
        self.base_meta.insert(
            sha.to_string(),
            BaseMeta {
                raw_len,
                kind_tag,
                delta_count: 0,
            },
        );
        self.dirty = true;
    }

    pub(crate) fn record_delta_used(&mut self, rel: &str, base_sha: &str, delta_sketch: Vec<u64>) {
        self.set(rel, base_sha);
        if let Some(m) = self.base_meta.get_mut(base_sha) {
            m.delta_count = m.delta_count.saturating_add(1);
        }
        if !delta_sketch.is_empty() {
            if self.recent_deltas.len() >= MAX_RECENT_DELTAS {
                self.recent_deltas.remove(0);
            }
            self.recent_deltas
                .push((base_sha.to_string(), delta_sketch));
        }
        self.dirty = true;
    }

    pub(crate) fn forget_sha(&mut self, sha: &str) {
        let before = self.by_path.len();
        self.by_path.retain(|_, (s, _)| s != sha);
        let removed_fp = self.fingerprints.remove(sha).is_some();
        let removed_sk = self.sketches.remove(sha).is_some();
        let removed_meta = self.base_meta.remove(sha).is_some();
        self.recent_deltas.retain(|(b, _)| b != sha);
        self.dirty |= self.by_path.len() != before || removed_fp || removed_sk || removed_meta;
    }

    pub(crate) fn save(&self) {
        let Some(path) = &self.path else { return };
        if !self.dirty {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec(self) {
            let _ = crate::atomic_write::write_atomic(path, &bytes);
        }
    }
}

// ---- SimHash fingerprints

fn gear_table() -> &'static [u64; 256] {
    static GEAR: OnceLock<[u64; 256]> = OnceLock::new();
    GEAR.get_or_init(|| {
        let mut gear = [0u64; 256];
        let mut x = 0x517c_c1b7_2722_0a95u64;
        for g in &mut gear {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *g = x ^ (x >> 33);
        }
        gear
    })
}

const SIM_MULTS: [u64; 12] = [
    0x9e37_79b9_7f4a_7c15,
    0xbf58_476d_1ce4_e5b9,
    0x94d0_49bb_1331_11eb,
    0xd6e8_feb8_6659_fd93,
    0xa24b_aed4_963e_e407,
    0x9fb2_1c65_1e98_df25,
    0x517c_c1b7_2722_0a95,
    0x2545_f491_4f6c_dd1d,
    0x85eb_ca77_c2b2_ae63,
    0x1656_67b1_9e37_79f9,
    0xc2b2_ae3d_27d4_eb4f,
    0x1405_7b7e_f767_814f,
];

const SIM_ADDS: [u64; 12] = [
    0x1, 0x3, 0x5, 0x7, 0x11, 0x13, 0x17, 0x1d, 0x25, 0x29, 0x31, 0x37,
];

fn simhash_mask(total_len: u64) -> u64 {
    if total_len < 48 * 1024 {
        0x003F
    } else if total_len < 512 * 1024 {
        0x01FF
    } else if total_len < 8 * 1024 * 1024 {
        0x07FF
    } else {
        0x1FFF
    }
}

fn feed_simhash(
    chunk: &[u8],
    mask: u64,
    gear: &[u64; 256],
    fp: &mut u64,
    seen: &mut usize,
    hits: &mut usize,
    mins: &mut SimHash,
) {
    for &b in chunk {
        *fp = (*fp << 1).wrapping_add(gear[b as usize]);
        if *seen >= 24 && (*fp & mask) == 0 {
            let mut h = *fp ^ (*fp >> 29);
            for k in 0..12 {
                let v = h.wrapping_mul(SIM_MULTS[k]).wrapping_add(SIM_ADDS[k]);
                if v < mins[k] {
                    mins[k] = v;
                }
                h = h.rotate_left(7) ^ v;
            }
            *hits += 1;
        }
        *seen += 1;
    }
}

fn finalize_simhash(mins: &mut SimHash, hits: usize, fallback_head: &[u8]) {
    if hits == 0 {
        let digest = Sha256::digest(fallback_head);
        let base = u64::from_le_bytes(digest[0..8].try_into().unwrap());
        for k in 0..12 {
            mins[k] = base.wrapping_mul(SIM_MULTS[k]).wrapping_add(SIM_ADDS[k]);
        }
    }
}

#[cfg(test)]
pub(crate) fn compute_simhash_bytes(data: &[u8]) -> SimHash {
    let gear = gear_table();
    let mask = simhash_mask(data.len() as u64);
    let mut mins = [u64::MAX; 12];
    let mut fp = 0u64;
    let mut seen = 0usize;
    let mut hits = 0usize;
    feed_simhash(data, mask, gear, &mut fp, &mut seen, &mut hits, &mut mins);
    finalize_simhash(&mut mins, hits, &data[..data.len().min(65_536)]);
    mins
}

/// Streams up to 12 MiB (whole file when <= 16 MiB, else head/mid/tail 4 MiB
/// slices) to compute a shift-invariant SimHash fingerprint with bounded RAM.
pub(crate) fn compute_simhash_file(path: &Path) -> Option<SimHash> {
    let meta = std::fs::metadata(path).ok()?;
    let len = meta.len();
    if len == 0 {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let gear = gear_table();
    let mask = simhash_mask(len);
    let mut mins = [u64::MAX; 12];
    let mut hits = 0usize;
    let mut buf = [0u8; 64 * 1024];
    let mut fallback_head = Vec::new();

    let mut scan_span = |file: &mut std::fs::File, offset: u64, max_bytes: usize| -> Option<()> {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut fp = 0u64;
        let mut seen = 0usize;
        let mut left = max_bytes;
        while left > 0 {
            let take = left.min(buf.len());
            let n = file.read(&mut buf[..take]).ok()?;
            if n == 0 {
                break;
            }
            if fallback_head.len() < 65_536 {
                let need = (65_536 - fallback_head.len()).min(n);
                fallback_head.extend_from_slice(&buf[..need]);
            }
            feed_simhash(
                &buf[..n],
                mask,
                gear,
                &mut fp,
                &mut seen,
                &mut hits,
                &mut mins,
            );
            left -= n;
        }
        Some(())
    };

    if len <= (16 << 20) {
        scan_span(&mut f, 0, len as usize)?;
    } else {
        let mid = (len - SIMHASH_SLICE_BYTES as u64) / 2;
        let tail = len - SIMHASH_SLICE_BYTES as u64;
        scan_span(&mut f, 0, SIMHASH_SLICE_BYTES)?;
        scan_span(&mut f, mid, SIMHASH_SLICE_BYTES)?;
        scan_span(&mut f, tail, SIMHASH_SLICE_BYTES)?;
    }

    finalize_simhash(&mut mins, hits, &fallback_head);
    Some(mins)
}

pub(crate) fn simhash_overlap(a: &SimHash, b: &SimHash) -> f32 {
    let mut eq = 0u32;
    for k in 0..12 {
        if a[k] == b[k] {
            eq += 1;
        }
    }
    (eq as f32) / 12.0
}

/// A zip goes up raw, and only patches once inflated.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn is_zip(path: &Path) -> bool {
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == b"PK\x03\x04"
}

/// True when a raw file is worth keeping in `BaseStore` for future delta bases.
/// Keeps containers (ZIP, GZIP, PNG, VOX, embedded zlib) and opaque binary
/// saves, while skipping JPEGs (`lepton-jpeg`) and immutable media formats.
pub(crate) fn keeps_raw_base(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    if n < 16 {
        return false;
    }
    let head = &buf[..n];
    if hoard_deflate::is_jpeg_head(head)
        || head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || head.starts_with(b"OggS")
        || head.starts_with(b"ID3")
        || head.starts_with(b"GIF8")
        || head.starts_with(b"BIK")
        || head.starts_with(b"KB2")
        || head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        || (head.len() >= 12 && &head[4..8] == b"ftyp")
        || (head.len() >= 12
            && &head[0..4] == b"RIFF"
            && (&head[8..12] == b"WEBP" || &head[8..12] == b"AVI "))
    {
        return false;
    }
    true
}

// ---- Buzhash(32) CDC bottom-64 MinHash sketches and path normalization

#[inline]
fn hash_chunk_fast(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ (bytes.len() as u64);
    let mut i = 0usize;
    while i + 8 <= bytes.len() {
        let v = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        h ^= v;
        h = h.wrapping_mul(0x1000_0000_01b3);
        i += 8;
    }
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
        i += 1;
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

fn scan_cdc_span(
    span: &[u8],
    heap: &mut BinaryHeap<u64>,
    extras: &mut Vec<u64>,
    capture_edges: bool,
) {
    use hoard_deflate::delta5::{buz_init, is_constant_bytes, BUZ, BUZ_R32};
    if span.len() < 64 {
        return;
    }
    let mut push_min = |h: u64| {
        if heap.len() < CDC_SKETCH_K {
            heap.push(h);
        } else if let Some(&top) = heap.peek() {
            if h < top {
                heap.pop();
                heap.push(h);
            }
        }
    };

    const MASK: u64 = 0x7f;
    let mut chunk_start = 0usize;
    let mut last4 = [0u64; 4];
    let mut last4_cnt = 0usize;
    let mut h = buz_init(&span[..32]);
    let mut pos = 32usize;
    let len = span.len();
    while pos < len {
        let clen = pos - chunk_start;
        if (clen >= 32 && (h & MASK) == 0) || clen >= 1024 {
            let chunk = &span[chunk_start..pos];
            if !is_constant_bytes(chunk) {
                let ch = hash_chunk_fast(chunk);
                if capture_edges && extras.len() < 6 {
                    extras.push(ch);
                }
                last4[last4_cnt & 3] = ch;
                last4_cnt += 1;
                push_min(ch);
            }
            chunk_start = pos;
            if pos + 32 >= len {
                break;
            }
            h = buz_init(&span[pos..pos + 32]);
            pos += 32;
            continue;
        }
        let out_b = span[pos - 32];
        let in_b = span[pos];
        h = h.rotate_left(1) ^ BUZ_R32[out_b as usize] ^ BUZ[in_b as usize];
        pos += 1;
    }
    if chunk_start < len {
        let chunk = &span[chunk_start..len];
        if chunk.len() >= 8 && !is_constant_bytes(chunk) {
            let ch = hash_chunk_fast(chunk);
            if capture_edges && extras.len() < 6 {
                extras.push(ch);
            }
            last4[last4_cnt & 3] = ch;
            last4_cnt += 1;
            push_min(ch);
        }
    }
    if capture_edges {
        for &ch in last4.iter().take(last4_cnt.min(4)) {
            extras.push(ch);
        }
    }
}

pub(crate) fn compute_cdc_sketch_bytes(payload: &[u8]) -> Vec<u64> {
    use hoard_deflate::delta5::is_constant_bytes;
    if payload.is_empty() {
        return Vec::new();
    }
    let mut heap: BinaryHeap<u64> = BinaryHeap::with_capacity(CDC_SKETCH_K + 1);
    let mut extras: Vec<u64> = Vec::with_capacity(12);

    if payload.len() < 1024 {
        let w = payload.len().min(8);
        let step = if payload.len() <= 256 { 1 } else { 2 };
        let mut i = 0usize;
        let mut seen = HashMap::with_capacity(64);
        while i + w <= payload.len() {
            let chunk = &payload[i..i + w];
            if !is_constant_bytes(chunk) {
                let ch = hash_chunk_fast(chunk);
                if seen.insert(ch, ()).is_none() {
                    if extras.len() < 4 {
                        extras.push(ch);
                    }
                    if heap.len() < CDC_SKETCH_K {
                        heap.push(ch);
                    } else if let Some(&top) = heap.peek() {
                        if ch < top {
                            heap.pop();
                            heap.push(ch);
                        }
                    }
                }
            }
            i += step;
        }
    } else if payload.len() <= 12 << 20 {
        scan_cdc_span(payload, &mut heap, &mut extras, true);
    } else {
        let mid = (payload.len() - CDC_SKETCH_SLICE_BYTES) / 2;
        let tail = payload.len() - CDC_SKETCH_SLICE_BYTES;
        scan_cdc_span(&payload[..CDC_SKETCH_SLICE_BYTES], &mut heap, &mut extras, true);
        scan_cdc_span(
            &payload[mid..mid + CDC_SKETCH_SLICE_BYTES],
            &mut heap,
            &mut extras,
            false,
        );
        scan_cdc_span(
            &payload[tail..tail + CDC_SKETCH_SLICE_BYTES],
            &mut heap,
            &mut extras,
            true,
        );
    }

    let mut out: Vec<u64> = heap.into_vec();
    out.extend_from_slice(&extras);
    out.sort_unstable();
    out.dedup();
    out
}

/// Computes `(cdc_sketch, kind_tag)` for `path`, unwrapping containers up to
/// 16 MiB so renamed ZIP, GZIP, PNG (including ancillary chunks), and embedded
/// zlib saves match on their uncompressed content.
pub(crate) fn compute_cdc_sketch_file(path: &Path) -> Option<(Vec<u64>, u8)> {
    let meta = std::fs::metadata(path).ok()?;
    let len = meta.len();
    if len == 0 {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 4096];
    let n = f.read(&mut head).ok()?;
    let h = &head[..n];
    if hoard_deflate::is_jpeg_head(h) {
        return Some((Vec::new(), 2));
    }

    if len <= (16 << 20) && hoard_deflate::v3_container::may_be_v3_container(h) {
        if let Ok(full) = std::fs::read(path) {
            if let Some(inflated) =
                hoard_deflate::v3_container::quick_inflate_for_sketch(&full, 16 << 20)
            {
                return Some((compute_cdc_sketch_bytes(&inflated), 1));
            }
            return Some((compute_cdc_sketch_bytes(&full), 0));
        }
    }

    if len <= (12 << 20) {
        let full = std::fs::read(path).ok()?;
        return Some((compute_cdc_sketch_bytes(&full), 0));
    }

    // Large file (> 12 MiB): sample head, mid, and tail 4 MiB spans.
    let mut heap: BinaryHeap<u64> = BinaryHeap::with_capacity(CDC_SKETCH_K + 1);
    let mut extras: Vec<u64> = Vec::with_capacity(12);
    let mut buf = vec![0u8; CDC_SKETCH_SLICE_BYTES];
    let offsets = [
        (0u64, true),
        ((len - CDC_SKETCH_SLICE_BYTES as u64) / 2, false),
        (len - CDC_SKETCH_SLICE_BYTES as u64, true),
    ];
    for (off, capture) in offsets {
        if f.seek(SeekFrom::Start(off)).is_err() {
            continue;
        }
        let mut filled = 0usize;
        while filled < buf.len() {
            match f.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(k) => filled += k,
                Err(_) => break,
            }
        }
        scan_cdc_span(&buf[..filled], &mut heap, &mut extras, capture);
    }
    let mut out: Vec<u64> = heap.into_vec();
    out.extend_from_slice(&extras);
    out.sort_unstable();
    out.dedup();
    Some((out, 0))
}

pub(crate) fn cdc_sketch_overlap(a: &[u64], b: &[u64]) -> usize {
    let (mut i, mut j, mut hits) = (0usize, 0usize, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                hits += 1;
                i += 1;
                j += 1;
            }
        }
    }
    hits
}

pub(crate) fn normalize_stem(rel_path: &str) -> (String, String) {
    let p = Path::new(rel_path);
    let parent = p
        .parent()
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut name = p
        .file_name()
        .map(|x| x.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    const EXTS: &[&str] = &[
        ".gz", ".bz2", ".xz", ".zst", ".lz4", ".zip", ".bak", ".old", ".tmp", ".orig", ".copy",
        ".save", ".swp", ".prev", ".new", ".1", ".2", ".3", ".4", ".5", ".6", ".7", ".8", ".9",
        ".0",
    ];
    loop {
        let mut stripped = false;
        for ext in EXTS {
            if name.len() > ext.len() && name.ends_with(ext) {
                name.truncate(name.len() - ext.len());
                stripped = true;
                break;
            }
        }
        if !stripped {
            if let Some(dot) = name.rfind('.') {
                if dot > 0 && name[dot + 1..].bytes().all(|b| b.is_ascii_digit()) {
                    name.truncate(dot);
                    stripped = true;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    let stem = if let Some(dot) = name.rfind('.') {
        if dot > 0 {
            &name[..dot]
        } else {
            &name
        }
    } else {
        &name
    };
    let mut s = stem.to_string();
    while let Some(c) = s.chars().last() {
        if c.is_ascii_digit() || c == '_' || c == '-' || c == '.' {
            s.pop();
        } else {
            break;
        }
    }
    if s.ends_with('v') && s.len() > 2 {
        let prev = s.as_bytes()[s.len() - 2];
        if prev == b'_' || prev == b'-' || prev == b'.' {
            s.truncate(s.len() - 2);
        }
    }
    let key = if s.is_empty() { name } else { s };
    let full = if parent.is_empty() {
        key.clone()
    } else {
        format!("{parent}/{key}")
    };
    (full, key)
}

pub(crate) fn dir_ext_key(rel_path: &str) -> String {
    let p = Path::new(rel_path);
    let parent = p
        .parent()
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|x| x.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    format!("{parent}\0{ext}")
}

fn extension(rel: &str) -> Option<&str> {
    let name = rel.rsplit('/').next()?;
    name.rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty())
}

fn index_path(root: &Path) -> Option<PathBuf> {
    let root = crate::filegroup::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let key = hex::encode(Sha256::digest(root.to_string_lossy().as_bytes()));
    Some(
        crate::config::CliConfig::cache_dir()
            .ok()?
            .join("bases")
            .join("index")
            .join(format!("{}.json", &key[..32])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, BaseStore) {
        let dir = tempfile::tempdir().unwrap();
        let s = BaseStore {
            dir: dir.path().to_path_buf(),
        };
        (dir, s)
    }

    fn keep(s: &BaseStore, content: &[u8]) -> String {
        let sha = hex::encode(Sha256::digest(content));
        let tmp = s.dir.join("incoming");
        std::fs::write(&tmp, zstd::encode_all(content, 3).unwrap()).unwrap();
        s.adopt(&sha, &tmp);
        sha
    }

    #[test]
    fn a_copy_comes_back_only_if_it_still_hashes() {
        let (_d, s) = store();
        let sha = keep(&s, b"the old save");
        assert_eq!(s.load(&sha).as_deref(), Some(&b"the old save"[..]));
        std::fs::write(s.file(&sha), zstd::encode_all(&b"tampered"[..], 3).unwrap()).unwrap();
        assert_eq!(s.load(&sha), None);
        assert!(!s.has(&sha), "a damaged copy is dropped");
    }

    #[tokio::test]
    async fn a_raw_copy_is_checked_like_a_compressed_one() {
        let (d, s) = store();
        let src = d.path().join("save.zip");
        std::fs::write(&src, b"PK\x03\x04 a zip").unwrap();
        let sha = hex::encode(Sha256::digest(b"PK\x03\x04 a zip"));
        s.keep_file(&sha, &src).await;
        assert!(is_zip(&src));
        assert_eq!(s.load(&sha).as_deref(), Some(&b"PK\x03\x04 a zip"[..]));
        std::fs::write(s.raw_file(&sha), b"changed since").unwrap();
        assert_eq!(s.load(&sha), None);
        assert!(!s.has(&sha));
        assert!(src.exists(), "the original is never touched");
    }

    #[test]
    fn a_file_patches_against_its_own_copy_first() {
        let (_d, s) = store();
        let own = keep(&s, b"own");
        let sibling = keep(&s, b"sibling");
        let mut kf = Keyframes::default();
        kf.set("saves/Autosave1.fos", &sibling);
        kf.set("saves/Quicksave.fos", &own);
        assert_eq!(kf.candidate("saves/Quicksave.fos", &s), Some(own.clone()));
        // A new name falls back to the newest copy with its extension.
        assert!(kf.candidate("saves/Autosave2.fos", &s).is_some());
        assert_eq!(kf.candidate("saves/notes.txt", &s), None);
        kf.forget_sha(&own);
        assert_ne!(kf.candidate("saves/Quicksave.fos", &s), Some(own));
    }

    #[test]
    fn simhash_matches_renamed_and_shifted_saves_across_extensions() {
        let (d, s) = store();
        let mut x = 12345u64;
        let base_a: Vec<u8> = (0..(128 * 1024))
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                (x >> 33) as u8
            })
            .collect();
        let mut y = 99999u64;
        let base_b: Vec<u8> = (0..(128 * 1024))
            .map(|_| {
                y = y.wrapping_mul(6364136223846793005).wrapping_add(1);
                (y >> 33) as u8
            })
            .collect();

        let sha_a = keep(&s, &base_a);
        let sha_b = keep(&s, &base_b);
        let fp_a = compute_simhash_bytes(&base_a);
        let fp_b = compute_simhash_bytes(&base_b);
        assert!(simhash_overlap(&fp_a, &fp_b) < 0.2);

        let mut kf = Keyframes::default();
        kf.set_with_fp("slot_old.sav", &sha_a, Some(fp_a));
        kf.set_with_fp("unrelated.bin", &sha_b, Some(fp_b));

        // Insert a 512-byte prefix and flip a mid-file slice so fixed offsets shift.
        let mut rotated = vec![0x77u8; 512];
        rotated.extend_from_slice(&base_a);
        rotated[40_000..40_256].fill(0xaa);
        let rot_path = d.path().join("uuid-99182736.newext");
        std::fs::write(&rot_path, &rotated).unwrap();
        let fp_rot = compute_simhash_file(&rot_path).unwrap();
        assert!(simhash_overlap(&fp_a, &fp_rot) >= SIMHASH_MIN_OVERLAP);

        // Even with a brand new filename and extension, SimHash selects base_a.
        assert_eq!(
            kf.candidate_for("uuid-99182736.newext", Some(&fp_rot), &s),
            Some(sha_a)
        );
    }

    #[test]
    fn keeps_raw_base_accepts_gzip_and_rejects_jpeg() {
        let d = tempfile::tempdir().unwrap();
        let gz = d.path().join("world.sav");
        let mut gz_bytes = vec![0x1f, 0x8b, 0x08, 0x00];
        gz_bytes.extend_from_slice(&[0u8; 32]);
        std::fs::write(&gz, &gz_bytes).unwrap();
        assert!(keeps_raw_base(&gz));

        let jpg = d.path().join("shot.jpg");
        let mut jpg_bytes = vec![0xff, 0xd8, 0xff, 0xe0];
        jpg_bytes.extend_from_slice(&[0u8; 5000]);
        std::fs::write(&jpg, &jpg_bytes).unwrap();
        assert!(!keeps_raw_base(&jpg));
    }
}
