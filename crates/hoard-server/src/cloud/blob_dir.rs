//! Blob bytes in a mounted folder (the Hetzner Storage Box, over SMB) instead
//! of R2.
//!
//! A folder has no presigned URLs, so this server stands in for the bucket. It
//! mints links of the same shape as R2's ([`PresignedUrl`]) pointing at
//! `/v1/cloud/obj/{token}` under `public_url`, and answers them itself
//! (`routes::blob_dir`). The token carries the method, the key, the expiry and
//! whether a PUT may only create, under an HMAC: it is the whole credential,
//! as the signature is in an R2 link. No client knows the difference. They
//! already PUT and GET whatever URL they are handed with the headers that come
//! with it, and read a 412 on a conditional PUT as "already stored".
//!
//! `public_url` is a hostname of its own, not `api.hoard.services`: Cloudflare's
//! proxy refuses a request body over 100 MB, and on 20-12-2026 the bucket held
//! 44 blobs above that, from 30 accounts, the largest 3 GB.
//!
//! A key is its path under `root`, segment by segment. Writes land in
//! `root/.tmp` and are renamed into place, so nobody ever reads half a blob.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use time::OffsetDateTime;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

use super::r2::PresignedUrl;

type HmacSha256 = Hmac<Sha256>;

/// R2 takes at most 5 GB in one PUT, so no client sends more. Past that a
/// leaked link could only be filling the box.
pub const MAX_PUT_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// Must exist in `root` before the folder is used. A mount that failed leaves
/// an empty directory behind, and blobs written there would sit on the
/// server's own disk, or in the container's, and be lost on the next deploy.
pub const MARKER: &str = ".hoard-blob-dir";

const TMP: &str = ".tmp";
const CHUNK: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Grant {
    pub method: Method,
    pub key: String,
    pub only_if_absent: bool,
}

#[derive(Debug)]
pub enum Write {
    Stored(u64),
    AlreadyThere,
    /// The body did not match the length the caller expected. Nothing kept.
    WrongLength(u64),
    /// Reading the body failed: the client went away, or the server-side
    /// reader broke. Nothing kept.
    ReadFailed(std::io::Error),
}

pub struct BlobDir {
    root: PathBuf,
    tmp: PathBuf,
    public_url: String,
    signing_key: Vec<u8>,
    default_ttl: Duration,
}

impl BlobDir {
    pub fn open(
        root: &Path,
        public_url: &str,
        secret: &str,
        default_ttl: Duration,
    ) -> Result<Self> {
        if secret.is_empty() {
            bail!("cloud.blob_dir: no secret to sign links with");
        }
        let public_url = public_url.trim_end_matches('/');
        if !(public_url.starts_with("https://") || public_url.starts_with("http://")) {
            bail!("cloud.blob_dir.public_url must be an http(s) URL, got {public_url:?}");
        }
        if !root.join(MARKER).is_file() {
            bail!(
                "{} has no {MARKER}: not the folder it should be, or its mount is missing",
                root.display()
            );
        }
        let tmp = root.join(TMP);
        std::fs::create_dir_all(&tmp).with_context(|| format!("mkdir {}", tmp.display()))?;
        Ok(Self {
            root: root.to_path_buf(),
            tmp,
            public_url: public_url.to_string(),
            signing_key: format!("hoard-blob-dir:{secret}").into_bytes(),
            default_ttl,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Keys come from this server's own key builders, but a token is decoded
    /// from a URL, so every segment is checked anyway. A leading dot is refused
    /// too: that is `.tmp` and the marker.
    fn path_for(&self, key: &str) -> Result<PathBuf> {
        let mut path = self.root.clone();
        for seg in key.split('/') {
            if seg.is_empty() || seg.starts_with('.') || seg.contains(['\\', '\0']) {
                bail!("blob dir: refusing key {key:?}");
            }
            path.push(seg);
        }
        Ok(path)
    }

    pub async fn head(&self, key: &str) -> Result<Option<i64>> {
        let path = self.path_for(key)?;
        match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_file() => Ok(Some(m.len() as i64)),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("blob dir: stat {key}")),
        }
    }

    /// The object and its length, or `None` when this folder doesn't have it.
    pub async fn open_object(&self, key: &str) -> Result<Option<(tokio::fs::File, u64)>> {
        let path = self.path_for(key)?;
        let file = match tokio::fs::File::open(&path).await {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("blob dir: open {key}")),
        };
        let meta = file.metadata().await?;
        if !meta.is_file() {
            return Ok(None);
        }
        Ok(Some((file, meta.len())))
    }

