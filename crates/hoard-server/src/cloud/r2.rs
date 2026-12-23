//! Cloudflare R2 client (S3-compatible).
//!
//! R2 speaks the S3 API with a custom endpoint and inline access-key creds.
//! The object plumbing (put/get/head/delete + streaming) lives in the shared
//! [`crate::s3`] module; this wrapper adds only the R2-specific extras:
//! presigned URLs and the cloud key builders.
//!
//! Why presigned URLs: snapshots can be 50+ MB. Funneling those bytes
//! through Fly.io's machines wastes egress (cheap with R2 but not free for
//! us) and saturates a small node's network. The client uploads directly to
//! R2 via a short-lived presigned PUT URL, then calls a small `commit`
//! endpoint that records the version.

use anyhow::{Context, Result};
use aws_sdk_s3::presigning::PresigningConfig;
use std::collections::HashMap;
use std::time::Duration;

use crate::s3::{S3Params, S3};

pub struct R2Store {
    inner: S3,
    default_presign_ttl: Duration,
}

impl R2Store {
    /// Build a client from a `R2Config`. The endpoint URL is what makes this
    /// R2, not S3: without it the SDK would try to hit Amazon.
    pub async fn from_config(cfg: &crate::config::R2Config) -> Result<Self> {
        if cfg.endpoint.is_empty() || cfg.bucket.is_empty() {
            anyhow::bail!("cloud.r2.endpoint and cloud.r2.bucket are required");
        }
        // The secret also keys the blob proxy's link signatures
        // (`routes::blob_proxy`): an empty one would let anybody forge them.
        if cfg.access_key_id.is_empty() || cfg.secret_access_key.is_empty() {
            anyhow::bail!("cloud.r2.access_key_id and cloud.r2.secret_access_key are required");
        }
        let inner = S3::connect(S3Params {
            endpoint: cfg.endpoint.clone(),
            bucket: cfg.bucket.clone(),
            region: cfg.region.clone(),
            access_key_id: cfg.access_key_id.clone(),
            secret_access_key: cfg.secret_access_key.clone(),
            // R2 requires path-style addressing.
            force_path_style: true,
            // R2 implements the full modern S3 dialect (aws-chunked bodies,
            // flexible checksums), so this one client keeps the SDK defaults.
            compat: false,
        })
        .await?;
        Ok(Self {
            inner,
            default_presign_ttl: Duration::from_secs(cfg.presign_ttl_secs.max(60)),
        })
    }

    /// Direct PUT, useful for small objects (export ZIPs, manifests) the
    /// server constructs itself. For user-uploaded snapshots, prefer
    /// `presign_put`.
    pub async fn put_object(&self, key: &str, body: Vec<u8>) -> Result<()> {
        self.inner.put_object(key, body).await
    }

    /// Streaming PUT from a file on disk. Used for account-export ZIPs, which
    /// can be hundreds of MB, and streaming keeps the archive off the heap
    /// (unlike `put_object`, which buffers the whole body in a `Vec<u8>`).
    pub async fn put_file(&self, key: &str, path: &std::path::Path) -> Result<()> {
        self.inner.put_file(key, path).await
    }

    pub async fn get_object(&self, key: &str) -> Result<Vec<u8>> {
        self.inner.get_object(key).await
    }

    /// Bounded-memory async reader over the object body. For streaming a
    /// blob through the decompressing download proxy or the compression
    /// sweep without ever holding it whole in RAM.
    pub async fn get_reader(&self, key: &str) -> Result<impl tokio::io::AsyncBufRead + Unpin> {
        self.inner.get_reader(key).await
    }

    /// Streaming multipart PUT from a reader (atomic: the old object keeps
    /// serving until the multipart completes). Returns bytes written.
    pub async fn put_from_reader<R>(&self, key: &str, reader: R) -> Result<i64>
    where
        R: tokio::io::AsyncRead + Unpin,
    {
        self.inner.put_from_reader(key, reader).await
    }

    pub async fn delete_object(&self, key: &str) -> Result<()> {
        self.inner.delete(key).await
    }

    /// Returns `Some(size)` if the object exists, `None` if it doesn't.
    pub async fn head(&self, key: &str) -> Result<Option<i64>> {
        self.inner.head(key).await
    }

