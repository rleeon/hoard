//! Runtime storage, signature verification, and background refresh for
//! `hoard_triage.bin`.
//!
//! Mirrors `catalog.rs` and `install::fetch`: checks `releases/latest` by HTTP
//! redirect (avoiding GitHub's 60 req/h API quota), verifies the minisign
//! Ed25519 signature with Hoard's release key, validates schema and tree bounds,
//! and atomically swaps the cached model. Falls back to the embedded copy when
//! offline or before a release is published.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::model::TriageModel;

/// Check upstream at most once a day, matching the catalogue cadence.
pub const REFRESH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

const MODEL_FILENAME: &str = "hoard_triage.bin";
const META_FILENAME: &str = "hoard_triage.meta.json";
const DEFAULT_RELEASES_URL: &str = "https://github.com/rleeon/hoard-ai/releases";
pub const RELEASES_URL_ENV: &str = "HOARD_AI_RELEASES_URL";

/// Upper bound on downloaded model size so a broken mirror cannot exhaust RAM.
const MAX_MODEL_BYTES: usize = 2 * 1024 * 1024;
const MAX_SIG_BYTES: usize = 16 * 1024;

const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../data/hoard_triage.bin");

#[derive(Debug, Clone)]
pub struct ModelUpdate {
    pub tag: String,
    pub build_id: u32,
    pub schema_version: u32,
    pub size_bytes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ModelMeta {
    version: u8,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    build_id: u32,
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    updated_at: u64,
    #[serde(default)]
    checked_at: u64,
}

static ACTIVE_MODEL: OnceLock<RwLock<Arc<TriageModel>>> = OnceLock::new();

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn releases_url() -> String {
    std::env::var(RELEASES_URL_ENV)
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| v.trim_end_matches('/').to_string())
        .unwrap_or_else(|| DEFAULT_RELEASES_URL.to_string())
}

pub(crate) fn model_cache_path() -> Option<PathBuf> {
    let dir = crate::config::CliConfig::cache_dir().ok()?;
    Some(dir.join(MODEL_FILENAME))
}

fn meta_cache_path() -> Option<PathBuf> {
    let dir = crate::config::CliConfig::cache_dir().ok()?;
    Some(dir.join(META_FILENAME))
}

fn read_meta(path: &Path) -> Option<ModelMeta> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_meta(path: &Path, meta: &ModelMeta) {
    if let Ok(json) = serde_json::to_vec(meta) {
        let _ = crate::atomic_write::write_atomic(path, &json);
    }
}

pub(crate) fn embedded_model() -> TriageModel {
    TriageModel::from_bytes(EMBEDDED_MODEL_BYTES)
        .expect("embedded hoard_triage.bin must parse cleanly")
}

fn load_initial_model() -> Arc<TriageModel> {
    let embedded = embedded_model();
    if let Some(path) = model_cache_path() {
        if let Ok(bytes) = std::fs::read(&path) {
            match TriageModel::from_bytes(&bytes) {
                Ok(cached) if cached.build_id >= embedded.build_id => {
                    tracing::debug!(
                        build_id = cached.build_id,
                        schema = cached.schema_version,
                        "ai_triage: loaded cached runtime model"
                    );
                    return Arc::new(cached);
                }
                Ok(cached) => {
                    tracing::debug!(
                        cached_build = cached.build_id,
                        embedded_build = embedded.build_id,
                        "ai_triage: embedded model is newer than cache; using embedded"
                    );
                }
                Err(e) => {
                    tracing::warn!(error = %e, "ai_triage: cached model invalid; falling back to embedded");
                }
            }
        }
    }
    Arc::new(embedded)
}

/// Active triage model in memory. Swapped atomically after a verified refresh.
pub fn active_model() -> Arc<TriageModel> {
    let lock = ACTIVE_MODEL.get_or_init(|| RwLock::new(load_initial_model()));
    lock.read().map(|g| Arc::clone(&g)).unwrap_or_else(|e| Arc::clone(&e.into_inner()))
}

fn swap_active_model(model: Arc<TriageModel>) {
    if let Some(lock) = ACTIVE_MODEL.get() {
        if let Ok(mut guard) = lock.write() {
            *guard = model;
        }
    } else {
        let _ = ACTIVE_MODEL.set(RwLock::new(model));
    }
}