    /// Stage `reader` in `.tmp`, flush it, and move it to `key`.
    ///
    /// With `only_if_absent` an object already at `key` stays as it is. That is
    /// checked twice, before reading a byte and again at the move, so a body
    /// that took minutes to arrive cannot replace what a quicker PUT committed
    /// in the meantime.
    pub async fn write<R>(
        &self,
        key: &str,
        reader: R,
        only_if_absent: bool,
        expect_len: Option<u64>,
    ) -> Result<Write>
    where
        R: AsyncRead + Unpin,
    {
        let dest = self.path_for(key)?;
        if only_if_absent && self.head(key).await?.is_some() {
            return Ok(Write::AlreadyThere);
        }
        let staged = self.tmp.join(uuid::Uuid::new_v4().to_string());
        let result = stage_and_place(&staged, &dest, reader, only_if_absent, expect_len).await;
        if !matches!(result, Ok(Write::Stored(_))) {
            let _ = tokio::fs::remove_file(&staged).await;
        }
        result.with_context(|| format!("blob dir: write {key}"))
    }

    pub async fn delete(&self, key: &str) -> Result<()> {
        let path = self.path_for(key)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("blob dir: delete {key}")),
        }
    }

    /// `(key, size, modified_unix)` for every object under the folder key
    /// `prefix` (`blobs/<user>/`), at any depth.
    pub async fn list(&self, prefix: &str) -> Result<Vec<(String, i64, i64)>> {
        let prefix = prefix.trim_end_matches('/').to_string();
        let dir = self.path_for(&prefix)?;
        tokio::task::spawn_blocking(move || walk(&dir, &prefix)).await?
    }

    /// The names of the folders directly under the folder key `prefix`.
    pub async fn subfolders(&self, prefix: &str) -> Result<Vec<String>> {
        let dir = self.path_for(prefix.trim_end_matches('/'))?;
        tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
            let entries = match std::fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => return Err(e).with_context(|| format!("read_dir {}", dir.display())),
            };
            let mut out = Vec::new();
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        out.push(name.to_string());
                    }
                }
            }
            Ok(out)
        })
        .await?
    }

    /// Staged files older than a day belong to PUTs that died halfway.
    pub async fn sweep_tmp(&self) -> Result<usize> {
        let tmp = self.tmp.clone();
        tokio::task::spawn_blocking(move || -> Result<usize> {
            let cutoff = std::time::SystemTime::now() - Duration::from_secs(24 * 3600);
            let mut removed = 0;
            for entry in std::fs::read_dir(&tmp)? {
                let entry = entry?;
                let old = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t < cutoff);
                if old && std::fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
            Ok(removed)
        })
        .await?
    }

    pub fn presign(
        &self,
        method: Method,
        key: &str,
        ttl: Option<Duration>,
        only_if_absent: bool,
    ) -> Result<PresignedUrl> {
        self.path_for(key)?;
        let ttl = ttl.unwrap_or(self.default_ttl);
        let exp = OffsetDateTime::now_utc().unix_timestamp() + ttl.as_secs() as i64;
        let only_if_absent = only_if_absent && method == Method::Put;
        let token = mint(&self.signing_key, method, key, exp, only_if_absent);
        // The token already holds the condition, so the header changes nothing
        // here. It is sent for the client: a 412 only reads as "already stored"
        // on a link that carries headers.
        let mut headers = BTreeMap::new();
        if only_if_absent {
            headers.insert("if-none-match".to_string(), "*".to_string());
        }
        Ok(PresignedUrl {
            method: match method {
                Method::Get => "GET",
                Method::Put => "PUT",
            }
            .to_string(),
            url: format!("{}/v1/cloud/obj/{token}", self.public_url),
            expires_in_secs: ttl.as_secs(),
            headers,
        })
    }

    pub fn verify(&self, token: &str) -> Option<Grant> {
        verify(
            &self.signing_key,
            token,
            OffsetDateTime::now_utc().unix_timestamp(),
        )
    }
}