    /// Sizes of every blob this user has in the bucket, keyed by sha256.
    ///
    /// Keys are `blobs/<user>/<shard>/<sha>`, so the last path segment is the
    /// hash and one listing of the user's prefix answers a whole manifest.
    pub async fn blob_sizes(&self, user_id: uuid::Uuid) -> Result<HashMap<String, i64>> {
        let by_key = self.inner.list_sizes(&format!("blobs/{user_id}/")).await?;
        Ok(by_key
            .into_iter()
            .filter_map(|(k, size)| {
                let sha = k.rsplit('/').next()?;
                is_valid_sha256(sha).then(|| (sha.to_string(), size))
            })
            .collect())
    }

    /// Every account that has a blob prefix in the bucket, whether or not the
    /// database still knows it.
    pub async fn blob_owners(&self) -> Result<Vec<uuid::Uuid>> {
        Ok(self
            .inner
            .list_prefixes("blobs/")
            .await?
            .iter()
            .filter_map(|p| {
                p.trim_start_matches("blobs/")
                    .trim_end_matches('/')
                    .parse()
                    .ok()
            })
            .collect())
    }

    /// This user's whole blobs and patch objects, each with its size and
    /// last-modified time, from one listing. Compression staging
    /// (`<key>.ztmp`) is neither, so it never shows up.
    pub async fn objects_with_age(&self, user_id: uuid::Uuid) -> Result<Listing> {
        let listed = self
            .inner
            .list_with_age(&format!("blobs/{user_id}/"))
            .await?;
        let mut out = Listing::default();
        for (k, size, at) in listed {
            let Some(name) = k.rsplit('/').next() else {
                continue;
            };
            if is_valid_sha256(name) {
                out.blobs.push((name.to_string(), size, at));
            } else if let Some(p) = PatchKey::parse(name) {
                out.patches.push((p, size, at));
            }
        }
        Ok(out)
    }

    /// Every key under this user's blob prefix, whatever it holds.
    pub async fn all_blob_keys(&self, user_id: uuid::Uuid) -> Result<Vec<String>> {
        Ok(self
            .inner
            .list_sizes(&format!("blobs/{user_id}/"))
            .await?
            .into_keys()
            .collect())
    }

    /// A PUT link for `key`, good for the presign TTL.
    ///
    /// A link is not spent by using it: until it expires it writes the key
    /// again, however many times, whatever size. Without `only_if_absent` that
    /// includes after the commit that measured and charged the first write, so
    /// one byte could be paid for and five gigabytes left in its place.
    /// `only_if_absent` signs `If-None-Match: *` into the link: the bucket
    /// refuses with 412 once the key holds anything, and since the header is
    /// signed, a PUT that leaves it out fails the signature instead. The caller
    /// has to send every header in [`PresignedUrl::headers`].
    pub async fn presign_put(
        &self,
        key: &str,
        ttl: Option<Duration>,
        only_if_absent: bool,
    ) -> Result<PresignedUrl> {
        let cfg = PresigningConfig::expires_in(ttl.unwrap_or(self.default_presign_ttl))?;
        let mut put = self
            .inner
            .client()
            .put_object()
            .bucket(self.inner.bucket())
            .key(key);
        if only_if_absent {
            put = put.if_none_match("*");
        }
        let req = put
            .presigned(cfg)
            .await
            .with_context(|| format!("r2 presign_put {key}"))?;
        let headers = req
            .headers()
            .filter(|(name, _)| !name.eq_ignore_ascii_case("host"))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.to_string()))
            .collect();
        Ok(PresignedUrl {
            method: "PUT".to_string(),
            url: req.uri().to_string(),
            expires_in_secs: ttl.unwrap_or(self.default_presign_ttl).as_secs(),
            headers,
        })
    }

    pub async fn presign_get(&self, key: &str, ttl: Option<Duration>) -> Result<PresignedUrl> {
        let cfg = PresigningConfig::expires_in(ttl.unwrap_or(self.default_presign_ttl))?;
        let req = self
            .inner
            .client()
            .get_object()
            .bucket(self.inner.bucket())
            .key(key)
            .presigned(cfg)
            .await
            .with_context(|| format!("r2 presign_get {key}"))?;
        Ok(PresignedUrl {
            method: "GET".to_string(),
            url: req.uri().to_string(),
            expires_in_secs: ttl.unwrap_or(self.default_presign_ttl).as_secs(),
            headers: Default::default(),
        })
    }

    pub fn bucket(&self) -> &str {
        self.inner.bucket()
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PresignedUrl {
    pub method: String,
    pub url: String,
    pub expires_in_secs: u64,
    /// Headers signed into the link, which the request must carry as they are.
    /// Empty, and absent from the JSON, for every link but a conditional PUT.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub headers: std::collections::BTreeMap<String, String>,
}

/// Build a deterministic R2 key for a save version. Includes the user id
/// to avoid collisions and to make ad-hoc per-user listings cheap. The
/// suffix is the canonical `.tar.zst` produced by the agent.
pub fn key_for_snapshot(user_id: uuid::Uuid, save_id: &str, version: u64) -> String {
    format!("users/{user_id}/saves/{save_id}/v{version}.tar.zst")
}

/// Build a key for an export ZIP, with a distinct prefix so the cron sweep can
/// scope its work to that folder.
pub fn key_for_export(user_id: uuid::Uuid, job_id: uuid::Uuid) -> String {
    format!("exports/{user_id}/{job_id}.zip")
}

/// Build a deterministic R2 key for a content-addressed file blob. Keyed by
/// the whole-file SHA-256 under a per-user prefix, sharded by the first byte
/// so a single user's blobs spread across 256 folders. Distinct `blobs/`
/// prefix keeps them apart from the legacy `users/.../v{n}.tar.zst` archives.
pub fn key_for_blob(user_id: uuid::Uuid, sha256: &str) -> String {
    let shard = sha256.get(0..2).unwrap_or("00");
    format!("blobs/{user_id}/{shard}/{sha256}")
}

/// Variant object suffix for non-plain content-addressed blobs in R2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VariantTag {
    ZstdPatch,
    InflatedV1,
    InflatedV2,
    LeptonJpeg,
    V3Standalone,
    V3Patch,
}