/// True when no refresh check has happened within [`REFRESH_AFTER`].
pub fn is_stale() -> bool {
    let Some(mp) = meta_cache_path() else {
        return false;
    };
    match read_meta(&mp) {
        Some(meta) => now_secs().saturating_sub(meta.checked_at) >= REFRESH_AFTER.as_secs(),
        None => true,
    }
}

/// Resolve the latest release tag via redirect without spending GitHub API quota.
/// Returns `Ok(None)` when no release has been published yet (404 or no redirect).
async fn resolve_latest_tag(base_url: &str) -> Result<Option<String>> {
    let url = format!("{base_url}/latest");
    let no_follow = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let resp = no_follow.get(&url).send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) else {
        return Ok(None);
    };
    let tag = loc.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if tag.is_empty() || tag == "releases" || tag == "latest" {
        return Ok(None);
    }
    Ok(Some(tag.to_string()))
}

async fn download_bounded(client: &reqwest::Client, url: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let resp = client.get(url).send().await?.error_for_status()?;
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            bail!("remote asset at {url} exceeds {max_bytes} byte cap ({len} bytes)");
        }
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > max_bytes {
        bail!("remote asset at {url} exceeds {max_bytes} byte cap");
    }
    Ok(bytes.to_vec())
}

/// Check `rleeon/hoard-ai` for a newer signed model release, verify its minisign
/// signature against Hoard's release key, validate schema and node bounds, and
/// install it into the cache directory.
pub async fn refresh() -> Result<Option<ModelUpdate>> {
    let model_path = model_cache_path().context("no cache dir on this system")?;
    let meta_path = meta_cache_path().context("no cache dir on this system")?;
    let base_url = releases_url();
    let now = now_secs();

    let prev_meta = read_meta(&meta_path).unwrap_or_default();
    let Some(tag) = resolve_latest_tag(&base_url).await? else {
        let mut m = prev_meta;
        m.version = 1;
        m.checked_at = now;
        write_meta(&meta_path, &m);
        return Ok(None);
    };

    if prev_meta.tag.as_deref() == Some(tag.as_str()) && model_path.is_file() {
        let mut m = prev_meta;
        m.checked_at = now;
        write_meta(&meta_path, &m);
        return Ok(None);
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .build()?;

    let bin_url = format!("{base_url}/download/{tag}/{MODEL_FILENAME}");
    let sig_url = format!("{base_url}/download/{tag}/{MODEL_FILENAME}.minisig");

    let bytes = download_bounded(&client, &bin_url, MAX_MODEL_BYTES)
        .await
        .with_context(|| format!("downloading {MODEL_FILENAME} ({tag})"))?;
    let sig_bytes = download_bounded(&client, &sig_url, MAX_SIG_BYTES)
        .await
        .with_context(|| format!("downloading {MODEL_FILENAME}.minisig ({tag})"))?;

    let sig_text = String::from_utf8_lossy(&sig_bytes);
    crate::install::fetch::verify(&bytes, &sig_text)
        .with_context(|| format!("verifying minisign signature for {MODEL_FILENAME} ({tag})"))?;

    let parsed = TriageModel::from_bytes(&bytes)
        .map_err(|e| anyhow::anyhow!("validating {MODEL_FILENAME} ({tag}): {e}"))?;

    let update = ModelUpdate {
        tag: tag.clone(),
        build_id: parsed.build_id,
        schema_version: parsed.schema_version,
        size_bytes: bytes.len(),
    };

    crate::atomic_write::write_atomic(&model_path, &bytes)
        .with_context(|| format!("saving {}", model_path.display()))?;

    let meta = ModelMeta {
        version: 1,
        tag: Some(tag),
        build_id: parsed.build_id,
        schema_version: parsed.schema_version,
        updated_at: now,
        checked_at: now,
    };
    write_meta(&meta_path, &meta);
    swap_active_model(Arc::new(parsed));

    tracing::info!(
        tag = %update.tag,
        build_id = update.build_id,
        schema = update.schema_version,
        bytes = update.size_bytes,
        "ai_triage: updated model from release"
    );
    Ok(Some(update))
}
