//! Where the cloud's blob bytes live: R2, a mounted folder
//! ([`BlobDir`], the Storage Box), or both while one empties into the other.
//!
//! With a folder configured every write goes there, and every read tries it
//! first and falls back to R2. Deletes go to both. That is the whole move from
//! R2 to the Storage Box: new uploads land in the folder from the first
//! request, the old blobs keep serving from R2 until they are copied across,
//! and nothing has to be told where any one blob is. Without a folder this is
//! R2 and nothing else, as it always was.
//!
//! The copy across has to leave alone what the folder already has
//! (`rclone copy --ignore-existing`): the compression sweep rewrites a blob in
//! place, and with a folder its rewrite lands there while R2 keeps the raw
//! original under the same key.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufRead, AsyncRead, BufReader};
use uuid::Uuid;

use super::blob_dir::{self, BlobDir, Write};
use super::r2::{self, Listing, PatchKey, PresignedUrl, R2Store};

pub type Reader = Box<dyn AsyncBufRead + Unpin + Send>;

pub struct Storage {
    r2: Arc<R2Store>,
    dir: Option<BlobDir>,
}

impl Storage {
    pub async fn from_config(cloud: &crate::config::CloudConfig) -> Result<Self> {
        let r2 = Arc::new(R2Store::from_config(&cloud.r2).await?);
        let cfg = &cloud.blob_dir;
        if cfg.root.is_empty() {
            return Ok(Self::r2_only(r2));
        }
        let secret = if cfg.signing_key.is_empty() {
            &cloud.r2.secret_access_key
        } else {
            &cfg.signing_key
        };
        let ttl = Duration::from_secs(cloud.r2.presign_ttl_secs.max(60));
        // A folder that isn't there is worth an error and not a dead server:
        // R2 still takes the uploads, and only blobs already in the folder go
        // missing until it comes back.
        let dir = match BlobDir::open(Path::new(&cfg.root), &cfg.public_url, secret, ttl) {
            Ok(dir) => {
                tracing::info!(root = %cfg.root, url = %cfg.public_url, "blob dir: new blobs go here");
                Some(dir)
            }
            Err(e) => {
                tracing::error!(error = %e, "blob dir: unusable, every blob stays on R2");
                None
            }
        };
        Ok(Self { r2, dir })
    }

    pub fn r2_only(r2: Arc<R2Store>) -> Self {
        Self { r2, dir: None }
    }

    pub fn with_dir(r2: Arc<R2Store>, dir: BlobDir) -> Self {
        Self { r2, dir: Some(dir) }
    }

    pub fn dir(&self) -> Option<&BlobDir> {
        self.dir.as_ref()
    }

    pub fn r2(&self) -> &R2Store {
        &self.r2
    }

    pub async fn put_object(&self, key: &str, body: Vec<u8>) -> Result<()> {
        match &self.dir {
            Some(dir) => stored(dir.write(key, &body[..], false, None).await?),
            None => self.r2.put_object(key, body).await,
        }
    }

    pub async fn put_file(&self, key: &str, path: &Path) -> Result<()> {
        match &self.dir {
            Some(dir) => {
                let file = tokio::fs::File::open(path)
                    .await
                    .with_context(|| format!("open {}", path.display()))?;
                stored(dir.write(key, file, false, None).await?)
            }
            None => self.r2.put_file(key, path).await,
        }
    }

    /// Returns bytes written.
    pub async fn put_from_reader<R>(&self, key: &str, reader: R) -> Result<i64>
    where
        R: AsyncRead + Unpin,
    {
        match &self.dir {
            Some(dir) => match dir.write(key, reader, false, None).await? {
                Write::Stored(n) => Ok(n as i64),
                other => anyhow::bail!("blob dir: write {key}: {other:?}"),
            },
            None => self.r2.put_from_reader(key, reader).await,
        }
    }

    pub async fn get_object(&self, key: &str) -> Result<Vec<u8>> {
        if let Some(dir) = &self.dir {
            if let Some((mut file, len)) = dir.open_object(key).await? {
                let mut out = Vec::with_capacity(len as usize);
                tokio::io::AsyncReadExt::read_to_end(&mut file, &mut out).await?;
                return Ok(out);
            }
        }
        self.r2.get_object(key).await
    }

    pub async fn get_reader(&self, key: &str) -> Result<Reader> {
        if let Some(dir) = &self.dir {
            if let Some((file, _)) = dir.open_object(key).await? {
                return Ok(Box::new(BufReader::with_capacity(256 * 1024, file)));
            }
        }
        Ok(Box::new(self.r2.get_reader(key).await?))
    }