impl VariantTag {
    pub fn as_tag(self) -> &'static str {
        match self {
            VariantTag::ZstdPatch => "zp",
            VariantTag::InflatedV1 => "zpi",
            VariantTag::InflatedV2 => "zpi2",
            VariantTag::LeptonJpeg => "lep",
            VariantTag::V3Standalone => "v3",
            VariantTag::V3Patch => "vp3",
        }
    }

    pub fn encoding(self) -> &'static str {
        match self {
            VariantTag::ZstdPatch => crate::patch::ENCODING,
            VariantTag::InflatedV1 => crate::patch::INFLATED,
            VariantTag::InflatedV2 => crate::patch::INFLATED_V2,
            VariantTag::LeptonJpeg => crate::patch::LEPTON_JPEG,
            VariantTag::V3Standalone => crate::patch::V3_STANDALONE,
            VariantTag::V3Patch => crate::patch::V3_PATCH,
        }
    }

    pub fn from_encoding(enc: Option<&str>, has_base: bool) -> Option<Self> {
        match (enc, has_base) {
            (Some(e), true) if e == crate::patch::INFLATED => Some(VariantTag::InflatedV1),
            (Some(e), true) if e == crate::patch::INFLATED_V2 => Some(VariantTag::InflatedV2),
            (Some(e), true) if e == crate::patch::V3_PATCH => Some(VariantTag::V3Patch),
            (_, true) => Some(VariantTag::ZstdPatch),
            (Some(e), false) if e == crate::patch::LEPTON_JPEG => Some(VariantTag::LeptonJpeg),
            (Some(e), false) if e == crate::patch::V3_STANDALONE => Some(VariantTag::V3Standalone),
            _ => None,
        }
    }
}

/// Where a patch of `sha256` against `base` lives: a key of its own per base
/// and encoding. Two devices uploading the same new file at once, one whole
/// and one as a patch, or against different bases, would otherwise write
/// different bytes under one key, and the row can only describe one of them.
pub fn key_for_patch(user_id: uuid::Uuid, sha256: &str, base: &str, inflated: bool) -> String {
    let tag = if inflated {
        VariantTag::InflatedV1
    } else {
        VariantTag::ZstdPatch
    };
    key_for_patch_tag(user_id, sha256, base, tag)
}

pub fn key_for_patch_tag(user_id: uuid::Uuid, sha256: &str, base: &str, tag: VariantTag) -> String {
    let shard = sha256.get(0..2).unwrap_or("00");
    format!("blobs/{user_id}/{shard}/{sha256}.{}.{base}", tag.as_tag())
}

/// Dedicated key for a `lepton-jpeg` blob so concurrent raw and lepton uploads
/// of the same JPEG never clobber each other.
pub fn key_for_lepton(user_id: uuid::Uuid, sha256: &str) -> String {
    let shard = sha256.get(0..2).unwrap_or("00");
    format!("blobs/{user_id}/{shard}/{sha256}.lep")
}