async fn stage_and_place<R>(
    staged: &Path,
    dest: &Path,
    mut reader: R,
    only_if_absent: bool,
    expect_len: Option<u64>,
) -> Result<Write>
where
    R: AsyncRead + Unpin,
{
    let mut file = tokio::fs::File::create(staged)
        .await
        .with_context(|| format!("create {}", staged.display()))?;
    // A loop rather than `tokio::io::copy`, to tell a body that stopped
    // arriving (the client's doing) from a write that failed (ours).
    let mut buf = vec![0u8; CHUNK];
    let mut written: u64 = 0;
    loop {
        let n = match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => return Ok(Write::ReadFailed(e)),
        };
        file.write_all(&buf[..n]).await?;
        written += n as u64;
        if expect_len.is_some_and(|want| written > want) {
            return Ok(Write::WrongLength(written));
        }
    }
    if expect_len.is_some_and(|want| written != want) {
        return Ok(Write::WrongLength(written));
    }
    file.flush().await?;
    let file = file.into_std().await;
    let (staged, dest) = (staged.to_path_buf(), dest.to_path_buf());
    tokio::task::spawn_blocking(move || -> Result<Write> {
        crate::store::flushed(file.sync_all())?;
        drop(file);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("mkdir {}", parent.display()))?;
        }
        // Check, then rename: the gap between the two is far shorter than any
        // upload. Not a hard link, which would fail on its own if the name were
        // taken: on the Storage Box's SMB mount a file read right after a
        // linking once answered EINVAL (20-12-2026), and a blob that cannot be
        // read is worse than this gap.
        if only_if_absent {
            match std::fs::symlink_metadata(&dest) {
                Ok(_) => return Ok(Write::AlreadyThere),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e).with_context(|| format!("stat {}", dest.display())),
            }
        }
        std::fs::rename(&staged, &dest)
            .with_context(|| format!("rename into {}", dest.display()))?;
        Ok(Write::Stored(written))
    })
    .await?
}

fn walk(dir: &Path, key_prefix: &str) -> Result<Vec<(String, i64, i64)>> {
    let mut out = Vec::new();
    let mut pending = vec![(dir.to_path_buf(), key_prefix.to_string())];
    while let Some((dir, prefix)) = pending.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("read_dir {}", dir.display())),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.') {
                continue;
            }
            let key = format!("{prefix}/{name}");
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                pending.push((entry.path(), key));
                continue;
            }
            // Deleted between the listing and this look: not there any more.
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            out.push((key, meta.len() as i64, modified));
        }
    }
    Ok(out)
}

// ---- tokens

/// `base64url(method:exp:flag:key)` + `.` + `base64url(mac)`. The key goes
/// last because it is the only part that could ever hold a colon.
fn mint(secret: &[u8], method: Method, key: &str, exp: i64, only_if_absent: bool) -> String {
    let m = match method {
        Method::Get => 'G',
        Method::Put => 'P',
    };
    let payload = format!("{m}:{exp}:{}:{key}", u8::from(only_if_absent));
    let mut mac = HmacSha256::new_from_slice(secret).expect("hmac accepts any key");
    mac.update(payload.as_bytes());
    format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(payload.as_bytes()),
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    )
}