    pub async fn head(&self, key: &str) -> Result<Option<i64>> {
        if let Some(dir) = &self.dir {
            if let Some(size) = dir.head(key).await? {
                return Ok(Some(size));
            }
        }
        self.r2.head(key).await
    }

    /// From both. A key can be in either or in both (the copy across leaves
    /// R2's in place), and whichever is left would go on serving.
    pub async fn delete_object(&self, key: &str) -> Result<()> {
        if let Some(dir) = &self.dir {
            dir.delete(key).await?;
        }
        self.r2.delete_object(key).await
    }

    /// Sizes of this user's blobs where new uploads land, keyed by sha256.
    ///
    /// Only the folder when there is one: this is how a big commit finds the
    /// blobs it just uploaded, and those went to the folder. One uploaded to R2
    /// through a link minted before the folder existed is found anyway, by the
    /// HEAD the commit sends for whatever this doesn't list.
    pub async fn blob_sizes(&self, user_id: Uuid) -> Result<HashMap<String, i64>> {
        let Some(dir) = &self.dir else {
            return self.r2.blob_sizes(user_id).await;
        };
        Ok(dir
            .list(&format!("blobs/{user_id}/"))
            .await?
            .into_iter()
            .filter_map(|(k, size, _)| {
                let sha = k.rsplit('/').next()?;
                r2::is_valid_sha256(sha).then(|| (sha.to_string(), size))
            })
            .collect())
    }

    pub async fn blob_owners(&self) -> Result<Vec<Uuid>> {
        let mut owners = self.r2.blob_owners().await?;
        if let Some(dir) = &self.dir {
            owners.extend(
                dir.subfolders("blobs/")
                    .await?
                    .iter()
                    .filter_map(|name| name.parse::<Uuid>().ok()),
            );
            owners.sort_unstable();
            owners.dedup();
        }
        Ok(owners)
    }

    /// Both places, the folder's copy winning where a key is in each: it is
    /// the newer write.
    pub async fn objects_with_age(&self, user_id: Uuid) -> Result<Listing> {
        let from_r2 = self.r2.objects_with_age(user_id).await?;
        let Some(dir) = &self.dir else {
            return Ok(from_r2);
        };
        let mut blobs: HashMap<String, (i64, i64)> = from_r2
            .blobs
            .into_iter()
            .map(|(sha, size, at)| (sha, (size, at)))
            .collect();
        let mut patches: HashMap<String, (PatchKey, i64, i64)> = from_r2
            .patches
            .into_iter()
            .map(|(p, size, at)| (p.key(user_id), (p, size, at)))
            .collect();
        for (key, size, at) in dir.list(&format!("blobs/{user_id}/")).await? {
            let Some(name) = key.rsplit('/').next() else {
                continue;
            };
            if r2::is_valid_sha256(name) {
                blobs.insert(name.to_string(), (size, at));
            } else if let Some(p) = PatchKey::parse(name) {
                patches.insert(key, (p, size, at));
            }
        }
        Ok(Listing {
            blobs: blobs
                .into_iter()
                .map(|(sha, (size, at))| (sha, size, at))
                .collect(),
            patches: patches.into_values().collect(),
        })
    }

    pub async fn all_blob_keys(&self, user_id: Uuid) -> Result<Vec<String>> {
        let mut keys = self.r2.all_blob_keys(user_id).await?;
        if let Some(dir) = &self.dir {
            keys.extend(
                dir.list(&format!("blobs/{user_id}/"))
                    .await?
                    .into_iter()
                    .map(|(k, _, _)| k),
            );
            keys.sort_unstable();
            keys.dedup();
        }
        Ok(keys)
    }

    /// See [`R2Store::presign_put`] for what `only_if_absent` protects.
    pub async fn presign_put(
        &self,
        key: &str,
        ttl: Option<Duration>,
        only_if_absent: bool,
    ) -> Result<PresignedUrl> {
        match &self.dir {
            Some(dir) => dir.presign(blob_dir::Method::Put, key, ttl, only_if_absent),
            None => self.r2.presign_put(key, ttl, only_if_absent).await,
        }
    }

    /// With a folder, always a link to this server, without looking where the
    /// blob is: a manifest mints one per file, and a stat per file over SMB
    /// would turn a 25,000-file save into seconds of waiting. The link's handler
    /// looks instead, and streams from R2 what the folder doesn't have yet.
    pub async fn presign_get(&self, key: &str, ttl: Option<Duration>) -> Result<PresignedUrl> {
        match &self.dir {
            Some(dir) => dir.presign(blob_dir::Method::Get, key, ttl, false),
            None => self.r2.presign_get(key, ttl).await,
        }
    }
}

fn stored(w: Write) -> Result<()> {
    match w {
        Write::Stored(_) => Ok(()),
        other => anyhow::bail!("blob dir: write failed: {other:?}"),
    }
}