/// Dedicated key for a `hoard-v3` standalone blob so concurrent raw and v3
/// uploads of the same content never clobber each other.
pub fn key_for_v3(user_id: uuid::Uuid, sha256: &str) -> String {
    let shard = sha256.get(0..2).unwrap_or("00");
    format!("blobs/{user_id}/{shard}/{sha256}.v3")
}

/// The key a `cloud_blobs` row's bytes live under.
pub fn key_for_row(
    user_id: uuid::Uuid,
    sha256: &str,
    base: Option<&str>,
    encoding: Option<&str>,
) -> String {
    match (base, encoding) {
        (Some(base), enc) => {
            let tag = VariantTag::from_encoding(enc, true).unwrap_or(VariantTag::ZstdPatch);
            key_for_patch_tag(user_id, sha256, base, tag)
        }
        (None, Some(enc)) if enc == crate::patch::LEPTON_JPEG => key_for_lepton(user_id, sha256),
        (None, Some(enc)) if enc == crate::patch::V3_STANDALONE => key_for_v3(user_id, sha256),
        (None, _) => key_for_blob(user_id, sha256),
    }
}

/// A variant object (patch, lepton-jpeg, or hoard-v3), named back from its R2 key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PatchKey {
    pub sha: String,
    pub base: Option<String>,
    pub tag: VariantTag,
}