fn verify(secret: &[u8], token: &str, now: i64) -> Option<Grant> {
    let (payload_b64, tag_b64) = token.split_once('.')?;
    let payload = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let tag = URL_SAFE_NO_PAD.decode(tag_b64).ok()?;
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(&payload);
    mac.verify_slice(&tag).ok()?;

    let payload = String::from_utf8(payload).ok()?;
    let mut parts = payload.splitn(4, ':');
    let method = match parts.next()? {
        "G" => Method::Get,
        "P" => Method::Put,
        _ => return None,
    };
    let exp: i64 = parts.next()?.parse().ok()?;
    let only_if_absent = match parts.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let key = parts.next()?.to_string();
    if now > exp || key.is_empty() {
        return None;
    }
    Some(Grant {
        method,
        key,
        only_if_absent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> (tempfile::TempDir, BlobDir) {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(MARKER), b"").unwrap();
        let d = BlobDir::open(
            root.path(),
            "https://box.example/",
            "secret",
            Duration::from_secs(3600),
        )
        .unwrap();
        (root, d)
    }

    const KEY: &str = "blobs/00000000-0000-0000-0000-000000000000/ab/abcdef";

    #[test]
    fn refuses_a_folder_without_its_marker() {
        let root = tempfile::tempdir().unwrap();
        let err = BlobDir::open(root.path(), "https://x", "s", Duration::from_secs(60));
        assert!(err.is_err());
    }

    #[test]
    fn tokens_round_trip_and_hold_their_grant() {
        let (_root, d) = dir();
        let put = d.presign(Method::Put, KEY, None, true).unwrap();
        assert!(put.url.starts_with("https://box.example/v1/cloud/obj/"));
        assert_eq!(
            put.headers.get("if-none-match").map(String::as_str),
            Some("*")
        );
        let token = put.url.rsplit('/').next().unwrap();
        assert_eq!(
            d.verify(token),
            Some(Grant {
                method: Method::Put,
                key: KEY.to_string(),
                only_if_absent: true
            })
        );
        let get = d.presign(Method::Get, KEY, None, true).unwrap();
        assert!(get.headers.is_empty(), "a GET is never conditional");
    }

    #[test]
    fn expired_forged_or_foreign_tokens_are_refused() {
        let t = mint(b"k", Method::Get, KEY, 100, false);
        assert!(verify(b"k", &t, 100).is_some());
        assert!(verify(b"k", &t, 101).is_none());
        assert!(verify(b"other", &t, 0).is_none());
        let (_, tag) = t.split_once('.').unwrap();
        let forged = URL_SAFE_NO_PAD.encode(format!("P:100:0:{KEY}"));
        assert!(verify(b"k", &format!("{forged}.{tag}"), 0).is_none());
    }

    #[test]
    fn keys_cannot_leave_the_root() {
        let (_root, d) = dir();
        for bad in [
            "../etc/passwd",
            "blobs/../../x",
            ".tmp/x",
            "a//b",
            "a/.hoard-blob-dir",
            "",
        ] {
            assert!(d.path_for(bad).is_err(), "{bad:?}");
            assert!(d.presign(Method::Get, bad, None, false).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn write_read_list_delete() {
        let (_root, d) = dir();
        let w = d.write(KEY, &b"hello"[..], false, Some(5)).await.unwrap();
        assert!(matches!(w, Write::Stored(5)));
        assert_eq!(d.head(KEY).await.unwrap(), Some(5));
        let (mut f, len) = d.open_object(KEY).await.unwrap().unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).await.unwrap();
        assert_eq!((s.as_str(), len), ("hello", 5));

        let listed = d
            .list("blobs/00000000-0000-0000-0000-000000000000/")
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].0, KEY);
        assert_eq!(listed[0].1, 5);
        assert_eq!(
            d.subfolders("blobs/").await.unwrap(),
            vec!["00000000-0000-0000-0000-000000000000".to_string()]
        );

        d.delete(KEY).await.unwrap();
        d.delete(KEY).await.unwrap();
        assert_eq!(d.head(KEY).await.unwrap(), None);
        assert!(d.list("blobs/nobody/").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_conditional_write_keeps_what_is_there() {
        let (root, d) = dir();
        d.write(KEY, &b"first"[..], true, None).await.unwrap();
        let again = d
            .write(KEY, &b"second, much longer"[..], true, None)
            .await
            .unwrap();
        assert!(matches!(again, Write::AlreadyThere));
        assert_eq!(d.head(KEY).await.unwrap(), Some(5));
        // An unconditional write replaces, as an R2 PUT does.
        d.write(KEY, &b"third"[..], false, None).await.unwrap();
        assert_eq!(std::fs::read(root.path().join(KEY)).unwrap(), b"third");
        assert_eq!(std::fs::read_dir(root.path().join(TMP)).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_body_of_the_wrong_length_leaves_nothing() {
        let (root, d) = dir();
        let short = d.write(KEY, &b"abc"[..], true, Some(4)).await.unwrap();
        assert!(matches!(short, Write::WrongLength(3)));
        let long = d.write(KEY, &b"abcde"[..], true, Some(4)).await.unwrap();
        assert!(matches!(long, Write::WrongLength(5)));
        assert_eq!(d.head(KEY).await.unwrap(), None);
        assert_eq!(std::fs::read_dir(root.path().join(TMP)).unwrap().count(), 0);
    }
}