impl PatchKey {
    pub fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split('.');
        let sha = parts.next()?;
        let tag_str = parts.next()?;
        if !is_valid_sha256(sha) {
            return None;
        }
        if tag_str == "lep" {
            return parts.next().is_none().then(|| Self {
                sha: sha.to_string(),
                base: None,
                tag: VariantTag::LeptonJpeg,
            });
        }
        if tag_str == "v3" {
            return parts.next().is_none().then(|| Self {
                sha: sha.to_string(),
                base: None,
                tag: VariantTag::V3Standalone,
            });
        }
        let base = parts.next()?;
        let tag = match tag_str {
            "zp" => VariantTag::ZstdPatch,
            "zpi" => VariantTag::InflatedV1,
            "zpi2" => VariantTag::InflatedV2,
            "vp3" => VariantTag::V3Patch,
            _ => return None,
        };
        (parts.next().is_none() && is_valid_sha256(base)).then(|| Self {
            sha: sha.to_string(),
            base: Some(base.to_string()),
            tag,
        })
    }

    pub fn from_row(sha: String, base: Option<String>, encoding: Option<&str>) -> Option<Self> {
        let tag = VariantTag::from_encoding(encoding, base.is_some())?;
        Some(Self { sha, base, tag })
    }

    pub fn key(&self, user_id: uuid::Uuid) -> String {
        match &self.base {
            Some(base) => key_for_patch_tag(user_id, &self.sha, base, self.tag),
            None => match self.tag {
                VariantTag::V3Standalone => key_for_v3(user_id, &self.sha),
                _ => key_for_lepton(user_id, &self.sha),
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct Listing {
    /// `(sha, size, last_modified_unix)`.
    pub blobs: Vec<(String, i64, i64)>,
    pub patches: Vec<(PatchKey, i64, i64)>,
}

/// A client-supplied content hash must be exactly 64 lowercase hex chars before
/// it's ever interpolated into an R2 key. R2 treats keys literally (no `..`
/// traversal) and every key is already scoped under the authenticated user's
/// prefix, so this is defense in depth, but it keeps malformed or oversized
/// values out of the keyspace and out of `cloud_blobs`/`file_entries`.
pub fn is_valid_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn snapshot_key_format_stable() {
        let u = Uuid::nil();
        let k = key_for_snapshot(u, "save-abc", 42);
        assert_eq!(
            k,
            "users/00000000-0000-0000-0000-000000000000/saves/save-abc/v42.tar.zst"
        );
    }

    /// `cloud_blobs.r2_key` used to store this string per row (migration 0050
    /// dropped it: ~111 bytes duplicating what these two arguments already
    /// say). That makes this function the only record of where a blob lives,
    /// so its format is now load-bearing for the 127k objects already in the
    /// bucket: change it and they all become unreachable. Pinned here on
    /// purpose. If this test fails, the fix is not to update the expectation.
    #[test]
    fn blob_key_format_stable() {
        let u = Uuid::nil();
        let sha = "ae2bcfee97e4b03b91985c5898168b7466dbd0c4da7e9cd6ca3ab8546ab0fd66";
        assert_eq!(
            key_for_blob(u, sha),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}")
        );
    }

    /// Same as above: rows find their patch objects by this alone.
    #[test]
    fn patch_key_format_stable() {
        let u = Uuid::nil();
        let sha = "ae2bcfee97e4b03b91985c5898168b7466dbd0c4da7e9cd6ca3ab8546ab0fd66";
        let base = "0f".repeat(32);
        let key = key_for_patch(u, sha, &base, true);
        assert_eq!(
            key,
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.zpi.{base}")
        );
        let name = key.rsplit('/').next().unwrap();
        let parsed = PatchKey::parse(name).unwrap();
        assert_eq!(
            (parsed.sha.as_str(), parsed.base.as_deref(), parsed.tag),
            (sha, Some(base.as_str()), VariantTag::InflatedV1)
        );
        assert_eq!(parsed.key(u), key);
        assert_eq!(
            key_for_row(u, sha, Some(&base), Some("zstd-patch")),
            key_for_patch(u, sha, &base, false)
        );
        assert_eq!(
            key_for_row(u, sha, Some(&base), Some("zstd-patch-inflated-v2")),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.zpi2.{base}")
        );
        let parsed_v2 = PatchKey::parse(&format!("{sha}.zpi2.{base}")).unwrap();
        assert_eq!(parsed_v2.tag, VariantTag::InflatedV2);
        assert_eq!(
            key_for_row(u, sha, None, Some("lepton-jpeg")),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.lep")
        );
        let parsed_lep = PatchKey::parse(&format!("{sha}.lep")).unwrap();
        assert_eq!(parsed_lep.tag, VariantTag::LeptonJpeg);
        assert_eq!(parsed_lep.base, None);
        assert_eq!(
            parsed_lep.key(u),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.lep")
        );
        assert_eq!(
            key_for_row(u, sha, None, Some("zstd")),
            key_for_blob(u, sha)
        );
        assert!(PatchKey::parse(&format!("{sha}.ztmp")).is_none());
        assert!(PatchKey::parse(sha).is_none());
    }

    /// A sha shorter than its shard can't panic on the slice: the keyspace is
    /// validated upstream (`is_valid_sha256`), but this path used to be fed
    /// straight from a database column and now runs on every download.
    #[test]
    fn blob_key_survives_a_short_sha() {
        assert_eq!(
            key_for_blob(Uuid::nil(), "a"),
            "blobs/00000000-0000-0000-0000-000000000000/00/a"
        );
    }

    #[test]
    fn export_key_format_stable() {
        let u = Uuid::nil();
        let j = Uuid::nil();
        let k = key_for_export(u, j);
        assert_eq!(
            k,
            "exports/00000000-0000-0000-0000-000000000000/00000000-0000-0000-0000-000000000000.zip"
        );
    }

    #[test]
    fn sha256_validation() {
        let good = "a".repeat(64);
        assert!(is_valid_sha256(&good));
        assert!(is_valid_sha256(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        ));
        assert!(!is_valid_sha256(&"a".repeat(63))); // too short
        assert!(!is_valid_sha256(&"a".repeat(65))); // too long
        assert!(!is_valid_sha256(&"A".repeat(64))); // uppercase rejected
        assert!(!is_valid_sha256(&"g".repeat(64))); // non-hex
        assert!(!is_valid_sha256("../../etc/passwd"));
        assert!(!is_valid_sha256(""));
    }

    #[test]
    fn v3_variant_keys_round_trip() {
        let u = Uuid::nil();
        let sha = "ae".repeat(32);
        let base = "bb".repeat(32);
        assert_eq!(
            key_for_row(u, &sha, None, Some("hoard-v3")),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.v3")
        );
        let parsed_v3 = PatchKey::parse(&format!("{sha}.v3")).unwrap();
        assert_eq!(parsed_v3.tag, VariantTag::V3Standalone);
        assert_eq!(parsed_v3.base, None);
        assert_eq!(
            parsed_v3.key(u),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.v3")
        );
        assert_eq!(
            key_for_row(u, &sha, Some(&base), Some("hoard-patch-v3")),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.vp3.{base}")
        );
        let parsed_vp3 = PatchKey::parse(&format!("{sha}.vp3.{base}")).unwrap();
        assert_eq!(parsed_vp3.tag, VariantTag::V3Patch);
        assert_eq!(parsed_vp3.base.as_deref(), Some(base.as_str()));
        assert_eq!(
            parsed_vp3.key(u),
            format!("blobs/00000000-0000-0000-0000-000000000000/ae/{sha}.vp3.{base}")
        );
    }
}
