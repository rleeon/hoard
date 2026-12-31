//! Library half of the snapshot upload flow.
//!
//! The CLI and the desktop app both want to walk a directory, build a
//! multipart body, and POST it to the server. The two diverge on how they
//! present progress (indicatif progress bar vs a Tauri event stream), so we
//! expose the work as an async function with a `progress` callback.
//!
//! State-file bookkeeping (`saves` map in `state.json`) lives here too so the
//! GUI gets it for free.

use anyhow::{anyhow, bail, Context, Result};
use async_compression::Level;
use futures::stream::{self, StreamExt, TryStreamExt};
use futures::FutureExt;
use reqwest::multipart;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use time::OffsetDateTime;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::api::{
    ApiClient, ApiError, CasCommit, CasCompleteBlob, CasFile, CasInit, CloudCasFileEntry,
    CloudCasInit, CloudCasMissingBlob, PutOutcome, RateLimitKind, Snapshot,
};
use crate::filegroup::FileGroup;
use crate::junkdirs;
use crate::state::{CliState, SaveState};
use hoard_core::ids::SaveId;
use hoard_core::kernel::{fileclass, filegroup};
use hoard_core::wire::VersionOrigin;

/// Bounded fan-out for per-file work in the cloud path (hashing local files,
/// PUTting missing blobs). Saves are mostly many small files, so per-file
/// open/read and R2 round-trip latency dominates over raw throughput; a small
/// window hides that latency without saturating the disk or the uplink.
const TRANSFER_CONCURRENCY: usize = 4;

/// Cloud blobs under this size get a wider window of their own: for them the
/// round trip is the whole cost (a 2,706-file save PUT 4 at a time).
pub(crate) const SMALL_BLOB_BYTES: u64 = 1 << 20;
pub(crate) const SMALL_TRANSFER_CONCURRENCY: usize = 16;

/// How many times one blob may be turned away by a request pacer before we stop
/// and let the whole attempt fail.
///
/// This exists so a genuinely misconfigured server (an operator who sets
/// `per_second = 1`, or a proxy that refuses everything) fails fast with a clear
/// error instead of crawling for an hour pretending to work.
const MAX_PACED_RETRIES_PER_BLOB: u32 = 6;

/// Shortest we'll wait after being paced, and the base of the per-blob backoff.
///
/// The pacer's own hint is in whole seconds, so at any sane rate limit it says
/// `0`, true but not something to act on literally. Four workers each waiting
/// ~200 ms converges on roughly 20 requests a second, which is the default limit
/// the server is actually enforcing.
const PACED_RETRY_FLOOR: Duration = Duration::from_millis(200);

/// Ceiling for a single paced wait. Past this, a "slow down" is better handled
/// by failing the attempt and re-arming on the agent's long backoff.
const PACED_RETRY_CEILING: Duration = Duration::from_secs(10);

/// Total time one upload may spend sitting in pacer waits, summed across all
/// its blobs and all workers.
///
/// Summed rather than wall-clock on purpose: wall-clock would also count the
/// transfer itself, so a legitimately slow 4 GB upload would abort the moment
/// anything paced it. This counts only time actually spent blocked.
/// Generous, because the per-blob cap above is what really guards against a
/// hostile server; this one only has to stop a huge folder from crawling
/// indefinitely against a very tight limit. A folder of a few thousand small
/// files paced at 20 requests a second legitimately spends minutes here, and
/// aborting that would be the same bug in a new hat.
const PACED_WAIT_BUDGET: Duration = Duration::from_secs(900);

/// The wait a pacer asked for, if this error is one.
///
/// Only [`RateLimitKind::Paced`] retries here. A budget 429 (bandwidth window,
/// storage quota, loop brake) means the operation does not fit right now, and
/// re-sending the same PUT can only make it worse; those keep travelling up to
/// the agent, which parks the save and comes back later.
fn paced_wait_hint(e: &anyhow::Error) -> Option<u32> {
    if let Some(hint) = e
        .chain()
        .find_map(|c| c.downcast_ref::<ApiError>())
        .and_then(|api| match api {
            ApiError::RateLimited {
                kind: RateLimitKind::Paced,
                retry_after_seconds,
                ..
            } => Some(*retry_after_seconds),
            _ => None,
        })
    {
        return Some(hint);
    }
    // A pacer that answers 429 without draining the body does not read as a 429:
    // the socket dies while we are still writing the PUT and the response goes
    // with it. On Windows always, since the stack discards whatever was already
    // buffered when the RST lands, so the 429 does not exist for us. That is
    // issue #17: a 173-file folder that never finished, with `error writing a
    // body to connection` for its only clue.
    //
    // Treated as pacing with no hint. A genuine network drop lands here too and
    // gets that blob retried a few times, which beats throwing away the whole
    // batch over one stumble; and if it is persistent,
    // `MAX_PACED_RETRIES_PER_BLOB` turns it back into the same failure as before,
    // just a few seconds later.
    is_body_write_reset(e).then_some(0)
}

/// Did the connection die while we were writing the request body?
///
/// Matched on the `io::Error` at the bottom of the chain, never on the text: the
/// message comes in the language of the Windows install (the issue's arrived in
/// German) and comparing localised strings is an expensive way to detect
/// nothing.
fn is_body_write_reset(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        c.downcast_ref::<std::io::Error>().is_some_and(|io| {
            matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionAborted   // WSAECONNABORTED (10053)
                    | std::io::ErrorKind::ConnectionReset // WSAECONNRESET (10054)
                    | std::io::ErrorKind::BrokenPipe // EPIPE, the same case on unix
            )
        })
    })
}

/// Run one blob's upload, retrying it, and only it, while a pacer says "too
/// fast".
///
/// The upload of a save is N independent PUTs, one per missing blob, and N is the
/// user's file count: 122 for a Cyberpunk folder with 46 save slots. The per-IP
/// pacer allows a burst and then a steady rate, so on a fast link the tail of a
/// large upload is *expected* to be turned away a few times. Letting that abort
/// the set (`try_collect` cancels every sibling on the first error) meant a large
/// save could never finish: each attempt got roughly a burst's worth of blobs
/// through, kept none of them (a fresh `upload_id` stages from zero) and
/// re-uploaded everything on the next pass, forever.
///
/// `attempt` is a closure rather than a future, because a retry needs a new body:
/// the file gets re-opened and re-hashed on the way out, so a save the game
/// rewrote mid-upload is still caught by the sha check rather than silently
/// retried with stale bytes.
async fn put_blob_paced<T, F, Fut>(
    relative_path: &str,
    paced_wait_ms: &AtomicU64,
    mut attempt: F,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut retries = 0u32;
    let mut relayed = false;
    loop {
        let err = match attempt().await {
            Ok(v) => return Ok(v),
            Err(e) => e,
        };
        // R2 couldn't be reached and the relay has just opened: once, straight
        // away, with no backoff. If the relay can't be reached either, the
        // error goes up and the agent parks the save as it always did.
        if !relayed && crate::api::relay_opened(&err) {
            relayed = true;
            continue;
        }
        let Some(hint_secs) = paced_wait_hint(&err) else {
            return Err(err);
        };
        if retries >= MAX_PACED_RETRIES_PER_BLOB {
            return Err(err.context(format!(
                "{relative_path}: still being rate limited after {retries} retries: \
                 the server's request limit is too tight for this save's file count"
            )));
        }
        // Honour the server's number when it gave a real one; otherwise back
        // off from the floor. Either way it's capped, so a bogus hint can't
        // park the upload.
        let wait = Duration::from_secs(u64::from(hint_secs))
            .max(PACED_RETRY_FLOOR * 2u32.pow(retries.min(5)))
            .min(PACED_RETRY_CEILING);
        let spent = paced_wait_ms.fetch_add(wait.as_millis() as u64, Ordering::Relaxed);
        if Duration::from_millis(spent) > PACED_WAIT_BUDGET {
            return Err(err.context(format!(
                "{relative_path}: gave up after {}s of rate-limit waiting",
                PACED_WAIT_BUDGET.as_secs()
            )));
        }
        retries += 1;
        tracing::debug!(
            file = relative_path,
            retries,
            wait_ms = wait.as_millis() as u64,
            hint_secs,
            "upload: paced by the server, retrying this blob"
        );
        tokio::time::sleep(wait).await;
    }
}

/// Transient network/proxy retries per individual upload part (or its
/// idempotent `complete`) before giving up on the blob.
const MAX_PART_TRANSIENT_RETRIES: u32 = 3;

fn is_transient_part_error(e: &anyhow::Error) -> bool {
    if let Some(api) = e.chain().find_map(|c| c.downcast_ref::<ApiError>()) {
        return match api {
            ApiError::Server { status, .. } => matches!(*status, 502..=504),
            ApiError::Network(req) => {
                req.is_timeout() || req.is_connect() || req.is_body() || req.is_request()
            }
            _ => false,
        };
    }
    if e.chain()
        .find_map(|c| c.downcast_ref::<reqwest::Error>())
        .is_some_and(|req| {
            req.is_timeout() || req.is_connect() || req.is_body() || req.is_request()
        })
    {
        return true;
    }
    e.chain().any(|c| {
        c.downcast_ref::<std::io::Error>().is_some_and(|io| {
            matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::UnexpectedEof
            )
        })
    })
}

/// Run one upload part (or its idempotent `complete`), retrying both per-IP
/// pacing (429) and transient network/gateway drops so a blip on part 14 of 20
/// never throws away the parts already staged on the server.
async fn put_part_resilient<T, F, Fut>(
    relative_path: &str,
    paced_wait_ms: &AtomicU64,
    mut attempt: F,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut paced_retries = 0u32;
    let mut transient_retries = 0u32;
    loop {
        let err = match attempt().await {
            Ok(v) => return Ok(v),
            Err(e) => e,
        };
        if let Some(hint_secs) = paced_wait_hint(&err) {
            if paced_retries >= MAX_PACED_RETRIES_PER_BLOB {
                return Err(err.context(format!(
                    "{relative_path}: still being rate limited after {paced_retries} retries: \
                     the server's request limit is too tight for this save's file count"
                )));
            }
            let wait = Duration::from_secs(u64::from(hint_secs))
                .max(PACED_RETRY_FLOOR * 2u32.pow(paced_retries.min(5)))
                .min(PACED_RETRY_CEILING);
            let spent = paced_wait_ms.fetch_add(wait.as_millis() as u64, Ordering::Relaxed);
            if Duration::from_millis(spent) > PACED_WAIT_BUDGET {
                return Err(err.context(format!(
                    "{relative_path}: gave up after {}s of rate-limit waiting",
                    PACED_WAIT_BUDGET.as_secs()
                )));
            }
            paced_retries += 1;
            tracing::debug!(
                file = relative_path,
                paced_retries,
                wait_ms = wait.as_millis() as u64,
                hint_secs,
                "upload part: paced by the server, retrying this part"
            );
            tokio::time::sleep(wait).await;
            continue;
        }
        if is_transient_part_error(&err) && transient_retries < MAX_PART_TRANSIENT_RETRIES {
            let wait = Duration::from_millis(500 * 2u64.pow(transient_retries));
            let spent = paced_wait_ms.fetch_add(wait.as_millis() as u64, Ordering::Relaxed);
            if Duration::from_millis(spent) > PACED_WAIT_BUDGET {
                return Err(err);
            }
            transient_retries += 1;
            tracing::debug!(
                file = relative_path,
                transient_retries,
                wait_ms = wait.as_millis() as u64,
                error = %format!("{err:#}"),
                "upload part: transient network error, retrying this part"
            );
            tokio::time::sleep(wait).await;
            continue;
        }
        return Err(err);
    }
}

/// Upload an in-memory encoded payload (patch or lepton) in fixed-size parts
/// when it exceeds the server's `max_upload_part_bytes`.
#[allow(clippy::too_many_arguments)]
async fn cas_upload_bytes_in_parts<F>(
    client: &ApiClient,
    upload_id: &str,
    sha: &str,
    relative_path: &str,
    logical_bytes: u64,
    payload: &[u8],
    part_size: u64,
    encoding: Option<&str>,
    base: Option<&str>,
    paced_wait_ms: &AtomicU64,
    uploaded: &AtomicU64,
    denom: u64,
    progress: &F,
) -> Result<()>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let step = usize::try_from(part_size).unwrap_or(usize::MAX).max(1);
    let total_len = payload.len() as u64;
    let parts = u32::try_from(payload.len().div_ceil(step))
        .context("encoded blob requires too many upload parts")?;
    let base_sha = base
        .map(hoard_core::ids::Sha256::parse)
        .transpose()
        .context("invalid patch base sha256")?;
    let mut reported: u64 = 0;

    for (idx, chunk) in payload.chunks(step).enumerate() {
        let index = idx as u32;
        put_part_resilient(relative_path, paced_wait_ms, || async {
            client
                .cas_upload_blob_part(
                    upload_id,
                    sha,
                    index,
                    reqwest::Body::from(chunk.to_vec()),
                    chunk.len() as u64,
                )
                .await
                .with_context(|| format!("uploading {relative_path} (part {}/{parts})", index + 1))
        })
        .await?;

        let end = ((idx + 1) as u64 * step as u64).min(total_len);
        let target = if index + 1 == parts {
            logical_bytes
        } else {
            (u128::from(end) * u128::from(logical_bytes) / u128::from(total_len.max(1))) as u64
        };
        let delta = target.saturating_sub(reported);
        reported += delta;
        let done = uploaded.fetch_add(delta, Ordering::Relaxed) + delta;
        progress(done, denom);
    }

    let complete = CasCompleteBlob {
        parts,
        encoding: encoding.map(str::to_string),
        base: base_sha,
    };
    put_part_resilient(relative_path, paced_wait_ms, || async {
        client
            .cas_complete_blob_parts(upload_id, sha, &complete)
            .await
            .with_context(|| format!("completing {relative_path}"))
    })
    .await
}

/// Stream a file from disk in fixed-size parts so neither the client nor any
/// proxy/WAF in front has to hold the whole blob in one request.
///
/// When `verify_raw_sha` is true (uncompressed original file), each part clones
/// the running sha256 state before sending and only commits it on success, so a
/// retried part never taints the digest and a save rotated mid-upload is still
/// caught before `complete`.
#[allow(clippy::too_many_arguments)]
async fn cas_upload_file_in_parts<F>(
    client: &ApiClient,
    upload_id: &str,
    sha: &str,
    relative_path: &str,
    path: &Path,
    total_len: u64,
    logical_bytes: u64,
    part_size: u64,
    encoding: Option<&str>,
    verify_raw_sha: bool,
    paced_wait_ms: &AtomicU64,
    uploaded: &AtomicU64,
    denom: u64,
    progress: &F,
) -> Result<()>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let parts = u32::try_from(total_len.div_ceil(part_size))
        .context("file requires too many upload parts")?;
    let mut running = Sent::default();
    let mut reported: u64 = 0;

    for idx in 0..parts {
        let offset = u64::from(idx) * part_size;
        let part_len = part_size.min(total_len - offset);
        let base_digest = running.digest.clone();

        let part_sent = put_part_resilient(relative_path, paced_wait_ms, || {
            let base_digest = base_digest.clone();
            async move {
                let mut file = tokio::fs::File::open(path)
                    .await
                    .with_context(|| format!("opening {}", path.display()))?;
                if verify_raw_sha {
                    let on_disk = file
                        .metadata()
                        .await
                        .with_context(|| format!("stating {}", path.display()))?
                        .len();
                    if on_disk < offset + part_len {
                        return Err(FileChanged {
                            relative_path: relative_path.to_string(),
                            detail: format!("shrank from {total_len} to {on_disk} bytes"),
                        }
                        .into());
                    }
                }
                file.seek(std::io::SeekFrom::Start(offset))
                    .await
                    .with_context(|| format!("seeking {}", path.display()))?;
                let limited = file.take(part_len);
                let sent = std::sync::Arc::new(std::sync::Mutex::new(Sent {
                    digest: base_digest,
                    len: 0,
                    refused: false,
                }));
                let tap = sent.clone();
                let stream = tokio_util::io::ReaderStream::new(limited).inspect_ok(move |chunk| {
                    if verify_raw_sha {
                        if let Ok(mut s) = tap.lock() {
                            s.digest.update(chunk);
                            s.len += chunk.len() as u64;
                        }
                    }
                });
                client
                    .cas_upload_blob_part(
                        upload_id,
                        sha,
                        idx,
                        reqwest::Body::wrap_stream(stream),
                        part_len,
                    )
                    .await
                    .with_context(|| {
                        format!("uploading {relative_path} (part {}/{parts})", idx + 1)
                    })?;
                let out = {
                    let s = sent.lock().map_err(|_| anyhow!("upload hasher poisoned"))?;
                    Sent {
                        digest: s.digest.clone(),
                        len: s.len,
                        refused: s.refused,
                    }
                };
                Ok(out)
            }
        })
        .await?;

        if verify_raw_sha {
            running.digest = part_sent.digest;
            running.len += part_sent.len;
        }

        let target = if idx + 1 == parts {
            logical_bytes
        } else {
            (u128::from(offset + part_len) * u128::from(logical_bytes)
                / u128::from(total_len.max(1))) as u64
        };
        let delta = target.saturating_sub(reported);
        reported += delta;
        let done = uploaded.fetch_add(delta, Ordering::Relaxed) + delta;
        progress(done, denom);
    }

    if verify_raw_sha {
        verify_sent(relative_path, sha, total_len, &running)?;
    }

    let complete = CasCompleteBlob {
        parts,
        encoding: encoding.map(str::to_string),
        base: None,
    };
    put_part_resilient(relative_path, paced_wait_ms, || async {
        client
            .cas_complete_blob_parts(upload_id, sha, &complete)
            .await
            .with_context(|| format!("completing {relative_path}"))
    })
    .await
}

/// The source directory exists but holds no regular files to upload (only empty
/// subdirs, or nothing). Typed so the agent can treat it as "nothing to back up"
/// (a `BackupSkippedEmpty`) rather than a red failure: pushing an empty snapshot
/// would clobber the last good server copy. See `agent::run_backup_with_retry`.
#[derive(Debug, thiserror::Error)]
#[error("no files found in {path}")]
pub struct EmptySource {
    pub path: PathBuf,
}

/// A file changed between being declared and being sent. Typed because the
/// answer is to take that file from a copy ([`Steady`]), not to wait and hope.
#[derive(Debug, thiserror::Error)]
#[error(
    "{relative_path} changed while it was being uploaded ({detail}). \
     Nothing is committed; the next backup will pick up the new contents."
)]
pub struct FileChanged {
    pub relative_path: String,
    pub detail: String,
}

/// The tracked folder cannot be a game's: a whole profile, a system root, an
/// entire Wine or Proton prefix.
///
/// It exists because the structural guard only ran on adding (a manual add, an
/// adoption, a repoint). A row poisoned before the guard existed, or by an add
/// path that forgot to validate, never went through it again and carried on
/// uploading. Reported in aug-2026: a Steam Deck uploading
/// `steamapps/compatdata/423230/pfx`, the whole prefix, 308 MB, for a save of a
/// few KB.
///
/// It is checked on the backup path, before the disk is touched, so it covers
/// both the old rows and any future add that does not validate.
#[derive(Debug, thiserror::Error)]
#[error("refusing to back up {path}: {reason}. Pick the game's own save folder inside it.")]
pub struct UnsafeSource {
    pub path: PathBuf,
    pub reason: String,
}

/// Not a single file in the folder could be read.
///
/// The backup skips unreadable files one by one ([`split_unreadable`]), but when
/// none is left there is no snapshot to upload: publishing an empty version would
/// delete the last good copy in the cloud, just as in [`EmptySource`]. The
/// difference from that one is the reason, and the reason is the only actionable
/// part: "it is empty" sends you to check the path, "it will not be read" sends
/// you to check the file provider. The known trigger is OneDrive Files On-Demand
/// with the provider stopped, which leaves the files there, with their size, and
/// denies the bytes.
#[derive(Debug, thiserror::Error)]
#[error("none of the {count} files in {path} could be read: {first}")]
pub struct UnreadableSource {
    pub path: PathBuf,
    /// How many files the walk enumerated (all of them unreadable).
    pub count: usize,
    /// The first one's error, which is the one that explains the rest.
    pub first: String,
}

/// One file enumerated from the source directory.
#[derive(Debug, Clone)]
pub struct UploadFile {
    /// Forward-slash relative path used as the multipart filename header.
    pub relative_path: String,
    /// Absolute path on disk.
    pub absolute_path: PathBuf,
    /// File size in bytes (read once during the walk so progress totals are correct).
    pub size_bytes: u64,
    /// Last-modified time, captured during the walk. Used only to build the
    /// cheap skip-by-set-hash signature; `None` if the platform/FS didn't
    /// report one.
    pub modified: Option<SystemTime>,
}

/// What a per-save-cap trim left out of an upload. See
/// [`upload_directory_cloud`]'s trim-and-retry: when a save's logical size
/// exceeds the plan's per-save cap, the client uploads the newest files that fit
/// and reports the omitted tail here so the UI can tell the user their plan isn't
/// big enough (Free). The backup succeeded, but it is *partial*.
#[derive(Debug, Clone)]
pub struct TrimInfo {
    pub kept_files: usize,
    pub kept_bytes: u64,
    pub omitted_files: usize,
    pub omitted_bytes: u64,
    /// Plan slug the cap belongs to (e.g. `"free"`), for the upgrade nudge.
    pub plan: String,
    /// The per-save cap in bytes that forced the trim.
    pub limit_bytes: u64,
}

/// Trims `working` down to what fits under `limit`, keeping the newest files, and
/// describes what was left out.
///
/// `working` arrives sorted by descending mtime, so "what fits" is also "what is
/// most recent": an enormous save folder uploads partially rather than failing
/// whole, and what is lost is the oldest. A deliberately generic rule, recency
/// and size, with zero per-game knowledge.
///
/// `None` when not even the newest file fits: there no trim is possible and the
/// caller has to treat it as a terminal "too large".
///
/// Extracted so the pre-emptive trim (against the already-known cap) and the
/// reactive one (against the 413) are literally the same code: two criteria that
/// drifted apart would give two different versions of the same save depending on
/// which had done the trimming.
fn trim_to_cap(working: &mut Vec<&UploadFile>, limit: u64, plan: &str) -> Option<TrimInfo> {
    let mut kept: Vec<&UploadFile> = Vec::new();
    let mut kept_bytes = 0u64;
    for f in working.iter() {
        if kept_bytes + f.size_bytes <= limit {
            kept.push(*f);
            kept_bytes += f.size_bytes;
        }
    }
    if kept.is_empty() {
        return None;
    }
    let full_bytes: u64 = working.iter().map(|f| f.size_bytes).sum();
    let info = TrimInfo {
        kept_files: kept.len(),
        kept_bytes,
        omitted_files: working.len() - kept.len(),
        omitted_bytes: full_bytes - kept_bytes,
        plan: plan.to_string(),
        limit_bytes: limit,
    };
    *working = kept;
    Some(info)
}

/// A file the walk enumerated but whose bytes cannot be read.
///
/// Not a backup failure: it is content *this* copy cannot take. It travels up to
/// the caller because a version missing a file without the user knowing is worse
/// than an error in their face: upload what can be uploaded, and say out loud
/// what stayed behind.
#[derive(Debug, Clone)]
pub struct UnreadableFile {
    /// The path relative to the save, in the same shape as in [`UploadFile`].
    pub relative_path: String,
    /// The system error verbatim. It is the only thing that tells an unhydrated
    /// OneDrive placeholder from a denied permission or a dying disk, so it is
    /// carried whole up to the UI.
    pub error: String,
}

/// Result of a successful upload.
#[derive(Debug, Clone)]
pub struct UploadOutcome {
    pub snapshot: Snapshot,
    pub file_count: usize,
    pub total_bytes: u64,
    /// Files the walk saw and the upload could not take because their bytes would
    /// not be read. Empty in the normal case. Non-empty means this version is
    /// partial, and the caller has to say so: see
    /// `AgentEvent::BackupFilesUnreadable`.
    pub unreadable: Vec<UnreadableFile>,
    /// `Some` when the save was too big for the plan's per-save cap and only
    /// its newest files were uploaded; `None` when the whole save went up.
    pub trimmed: Option<TrimInfo>,
    /// Nothing was uploaded: this content was already on the server, and
    /// `snapshot` describes the version that already had it (ADR 0021 D.8.3). See
    /// [`ServerHead`].
    pub landed: bool,
}

/// The head the server publishes for a save: which version it is and what content
/// it has, as a digest of its manifest.
///
/// It is what makes ADR 0021 C.1's crash-robust anti-relaunch possible: a local
/// "upload in progress" flag does not survive a daemon restart, and with the
/// service, restarting is routine, so the question "does this need uploading?" is
/// asked of the server's truth, which is content-addressed. If the digest of what
/// we were about to upload is the head's, the previous upload *landed* and
/// uploading again would only create a duplicate version: same content, new
/// number, quota spent and a pointless pull on every other machine.
///
/// The digest arrives in the cloud manifest (`latest_sha256`), which the engine
/// already fetches on its own (D.12), so the check costs not one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerHead {
    pub version_num: i64,
    /// The digest of that version's manifest, exactly as the server computes it.
    /// Empty means an old version (a whole archive, with no per-file manifest):
    /// it cannot be compared, and it is not.
    pub digest: String,
}

/// Outcome of a skip-aware backup ([`upload_directory_checked`]).
// One value per backup run, moved straight to the caller and never stored in
// bulk, so the size gap between variants costs nothing worth a Box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum BackupResult {
    /// The cheap set signature matched the cached one, so nothing was read or
    /// uploaded. The fast path.
    Skipped,
    /// The cheap signature drifted (the game rewrote its save files, bumping
    /// mtimes) but the actual bytes are identical to the last upload, so no
    /// new snapshot was created. `signature` is the refreshed composite the
    /// caller should persist so the *next* check hits the fast path again
    /// instead of re-hashing the whole save every cycle.
    Unchanged { signature: String },
    /// A new snapshot was created. `signature` is the freshly-computed
    /// composite signature the caller should persist for the next skip check.
    Uploaded {
        outcome: UploadOutcome,
        signature: String,
    },
    /// It was already on the server: the local content is, byte for byte, that of
    /// the version the cloud publishes as its head (ADR 0021 D.8.3). Nothing was
    /// uploaded; the caller adopts `version_num` as the version it is synced to
    /// and persists `signature`.
    ///
    /// What produces it is a daemon restart with an upload in flight that did
    /// commit: the in-memory `in_flight` was lost, but the content is up there.
    AlreadyLanded { version_num: i64, signature: String },
}

/// A cheap signature over the sorted `(relative_path, size, mtime)` set.
///
/// Deliberately *not* a content hash: it never reads file bytes, so it adds no IO
/// on top of the directory walk. Two walks with identical paths, sizes and mtimes
/// produce the same signature, which is exactly the "watcher settled but nothing
/// was actually written" case we want to skip. It will not catch a rewrite that
/// preserves size *and* mtime while changing bytes (rare for game saves), trading
/// that corner for zero read overhead.
pub fn compute_set_signature(files: &[UploadFile]) -> String {
    let mut h = Sha256::new();
    for f in files {
        h.update(f.relative_path.as_bytes());
        h.update([0u8]);
        h.update(f.size_bytes.to_le_bytes());
        let mtime_nanos = f
            .modified
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        h.update(mtime_nanos.to_le_bytes());
        h.update([0u8]);
    }
    hex::encode(h.finalize())
}

/// The digest of a version's manifest: the content identity the server publishes
/// (`save_versions.sha256` for a content-addressed version, and therefore the
/// cloud manifest's `latest_sha256`).
///
/// It has to match byte for byte what the server does on commit (`cas_commit`):
/// sha256 over the manifest's rows sorted by path, each one
/// `path \0 sha \0 size(le) \0`. If this drifted, D.8.3's check would never find
/// a match and we would go back to uploading too much, a silent and expensive
/// failure, so there is a test with a fixed vector.
///
/// `files` must arrive sorted by path, by bytes (which is what [`walk_source`]
/// returns). The server sorted by its database's collation until January 2027, and a
/// version closed before then can carry another digest for the same content: that
/// produces a false negative (the upload is tried, and the server answers with the
/// head), never a false positive (two equal digests only come out of the same byte
/// stream).
pub fn manifest_digest<'a>(files: impl Iterator<Item = (&'a str, &'a str, i64)>) -> String {
    let mut h = Sha256::new();
    for (path, sha, size) in files {
        h.update(path.as_bytes());
        h.update([0u8]);
        h.update(sha.as_bytes());
        h.update([0u8]);
        h.update(size.to_le_bytes());
        h.update([0u8]);
    }
    hex::encode(h.finalize())
}

/// What goes into the content digest in place of the bytes of a file that will
/// not be read. An arbitrary value that cannot be a prefix of real content, so
/// "unreadable" and "empty" never give the same digest.
const UNREADABLE_MARKER: &[u8] = b"\x01hoard:unreadable\x01";

/// Tag of the current content signature. Untagged ones hash the bytes
/// themselves; they are still checked once, so an upgrade isn't a change.
const CONTENT_SIG_V2: &str = "v2.";

/// Sentinel cheap signature stored when a backup skipped one or more
/// unreadable files. It never matches a real 64-hex cheap hash, so the next
/// sweep runs the content signature check (hitting `HashCache` for readable
/// files) and uploads the skipped file once it becomes readable again.
const PARTIAL_CHEAP_SIG: &str = "partial";

/// A content signature over the sorted `(relative_path, sha256)` set.
///
/// Unlike [`compute_set_signature`] this looks at the bytes, so it is only used as
/// a fallback when the cheap signature drifted: many games, and some background
/// launchers and cloud-sync daemons, rewrite save files on a timer, bumping the
/// mtime without changing a single byte. The cheap check would treat that as a
/// change and cut a redundant snapshot every few hours; this confirms whether the
/// bytes actually moved before we upload. Only files whose stamp changed are read
/// ([`crate::hashcache`]); with `legacy` every file is, to also return the old
/// untagged digest.
///
/// An unreadable file does not bring the pass down: it is skipped with a warning
/// and enters the digest through [`UNREADABLE_MARKER`] rather than through its
/// bytes. The earlier asymmetry was the bug: [`walk_source`] already skips what it
/// cannot interrogate, on purpose ("one unreadable transient file shouldn't lose
/// the backup of everything else"), and this pass propagated any read error with
/// `?`, so a single file lost the whole snapshot. A real case: a OneDrive Files
/// On-Demand placeholder ("the cloud file provider is not running") inside one
/// game's save; 3,934 attempts in 13 days and not one version uploaded.
///
/// The marker, rather than simply omitting the path, keeps the digest stable while
/// the file stays unreadable, which is what stops it retrying in a loop, and
/// changes it the moment it can be read again, which is exactly when it has to be
/// uploaded again.
///
/// `left_out` are files of this save the version goes without; they are marked
/// the same way.
async fn compute_content_signature(
    files: &[UploadFile],
    left_out: &[UnreadableFile],
    cache: &std::sync::Mutex<crate::hashcache::HashCache>,
    legacy: bool,
) -> (String, Option<String>, bool) {
    use crate::hashcache::Stamp;
    use tokio::io::AsyncReadExt;
    let mut h = Sha256::new();
    let mut old = legacy.then(Sha256::new);
    let mut buf = vec![0u8; 128 * 1024];
    let mut had_unreadable = false;
    let mut entries: Vec<(&str, Option<&UploadFile>)> = files
        .iter()
        .map(|f| (f.relative_path.as_str(), Some(f)))
        .chain(left_out.iter().map(|u| (u.relative_path.as_str(), None)))
        .collect();
    if !left_out.is_empty() {
        entries.sort_by_key(|(rel, _)| *rel);
    }
    for (rel, file) in entries {
        let Some(f) = file else {
            h.update(rel.as_bytes());
            h.update([0u8]);
            h.update(UNREADABLE_MARKER);
            h.update([0u8]);
            continue;
        };
        h.update(f.relative_path.as_bytes());
        h.update([0u8]);
        if let Some(o) = old.as_mut() {
            o.update(f.relative_path.as_bytes());
            o.update([0u8]);
        }
        let before = tokio::fs::metadata(&f.absolute_path)
            .await
            .ok()
            .map(|m| Stamp::of(&m));
        let hit = match (&old, before) {
            (None, Some(stamp)) => cache
                .lock()
                .ok()
                .and_then(|c| c.get(&f.relative_path, stamp)),
            _ => None,
        };
        let sha = match hit {
            Some(sha) => Ok(sha),
            // The bytes are poured into the hashes as they arrive: a 2 GB save
            // is not materialised in RAM to sign it. A failure halfway leaves
            // in the legacy hash the part that was read plus the marker, and
            // that stalls nothing: whether to re-read is the cheap signature's
            // call, which does not depend on this.
            None => {
                let read = async {
                    let mut file = tokio::fs::File::open(&f.absolute_path)
                        .await
                        .with_context(|| format!("opening {}", f.absolute_path.display()))?;
                    let mut one = Sha256::new();
                    loop {
                        let n = file
                            .read(&mut buf)
                            .await
                            .with_context(|| format!("reading {}", f.absolute_path.display()))?;
                        if n == 0 {
                            break;
                        }
                        one.update(&buf[..n]);
                        if let Some(o) = old.as_mut() {
                            o.update(&buf[..n]);
                        }
                    }
                    Ok::<String, anyhow::Error>(hex::encode(one.finalize()))
                }
                .await;
                if let Ok(sha) = &read {
                    crate::hashcache::remember(
                        cache,
                        &f.relative_path,
                        &f.absolute_path,
                        before,
                        sha,
                    )
                    .await;
                }
                read
            }
        };
        match sha {
            Ok(sha) => h.update(sha.as_bytes()),
            Err(e) => {
                had_unreadable = true;
                tracing::warn!(
                    path = %f.relative_path,
                    error = %format!("{e:#}"),
                    "hashing: skipping unreadable file"
                );
                h.update(UNREADABLE_MARKER);
                if let Some(o) = old.as_mut() {
                    o.update(UNREADABLE_MARKER);
                }
            }
        }
        h.update([0u8]);
        if let Some(o) = old.as_mut() {
            o.update([0u8]);
        }
    }
    (
        format!("{CONTENT_SIG_V2}{}", hex::encode(h.finalize())),
        old.map(|o| hex::encode(o.finalize())),
        had_unreadable,
    )
}

/// Sets aside the files whose bytes cannot be read right now, so the upload can
/// take everything else.
///
/// It is the other half of [`compute_content_signature`]'s tolerance: that one
/// stops an unreadable file bringing the signature down, and this one stops it
/// bringing the transfer down. Without it the file would stay in the list and blow
/// up further along, in the cloud path's tar or in the CAS hashing, which is where
/// half the fault lived.
///
/// It is checked by opening *and reading* the first block, not just opening: some
/// on-demand file providers let the handle open and fail on the first read. It
/// costs one `open` per file on top of the one the upload will do, and only on the
/// upload path, never in the engine's L1 sampling, the restore or the preview,
/// because opening a placeholder is what triggers its hydration: forcing that on
/// every tick would pull the whole folder down from the user's cloud to compute a
/// fingerprint.
///
/// It preserves the input order (`buffered`, not `buffer_unordered`): the list
/// arrives sorted by path from [`walk_source`] and the manifest's digest depends
/// on that order.
async fn split_unreadable(files: Vec<UploadFile>) -> (Vec<UploadFile>, Vec<UnreadableFile>) {
    let probes = files.into_iter().map(|f| {
        async move {
            match probe_readable(&f.absolute_path).await {
                Ok(()) => Ok(f),
                Err(e) => Err(UnreadableFile {
                    relative_path: f.relative_path.clone(),
                    error: format!("{e:#}"),
                }),
            }
        }
        .boxed()
    });
    let probed: Vec<_> = stream::iter(probes)
        .buffered(TRANSFER_CONCURRENCY)
        .collect()
        .await;
    let mut readable = Vec::with_capacity(probed.len());
    let mut unreadable = Vec::new();
    for outcome in probed {
        match outcome {
            Ok(f) => readable.push(f),
            Err(u) => {
                tracing::warn!(
                    path = %u.relative_path,
                    error = %u.error,
                    "upload: leaving out a file whose bytes can't be read"
                );
                unreadable.push(u);
            }
        }
    }
    (readable, unreadable)
}

/// Can this file's bytes be read? It opens and reads one byte.
async fn probe_readable(path: &Path) -> Result<()> {
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("opening {}", path.display()))?;
    let mut byte = [0u8; 1];
    file.read(&mut byte)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(())
}

/// Persisted skip signature is a composite `"<cheap>:<content>"`. We split it
/// back into its two halves; a legacy value with no `:` (pre-fallback state
/// files held only the cheap hash) is treated as cheap-only with no known
/// content hash, so the first drift after upgrading reads bytes once and then
/// stores the composite.
fn split_signature(sig: Option<&str>) -> (Option<&str>, Option<&str>) {
    match sig {
        None => (None, None),
        Some(s) => match s.split_once(':') {
            Some((cheap, content)) => (Some(cheap), Some(content)),
            None => (Some(s), None),
        },
    }
}

/// Does this signature belong to a version that went up without some file?
pub(crate) fn is_partial_signature(sig: &str) -> bool {
    split_signature(Some(sig)).0 == Some(PARTIAL_CHEAP_SIG)
}

fn join_signature(cheap: &str, content: &str) -> String {
    format!("{cheap}:{content}")
}

/// Walks `root` and returns the files that are save data.
///
/// `shields` are the file patterns the manifest declares for this game
/// ([`crate::savefilter::shields_for_slug`]); passing `&[]` leaves the kernel
/// deciding by name alone. Whatever
/// [`fileclass::classify`](hoard_core::kernel::fileclass::classify) marks as
/// [`Junk`](hoard_core::kernel::fileclass::FileClass::Junk) (OS litter,
/// temporaries, crash dumps, engine telemetry, locks the game holds open) does not
/// go into the snapshot. Config does: it is on the restore that whether to write
/// it gets decided (see `RestoreOptions::gate`).
///
/// Everybody has to come through here with the same `shields`.
/// [`compute_set_signature`]'s cheap signature is computed over this list, and the
/// engine's L1 sampling (`observe_local_fingerprint`) compares it against the one
/// the backup stored: two different filters give two different signatures for the
/// same quiet folder, the reducer sees a pending change that never resolves, and
/// there is a hot loop.
///
/// Symlinks are skipped on purpose: we don't want to follow links out of the save
/// directory, and tar archives with symlinks make restore ambiguous.
/// Says, once per link and process, that a symbolic link inside a tracked folder
/// stays out of the copy. It used to be silent, and EmuDeck's
/// `Emulation/saves/retroarch` is two links (`saves`, `states`): tracking it
/// uploaded neither, with nothing anywhere saying why.
fn note_skipped_link(link: &Path) {
    static SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    let first = SEEN
        .get_or_init(Default::default)
        .lock()
        .map(|mut seen| seen.insert(link.to_path_buf()))
        .unwrap_or(true);
    if !first {
        return;
    }
    let target = std::fs::read_link(link)
        .map(|t| t.display().to_string())
        .unwrap_or_default();
    tracing::info!(
        link = %link.display(),
        target = %target,
        "backup: a symbolic link inside a tracked folder is not copied; track its target to include it"
    );
}

/// What a walk keeps for one game. The same value has to reach every walk whose
/// signature is compared with another (backup, the engine's L1 sampling, the
/// post-restore hash), or they disagree about a quiet folder and loop.
#[derive(Debug, Clone, Default)]
pub struct SourceFilter {
    /// The manifest's file patterns ([`crate::savefilter::shields_for_slug`]).
    pub shields: Vec<String>,
    /// Where the game saves inside its own install
    /// ([`crate::savefilter::install_save_patterns`]).
    pub install_saves: Vec<String>,
    /// Narrow a folder that is an install, an installer or a Wine prefix down to
    /// its saves ([`junkdirs::folder_kind`]). Off for walks that index what is
    /// on disk rather than decide what to upload (the restore's reuse index, the
    /// history preview), where the game's own files do no harm.
    pub narrow_non_saves: bool,
    /// A folder holding the whole game keeps only the files the game was seen to
    /// write, plus what the catalogue names ([`crate::learned`]). Off where
    /// `narrow_non_saves` is, and for the walk that seeds learn mode itself.
    pub learn: bool,
}

impl SourceFilter {
    /// The filter every upload-side walk of `slug` uses.
    pub fn for_slug(slug: &str) -> Self {
        Self {
            shields: crate::savefilter::shields_for_slug(slug),
            install_saves: crate::savefilter::install_save_patterns(slug),
            narrow_non_saves: true,
            learn: true,
        }
    }

    pub fn shields_only(shields: &[String]) -> Self {
        Self {
            shields: shields.to_vec(),
            ..Self::default()
        }
    }
}

/// What [`walk_source`] leaves out of a folder that is not a save folder. Split
/// out so the restore's count of local-only files uses the very same rule: if
/// the two disagreed, every restore into an install would count the whole game
/// as local changes and ask for an upload that has nothing new in it.
pub(crate) struct Narrowing<'a> {
    /// The save is one game's files in a shared folder: nothing else is its.
    group: Option<FileGroup>,
    kind: Option<junkdirs::FolderKind>,
    by_pattern: bool,
    patterns: &'a [String],
    shields: &'a [String],
    /// The folder is in learn mode: what was learned or chosen, and what the
    /// catalogue names, stays; nothing else does.
    learned: Option<crate::learned::Folder>,
    /// The user's ticks in the "File types" panel ([`crate::filerules`]).
    rules: fileclass::FileRules,
}

impl<'a> Narrowing<'a> {
    pub(crate) fn of(root: &Path, filter: &'a SourceFilter) -> Self {
        let group = FileGroup::of(root);
        // A name already says which files are the save, whatever the folder is.
        let kind = if filter.narrow_non_saves && group.is_none() {
            junkdirs::folder_kind(root)
        } else {
            None
        };
        let learned = if filter.narrow_non_saves && filter.learn && group.is_none() {
            // A walk during a session, or just after, learns first: the backup
            // taken mid-session then carries what the game just wrote.
            crate::learned::catch_up(root, &filter.shields);
            crate::learned::folder_for(root)
        } else {
            None
        };
        // An install keeps what the catalogue says it saves inside it, or
        // failing that everything but the game's own payload; an installer and
        // a prefix keep everything but theirs.
        let by_pattern = matches!(
            kind,
            Some(junkdirs::FolderKind::Install | junkdirs::FolderKind::Installer)
        ) && !filter.install_saves.is_empty();
        // Every walk whose signature is compared with another narrows, so the
        // rule rides with that flag: one walk seeing it and another not would
        // flag the folder as changed forever.
        let rules = if filter.narrow_non_saves {
            crate::filerules::for_folder(root)
        } else {
            fileclass::FileRules::default()
        };
        Self {
            group,
            kind,
            by_pattern,
            patterns: &filter.install_saves,
            shields: &filter.shields,
            learned,
            rules,
        }
    }

    /// The same, once `files`, a version about to be restored, are learned.
    pub(crate) fn knowing(
        mut self,
        root: &Path,
        filter: &SourceFilter,
        files: &[(String, u64)],
    ) -> Self {
        if let Some(learned) = &mut self.learned {
            learned.files.extend(saves_of_version(root, filter, files));
        }
        self
    }

    /// What the automatic rules alone keep, for the panel that shows them.
    pub(crate) fn automatic(root: &Path, filter: &'a SourceFilter) -> Self {
        Self {
            rules: fileclass::FileRules::default(),
            ..Self::of(root, filter)
        }
    }

    /// Whether the file goes into a snapshot at all, before narrowing: what
    /// the classifier backs up, or what the user ticked. A ticked type still
    /// never brings back a telemetry folder.
    pub(crate) fn backs_up(&self, rel: &str) -> bool {
        if self.group.as_ref().is_some_and(|g| !g.owns(rel)) {
            return false;
        }
        match self.rules.verdict(rel) {
            Some(v) => v,
            None => fileclass::classify(rel, self.shields).is_backed_up(),
        }
    }

    /// Why the automatic narrowing leaves a file out, `None` when it keeps it.
    pub(crate) fn left_out_because(
        &self,
        rel: &str,
        size: u64,
    ) -> Option<crate::filerules::Reason> {
        if self.keeps(rel, size) {
            return None;
        }
        Some(match &self.learned {
            Some(l) if l.removed.contains(rel) => crate::filerules::Reason::Removed,
            Some(_) => crate::filerules::Reason::Learn,
            None => crate::filerules::Reason::Game,
        })
    }

    /// Whether the file at `rel` (relative to the root, `/`-separated), `size`
    /// bytes long, stays. What the catalogue names always does; otherwise
    /// anything that is not the game's payload. Never the catalogue alone: its
    /// `<base>` entry can be wrong for the game at hand (`the-thing`'s `bin/`
    /// against a UE game whose saves were in `Saved/SaveGames`) or leave a
    /// sibling out (Inscryption's `SaveFile-Backup.gwsave`).
    pub(crate) fn keeps(&self, rel: &str, size: u64) -> bool {
        if self.group.as_ref().is_some_and(|g| !g.owns(rel)) {
            return false;
        }
        // A file taken out by hand wins over everything, the catalogue and the
        // user's own type rule too; the type rule wins over the rest.
        if self
            .learned
            .as_ref()
            .is_some_and(|l| l.removed.contains(rel))
        {
            return false;
        }
        if let Some(v) = self.rules.verdict(rel) {
            return v;
        }
        if let Some(learned) = &self.learned {
            return learned.keeps(rel)
                || crate::savefilter::matches_install_pattern(rel, self.patterns)
                || fileclass::matches_shield(rel, self.shields);
        }
        match self.kind {
            None => self.group.is_none() || !filegroup::is_disc_dump(rel, size),
            Some(kind) => {
                (self.by_pattern && crate::savefilter::matches_install_pattern(rel, self.patterns))
                    || !junkdirs::is_payload(kind, rel, size)
            }
        }
    }

    /// Whether the folder at `rel` can be skipped without reading it. Only a
    /// prefix's own system folders: `drive_c/windows` is thousands of files that
    /// could only ever be left out.
    pub(crate) fn prunes(&self, rel: &str) -> bool {
        self.kind == Some(junkdirs::FolderKind::WinePrefix) && junkdirs::is_prefix_system_dir(rel)
    }
}

/// The saves among a version's files (path and size), by the rules that seed learn
/// mode: heads from before it carry the whole game.
fn saves_of_version(root: &Path, filter: &SourceFilter, files: &[(String, u64)]) -> Vec<String> {
    let filter = SourceFilter {
        learn: false,
        ..filter.clone()
    };
    let narrowing = Narrowing::of(root, &filter);
    files
        .iter()
        .filter(|(rel, size)| {
            narrowing.backs_up(rel)
                && narrowing.keeps(rel, *size)
                && !fileclass::is_shared_mark(rel)
                && !crate::learned::in_foreign_dir(rel)
        })
        .map(|(rel, _)| rel.clone())
        .collect()
}

/// What `files`, a version of the save in `root`, says about which files there are
/// saves ([`crate::learned::from_copy`]).
pub(crate) fn learn_version(
    root: &Path,
    filter: &SourceFilter,
    files: &[(String, u64)],
) -> Result<()> {
    if crate::learned::folder_for(root).is_none() {
        return Ok(());
    }
    crate::learned::from_copy(root, saves_of_version(root, filter, files))
        .context("noting which files of the version are saves")
}

/// Reads the newest version's file list before the first upload from a folder in
/// learn mode. If it can't be read nothing goes up: the version would hold only
/// what this machine saw the game write, on top of one that held everything.
async fn learn_newest(
    client: &ApiClient,
    save_id: &str,
    root: &Path,
    filter: &SourceFilter,
) -> Result<()> {
    if !crate::learned::needs_copies(root) {
        return Ok(());
    }
    let files = crate::restore::newest_files(client, save_id)
        .await
        .context("reading what the newest version holds")?;
    learn_version(root, filter, &files.unwrap_or_default())
}

/// Says once per folder and process that a tracked folder was narrowed, and how
/// much it left out.
fn note_narrowed(root: &Path, kind: junkdirs::FolderKind, by_pattern: bool, skipped: usize) {
    static SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    let first = SEEN
        .get_or_init(Default::default)
        .lock()
        .map(|mut seen| seen.insert(root.to_path_buf()))
        .unwrap_or(true);
    if first {
        tracing::info!(
            path = %root.display(),
            kind = ?kind,
            by_catalog_pattern = by_pattern,
            skipped,
            "backup: the tracked folder is not a save folder; only its saves are copied"
        );
    }
}

pub fn walk_source(root: &Path, filter: &SourceFilter) -> Result<Vec<UploadFile>> {
    // A single-file save: the `local_path` IS the file. One `UploadFile` comes out
    // with its base name as the relative path, so the snapshot has exactly the
    // same shape as one from a folder with one file in it, and everything
    // downstream (signature, dedup, restore) carries on unaware. Over 8,000
    // manifest entries look like this: `<winAppData>/Game/save.dat`,
    // `<base>/140.sav`.
    if root.is_file() {
        let meta =
            std::fs::metadata(root).with_context(|| format!("reading {}", root.display()))?;
        let name = root
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("save file has no usable name: {}", root.display()))?;
        // A single-file save IS the file: the path was chosen by pointing at it,
        // so nothing is classified here. Filtering it would leave the save empty
        // and the whole backup in `EmptySource`. The user pointed at that file,
        // and that outweighs any rule by name.
        return Ok(vec![UploadFile {
            relative_path: name.to_string(),
            absolute_path: root.to_path_buf(),
            size_bytes: meta.len(),
            modified: meta.modified().ok(),
        }]);
    }

    walk_narrowed(
        root,
        Narrowing::of(root, filter),
        crate::filerules::mark_source,
    )
}

/// Size and dates of a file the walk found.
///
/// Windows is asked about the file itself, not the folder listing: the listing
/// waits for the game to close its handle, so a save held open all session was
/// walked at its old size and hashed at the real one, and the server turned that
/// pair down every time (Dec 2026). About 30 µs a file.
fn file_meta(entry: &std::fs::DirEntry, path: &Path) -> std::io::Result<std::fs::Metadata> {
    if cfg!(windows) {
        if let Ok(meta) = std::fs::metadata(path) {
            return Ok(meta);
        }
    }
    entry.metadata()
}

/// [`walk_source`] past the single-file case, with the narrowing and the marks'
/// source in hand so a test can run it without the state folder.
fn walk_narrowed(
    root: &Path,
    narrowing: Narrowing<'_>,
    mark_source: impl FnOnce() -> Option<PathBuf>,
) -> Result<Vec<UploadFile>> {
    let mut narrowed = 0usize;
    let shared = narrowing.group.as_ref().map(|g| g.dir.clone());
    let root = shared.as_deref().unwrap_or(root);

    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // An unreadable subdirectory is skipped; only the root is a hard error.
        //
        // This used to be a `?` at any level, so ONE folder without permission
        // aborted the game's whole backup. On Windows that is the norm rather than
        // the exception: the profile's legacy junctions
        // (`AppData\Local\Application Data`, which points at its own parent)
        // return access denied and are a cycle into the bargain. Losing an
        // unreadable subfolder is infinitely better than losing the backup.
        let read = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(e) if dir != root => {
                tracing::warn!(path = %dir.display(), error = %e, "skipping unreadable directory");
                continue;
            }
            Err(e) => {
                return Err(e).with_context(|| format!("reading dir {}", dir.display()));
            }
        };
        for entry in read {
            // As above: an entry that vanishes or cannot be interrogated
            // mid-walk does not invalidate the rest.
            let Ok(entry) = entry else { continue };
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                tracing::warn!(path = %path.display(), "skipping entry with unreadable type");
                continue;
            };
            if ft.is_dir() {
                if let Ok(rel) = path.strip_prefix(root) {
                    let rel = rel.to_string_lossy().replace('\\', "/");
                    // Marks an older app restored to disk: they are the version's,
                    // not the folder's.
                    if rel.eq_ignore_ascii_case(fileclass::SHARED_MARK_DIR) {
                        continue;
                    }
                    if narrowing.prunes(&rel) {
                        narrowed += 1;
                        continue;
                    }
                }
                stack.push(path);
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map_err(|e| anyhow!("strip_prefix: {e}"))?
                    .to_string_lossy()
                    .replace('\\', "/");
                // What is not save data does not go into the snapshot.
                if !narrowing.backs_up(&rel) {
                    tracing::debug!(path = %rel, "skipping non-save file");
                    continue;
                }
                // A file we can't stat (locked, vanished mid-walk, permission)
                // is skipped with a warning rather than failing the whole
                // upload: one unreadable transient file shouldn't lose the
                // backup of everything else.
                let meta = match file_meta(&entry, &path) {
                    Ok(m) => m,
                    Err(e) => {
                        tracing::warn!(path = %path.display(), error = %e, "skipping unreadable file");
                        continue;
                    }
                };
                if !narrowing.keeps(&rel, meta.len()) {
                    narrowed += 1;
                    continue;
                }
                out.push(UploadFile {
                    relative_path: rel,
                    absolute_path: path,
                    size_bytes: meta.len(),
                    modified: meta.modified().ok(),
                });
            } else if ft.is_symlink() {
                note_skipped_link(&path);
            }
        }
    }
    if let (Some(k), true) = (narrowing.kind, narrowed > 0) {
        note_narrowed(root, k, narrowing.by_pattern, narrowed);
    }
    // One empty mark per ticked type tells the other machines this one shares
    // it (`RestoreGate::allows`). Never into an empty walk: a version of marks
    // alone would stand in for an empty folder, which is never uploaded.
    // A group carries one more, for the machine that links it to know that it goes
    // in a folder with others.
    let mut marks: Vec<String> = narrowing
        .rules
        .include
        .iter()
        .map(|t| fileclass::shared_mark(t))
        .collect();
    marks.extend(shared.as_ref().map(|_| crate::filegroup::mark()));
    if !out.is_empty() && !marks.is_empty() {
        if let Some(mark) = mark_source() {
            for relative_path in marks {
                out.push(UploadFile {
                    relative_path,
                    absolute_path: mark.clone(),
                    size_bytes: 0,
                    // Fixed, so the cheap signature does not move with the file.
                    modified: None,
                });
            }
        }
    }
    out.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(out)
}

/// Upload a directory as a new snapshot for `save_id`.
///
/// `progress(uploaded, total)` is called once per file as it's added to the
/// multipart form. Both values are byte counts. The callback is `Fn` so the caller
/// can wire any UI on top.
///
/// `game_slug` and `label` are only consulted on the Hoard Cloud path, where the
/// server keys the save row on `(user_id, game_slug, label)` and the snapshot list
/// endpoints don't exist. They're ignored self-hosted.
///
/// A file whose bytes will not be read is left out and reported, rather than
/// losing the whole snapshot. Of the two possible outcomes, skipping the file or
/// parking the save, skipping wins, because parking is exactly the state we came
/// from: the case that exposed it (a OneDrive Files On-Demand placeholder with the
/// provider stopped, inside one game's save) had gone 13 days and 3,934 attempts
/// uploading nothing, and the cause can last weeks. A whole save minus one file is
/// worth more than no save.
///
/// The price of that choice is paid in full in [`UploadOutcome::unreadable`]: the
/// version is partial and whoever publishes it has to say so (the engine emits
/// `AgentEvent::BackupFilesUnreadable` and the UI leaves a sticky warning on the
/// game's card). A silently incomplete version is not an option: it would only be
/// discovered on a restore.
///
/// If not a single readable file is left, nothing is uploaded
/// ([`UnreadableSource`]): publishing an empty version would delete the last good
/// copy in the cloud.
#[allow(clippy::too_many_arguments)]
pub async fn upload_directory<F>(
    client: &ApiClient,
    save_id: &str,
    game_slug: &str,
    label: &str,
    source: &Path,
    base_version: Option<i64>,
    head: Option<&ServerHead>,
    origin: VersionOrigin,
    progress: F,
) -> Result<UploadOutcome>
where
    // `Sync` because the cloud path shares the callback by reference across
    // its in-flight uploads.
    F: Fn(u64, u64) + Send + Sync,
{
    let source = crate::filegroup::canonicalize(source)
        .with_context(|| format!("source path does not exist: {}", source.display()))?;
    // A folder or a single file; anything else (a socket, a device) is not a
    // save.
    if FileGroup::of(&source).is_none() && !source.is_dir() && !source.is_file() {
        bail!("source must be a folder or a file: {}", source.display());
    }
    let filter = SourceFilter::for_slug(game_slug);
    learn_newest(client, save_id, &source, &filter).await?;
    let mut steady = Steady::new(walk_source(&source, &filter)?);
    let cache = std::sync::Mutex::new(crate::hashcache::HashCache::open(&source));
    let outcome = loop {
        let tried = upload_directory_with(
            client,
            save_id,
            game_slug,
            label,
            &source,
            steady.files.clone(),
            base_version,
            head,
            origin,
            &progress,
            &cache,
        )
        .await;
        match &tried {
            Err(e) if steady.settle(e, BusyFiles::Refuse, &cache).await => {}
            _ => break tried,
        }
    };
    if let Ok(c) = cache.lock() {
        c.save();
    }
    outcome
}

/// What an upload does about a file the game never stops writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusyFiles {
    /// Fail with [`FileChanged`]; whoever called comes back later.
    Refuse,
    /// Send the rest and report the file in [`UploadOutcome::unreadable`].
    LeaveOut,
}

/// The files of one upload, with the ones the game rewrites along the way
/// swapped for copies that hold still.
///
/// One file changing without pause used to fail the whole save: five attempts
/// raced it and lost, then ten minutes parked with the game long closed, and
/// nothing else in the folder went up meanwhile.
struct Steady {
    files: Vec<UploadFile>,
    left_out: Vec<UnreadableFile>,
    copies: Vec<PathBuf>,
    rounds: u32,
}

/// What became of a file somebody else was writing.
enum Held {
    Copied(UploadFile),
    /// Deleted, and it stayed deleted: an autosave the game rotated away.
    Gone,
    Busy,
}

impl Steady {
    /// A save that keeps finding new files on the move is mid-write as a whole;
    /// better walked again by the caller than chased from here.
    const MAX_ROUNDS: u32 = 6;

    fn new(files: Vec<UploadFile>) -> Self {
        Self {
            files,
            left_out: Vec::new(),
            copies: Vec::new(),
            rounds: 0,
        }
    }

    /// The cheap signature of what went up. A copied file counts with the date and
    /// size it had when it was copied, so one the game has written since reads as
    /// a change on the next look.
    fn cheap_signature(&self, partial: bool) -> String {
        if partial {
            PARTIAL_CHEAP_SIG.to_string()
        } else {
            compute_set_signature(&self.files)
        }
    }

    /// Called with an upload's error. `true` when it was a file on the move and
    /// it is out of the way, so the upload is worth trying again.
    async fn settle(
        &mut self,
        err: &anyhow::Error,
        busy: BusyFiles,
        cache: &std::sync::Mutex<crate::hashcache::HashCache>,
    ) -> bool {
        let Some(changed) = err.chain().find_map(|c| c.downcast_ref::<FileChanged>()) else {
            return false;
        };
        self.rounds += 1;
        if self.rounds > Self::MAX_ROUNDS {
            return false;
        }
        let dir = match upload_staging_dir().await {
            Ok(dir) => dir,
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "upload: nowhere to copy a file the game is writing");
                return false;
            }
        };
        // Games save several files at a time: one caught moving means its
        // neighbours may be too, and finding out one failed upload at a time is
        // slow.
        let mut moving: Vec<(UploadFile, PathBuf)> = Vec::new();
        for f in &self.files {
            let ours = self.copies.contains(&f.absolute_path);
            if !ours && (f.relative_path == changed.relative_path || moved_since_listed(f).await) {
                let copy = dir.join(format!("{}.still", uuid::Uuid::new_v4().simple()));
                moving.push((f.clone(), copy));
            }
        }
        self.copies.extend(moving.iter().map(|(_, c)| c.clone()));
        let held: Vec<(String, Result<Held>)> = stream::iter(moving)
            .map(|(f, copy)| {
                async move {
                    let held = hold_still(&f, &copy).await;
                    (f.relative_path, held)
                }
                .boxed()
            })
            .buffer_unordered(TRANSFER_CONCURRENCY)
            .collect()
            .await;

        for (rel, held) in held {
            if let Ok(mut c) = cache.lock() {
                c.forget(&rel);
            }
            let Some(at) = self.files.iter().position(|f| f.relative_path == rel) else {
                continue;
            };
            match held {
                Ok(Held::Copied(copy)) => self.files[at] = copy,
                Ok(Held::Gone) => {
                    self.files.remove(at);
                }
                Ok(Held::Busy) if busy == BusyFiles::LeaveOut => {
                    self.files.remove(at);
                    self.left_out.push(UnreadableFile {
                        relative_path: rel,
                        error: "the game never stopped writing it".to_string(),
                    });
                }
                Ok(Held::Busy) => return false,
                Err(e) => {
                    tracing::warn!(path = %rel, error = %format!("{e:#}"), "upload: couldn't copy a file the game is writing");
                    return false;
                }
            }
        }
        !self.files.is_empty()
    }
}

impl Drop for Steady {
    fn drop(&mut self) {
        for copy in &self.copies {
            let _ = std::fs::remove_file(copy);
        }
    }
}

/// Is this file no longer the one the walk listed? Shared marks have no date of
/// their own and never move.
async fn moved_since_listed(f: &UploadFile) -> bool {
    if f.modified.is_none() {
        return false;
    }
    match tokio::fs::metadata(&f.absolute_path).await {
        Ok(m) => m.len() != f.size_bytes || m.modified().ok() != f.modified,
        Err(_) => true,
    }
}

/// Copy `f` to `copy` as it was at one instant.
///
/// Read twice with a pause between: when both readings agree, nothing was written
/// from the end of the first to the start of the second, so the copy is what the
/// file held at that moment. Dates would be cheaper and don't move for a file
/// written through a memory map. The pause also asks the game for a breath, so
/// the copy isn't taken halfway through a save written in pieces.
async fn hold_still(f: &UploadFile, copy: &Path) -> Result<Held> {
    const TRIES: u32 = 8;
    const QUIET: Duration = Duration::from_millis(200);
    // A multi-GB file is read a couple of times at most, not eight.
    const BUDGET: Duration = Duration::from_secs(20);
    let started = std::time::Instant::now();
    let mut missing = 0;
    for _ in 0..TRIES {
        if started.elapsed() > BUDGET {
            break;
        }
        let modified = match tokio::fs::metadata(&f.absolute_path).await {
            Ok(m) => m.modified().ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Deleted, or between the delete and the rename of a game that
                // replaces its save that way.
                missing += 1;
                if missing >= 3 {
                    return Ok(Held::Gone);
                }
                tokio::time::sleep(QUIET).await;
                continue;
            }
            Err(_) => None,
        };
        missing = 0;
        let first = copy_hashing(&f.absolute_path, copy).await?;
        tokio::time::sleep(QUIET).await;
        let (Some((sha, len)), Ok((again, _))) = (first, hash_and_len(&f.absolute_path).await)
        else {
            continue;
        };
        if sha == again {
            return Ok(Held::Copied(UploadFile {
                relative_path: f.relative_path.clone(),
                absolute_path: copy.to_path_buf(),
                size_bytes: len,
                modified,
            }));
        }
    }
    Ok(Held::Busy)
}

/// Copy `from` to `to`, returning the copy's sha and length. `None` when the
/// source would not be read: it is being replaced, or locked. Failing to write
/// the copy is an error, that is our own disk.
async fn copy_hashing(from: &Path, to: &Path) -> Result<Option<(String, u64)>> {
    use tokio::io::AsyncWriteExt;
    let Ok(mut src) = tokio::fs::File::open(from).await else {
        return Ok(None);
    };
    let mut dst = tokio::fs::File::create(to)
        .await
        .with_context(|| format!("creating {}", to.display()))?;
    let mut h = Sha256::new();
    let mut len = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = match src.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return Ok(None),
        };
        h.update(&buf[..n]);
        len += n as u64;
        dst.write_all(&buf[..n])
            .await
            .with_context(|| format!("writing {}", to.display()))?;
    }
    dst.flush()
        .await
        .with_context(|| format!("writing {}", to.display()))?;
    Ok(Some((hex::encode(h.finalize()), len)))
}

#[allow(clippy::too_many_arguments)]
async fn upload_directory_with<F>(
    client: &ApiClient,
    save_id: &str,
    game_slug: &str,
    label: &str,
    source: &Path,
    files: Vec<UploadFile>,
    base_version: Option<i64>,
    head: Option<&ServerHead>,
    origin: VersionOrigin,
    progress: F,
    cache: &std::sync::Mutex<crate::hashcache::HashCache>,
) -> Result<UploadOutcome>
where
    F: Fn(u64, u64) + Send + Sync,
{
    if files.is_empty() {
        return Err(EmptySource {
            path: source.to_path_buf(),
        }
        .into());
    }
    // A file that will not be read leaves the list here, at the ONE point all four
    // upload paths (cloud, CAS, pack, multipart) pass through, so none of them
    // meets it mid-transfer. Whatever is left out travels in the `UploadOutcome`
    // so the caller can report it: a silently incomplete version is the outcome
    // that does not count.
    let (files, unreadable) = split_unreadable(files).await;
    if files.is_empty() {
        // Nothing readable is left: uploading here would publish an empty version
        // and delete the last good copy in the cloud.
        let first = unreadable
            .first()
            .map(|u| u.error.clone())
            .unwrap_or_default();
        return Err(UnreadableSource {
            path: source.to_path_buf(),
            count: unreadable.len(),
            first,
        }
        .into());
    }
    let total_bytes: u64 = files.iter().map(|f| f.size_bytes).sum();
    let file_count = files.len();

    // Choosing a protocol requires KNOWING which one the server speaks, not
    // assuming it. `is_cloud()` collapses "self-hosted" and "the `/v1/health`
    // probe failed" into the same `false`, which is convenient for a UI ornament
    // and poison here: with the probe down it takes the self-hosted branch and
    // uploads against `/v1/saves/:id/snapshots`, which does not exist on cloud.
    // The user sees "uploading snapshot: not found (404)" and goes looking for a
    // deleted save that is perfectly fine. Reported aug-2026, and the trigger is
    // as ordinary as it gets: the Fly machine sleeps on inactivity and the probe
    // catches the cold start.
    //
    // With no resolved probe nothing is chosen: it fails as what it is, the server
    // not being reachable, and the usual backoff retries it.
    //
    // Both calls are needed and not redundant: `server_mode()` is what probes and
    // caches (its own `None` is just as ambiguous, because it swallows the error),
    // and `probed_is_cloud()` is what then gives the honest answer, returning
    // `Some` only when a probe succeeded.
    let _ = client.server_mode().await;
    let Some(is_cloud) = client.probed_is_cloud() else {
        bail!(
            "can't tell which protocol this server speaks yet (the /v1/health probe hasn't \
             succeeded). Not guessing: uploading with the wrong one fails as a misleading 404."
        );
    };
    // Hoard Cloud (api.hoard.services) speaks a different protocol: the
    // self-hosted `/v1/saves/:id/snapshots` multipart endpoint doesn't exist
    // there. Pack the save into a single tar.zst, declare the upload, PUT the
    // bytes straight to R2 via a presigned URL, then commit.
    if is_cloud {
        let mut outcome = upload_directory_cloud(
            client,
            save_id,
            game_slug,
            label,
            source,
            &files,
            total_bytes,
            base_version,
            head,
            origin,
            progress,
            cache,
        )
        .await?;
        outcome.unreadable = unreadable;
        return Ok(outcome);
    }

    // A self-hosted server that can negotiate content: the manifest is declared to
    // it and only the blobs it lacks travel. The multipart below stays for servers
    // older than 1.1.3, which do not advertise the capability.
    //
    // The condition is `Some(true)`, not `unwrap_or(false)`: a `None` means the
    // probe has not resolved, and that case was already cut off by the `bail!`
    // above.
    if client.probed_supports_cas() == Some(true) {
        let mut outcome = upload_directory_cas(
            client,
            save_id,
            source,
            &files,
            total_bytes,
            base_version,
            origin,
            progress,
            cache,
        )
        .await?;
        outcome.unreadable = unreadable;
        return Ok(outcome);
    }

    // Adaptive ingest by save shape (ADR 0019): many small files travel better as
    // a single tar (one round trip, one handle) than as N multipart parts. The
    // threshold is on file count; the server unpacks the `pack` field and dedups
    // per file exactly as in the normal mode, so the storage model does not
    // change.
    const PACK_THRESHOLD: usize = 500;

    let mut form = multipart::Form::new();
    // Declare the base version so the server can reject a non-fast-forward
    // (another device advanced this save since we last synced).
    if let Some(b) = base_version {
        form = form.text("base_version", b.to_string());
    }
    // Who uploads. The column has existed since day one and the server stores and
    // returns it; what was missing was somebody filling it in, so the history could
    // not tell two machines syncing the same save apart.
    if let Some(device) = crate::logship::device_name() {
        form = form.text("device_name", device);
    }
    // The version's origin: the server has always accepted this field and nobody
    // filled it in. Without it retention cannot tell the copy the user made before
    // the boss from the forty the timer made.
    if let Some(note) = origin.as_note() {
        form = form.text("notes", note);
    }
    progress(0, total_bytes);

    if file_count > PACK_THRESHOLD {
        // Build the tar on the fly through an in-memory pipe and stream it as the
        // request body, never materialising the whole archive in RAM.
        let (writer, reader) = tokio::io::duplex(256 * 1024);
        let files_for_tar = files.clone();
        tokio::spawn(async move {
            let mut tar = tokio_tar::Builder::new(writer);
            for f in &files_for_tar {
                if let Err(e) = tar
                    .append_path_with_name(&f.absolute_path, &f.relative_path)
                    .await
                {
                    // Dropping the writer truncates the tar; the server then
                    // rejects it as a malformed pack, surfacing as an upload
                    // error rather than a silent partial snapshot.
                    tracing::warn!(error = %e, path = %f.relative_path, "pack tar build error");
                    return;
                }
            }
            if let Ok(mut inner) = tar.into_inner().await {
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut inner).await;
            }
        });
        let stream = tokio_util::io::ReaderStream::new(reader);
        let body = reqwest::Body::wrap_stream(stream);
        let part = multipart::Part::stream(body)
            .file_name("pack.tar")
            .mime_str("application/x-tar")?;
        form = form.part("pack", part);
        progress(total_bytes, total_bytes);
    } else {
        let mut uploaded = 0u64;
        for f in &files {
            // Stream each file from disk instead of reading it whole into RAM:
            // open the handle, wrap it as a byte stream and hand it to reqwest
            // as a streaming multipart part. A 2 GB save no longer means 2 GB
            // of process memory.
            let file = tokio::fs::File::open(&f.absolute_path)
                .await
                .with_context(|| format!("reading {}", f.absolute_path.display()))?;
            let stream = tokio_util::io::ReaderStream::new(file);
            let body = reqwest::Body::wrap_stream(stream);
            let part = multipart::Part::stream_with_length(body, f.size_bytes)
                .file_name(f.relative_path.clone())
                .mime_str("application/octet-stream")?;
            // Server keys files by the field NAME = "files" and reads the
            // relative path from the multipart filename header.
            form = form.part("files", part);
            uploaded += f.size_bytes;
            progress(uploaded, total_bytes);
        }
    }

    let snap = client
        .snapshot_upload(save_id, form)
        .await
        .context("uploading snapshot")?;

    Ok(UploadOutcome {
        snapshot: snap,
        file_count,
        total_bytes,
        unreadable,
        // The self-hosted multipart path has no per-save cap trim.
        trimmed: None,
        landed: false,
    })
}

/// Whole-file SHA-256 of every file in the manifest, a few in flight at once so
/// per-file open/read latency overlaps instead of adding up.
///
/// (The futures are built eagerly into a Vec of `BoxFuture`s rather than through
/// `iter().map(closure)`: a closure over borrowed items retained inside the
/// stream trips rustc's "Send/FnOnce is not general enough" false positive when
/// the whole upload future crosses a `tokio::spawn`. One small allocation per
/// file, all of them IO-bound.)
async fn hash_manifest<'a>(
    files: &'a [UploadFile],
    cache: &std::sync::Mutex<crate::hashcache::HashCache>,
) -> Result<HashMap<&'a str, String>> {
    let mut hash_futs = Vec::with_capacity(files.len());
    for f in files {
        hash_futs.push(
            async move {
                let (sha, len) =
                    crate::hashcache::sha256(cache, &f.relative_path, &f.absolute_path).await?;
                // A sha declared with another moment's size is refused after
                // the bytes have travelled.
                if len != f.size_bytes {
                    return Err(FileChanged {
                        relative_path: f.relative_path.clone(),
                        detail: format!("{} B when listed, {len} B when read", f.size_bytes),
                    }
                    .into());
                }
                Ok::<_, anyhow::Error>((f.relative_path.as_str(), sha))
            }
            .boxed(),
        );
    }
    stream::iter(hash_futs)
        .buffer_unordered(TRANSFER_CONCURRENCY)
        .try_collect()
        .await
}

/// Self-hosted content-addressed upload: hash, declare the manifest, upload only
/// the blobs the server is missing, commit.
///
/// It is the same deal as [`upload_directory_cloud`] with one difference that
/// governs everything: the bytes go to the server, not to a bucket. Self-hosted
/// signs no URLs (ADR 0020) because behind it there may be a disk, MinIO or an
/// `rclone serve s3` over OneDrive; the server is always in the middle. In
/// exchange, self-hosted has no plan and no per-save cap, so there is no
/// trim-and-retry here.
///
/// What this takes away from a self-hoster is the repeated upload: until 1.1.2 a
/// copy sent the whole folder even when the server already had the content, since
/// it deduplicated on store rather than in transit, so a 3 GB save with 10 MB of
/// changes cost 3 GB of upload and ran into `max_snapshot_size_mb` and any
/// proxy's body limit along the way.
#[allow(clippy::too_many_arguments)]
async fn upload_directory_cas<F>(
    client: &ApiClient,
    save_id: &str,
    root: &Path,
    files: &[UploadFile],
    total_bytes: u64,
    base_version: Option<i64>,
    origin: VersionOrigin,
    progress: F,
    cache: &std::sync::Mutex<crate::hashcache::HashCache>,
) -> Result<UploadOutcome>
where
    F: Fn(u64, u64) + Send + Sync,
{
    use hoard_core::ids::Sha256 as Sha256Hex;

    progress(0, total_bytes);
    let sha_by_path = hash_manifest(files, cache).await?;

    let mut manifest: Vec<CasFile> = Vec::with_capacity(files.len());
    for f in files {
        let sha = &sha_by_path[f.relative_path.as_str()];
        manifest.push(CasFile {
            relative_path: f.relative_path.clone(),
            sha256: Sha256Hex::parse(sha)
                .with_context(|| format!("hashing {}", f.relative_path))?,
            size_bytes: f.size_bytes as i64,
            modified_at: f
                .modified
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64),
        });
    }

    let mut patching = Patching::open(client, root, save_id).await;
    let candidates = patching.candidates(files, &sha_by_path).await;
    let offered = offered_bases(&candidates)
        .iter()
        .filter_map(|s| Sha256Hex::parse(s).ok())
        .collect();
    let init = client
        .cas_init(
            save_id,
            &CasInit {
                base_version,
                files: manifest.clone(),
                bases: offered,
            },
        )
        .await
        .context("cas init")?;
    let bases_ok: std::collections::HashSet<&str> =
        init.bases_ok.iter().map(|b| b.as_str()).collect();

    // Several files with the same content share a blob: it is uploaded once.
    let mut by_sha: HashMap<&str, &UploadFile> = HashMap::new();
    for f in files {
        by_sha
            .entry(sha_by_path[f.relative_path.as_str()].as_str())
            .or_insert(f);
    }

    // Resolve each missing blob to its source file before a byte moves, so a
    // manifest that does not add up aborts at the start rather than mid-upload.
    let mut pending: Vec<(&UploadFile, String)> = Vec::with_capacity(init.missing.len());
    for blob in &init.missing {
        let Some(f) = by_sha.get(blob.sha256.as_str()) else {
            bail!(
                "server requested a blob not in the manifest: {}",
                blob.sha256.as_str()
            );
        };
        pending.push((*f, blob.sha256.as_str().to_string()));
    }

    let upload_total: u64 = init
        .missing
        .iter()
        .map(|b| b.size_bytes.max(0) as u64)
        .sum();
    tracing::info!(
        save_id,
        files = files.len(),
        upload_blobs = pending.len(),
        upload_bytes = upload_total,
        logical_bytes = total_bytes,
        "self-hosted upload negotiated: only the missing blobs travel"
    );

    // The bar measures what really travels, not the save's size: that is the
    // figure the user is waiting on.
    let denom = upload_total.max(1);
    let uploaded = AtomicU64::new(0);
    // Shared across every worker: the pacer waits are the same queue, so the
    // give-up budget has to be counted once for the whole upload.
    let paced_wait_ms = AtomicU64::new(0);
    progress(0, denom);
    // Compressing before sending is worth the same here as it is against Cloud:
    // the bytes that do not travel are the user's own upstream, which on a
    // self-hosted setup is usually a home connection or a tunnel rather than a
    // LAN. What the server stores is still the raw file, so nothing downstream
    // changes: it decodes, verifies the sha and carries on.
    //
    // Gated on the server saying it understands the header. An older
    // self-hosted server would ignore it and then reject every blob for not
    // hashing to its declared sha, and those servers update when whoever runs
    // them decides to, which may be never.
    let server_takes_zstd = client.accepts_compressed_blobs().await;
    let staging = if !server_takes_zstd || !upload_compression_enabled() {
        None
    } else {
        match upload_staging_dir().await {
            Ok(dir) => Some(dir),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "no staging dir, uploading uncompressed");
                None
            }
        }
    };

    if staging.is_none() {
        patching.store = None;
    }

    let max_part_bytes = init.max_upload_part_bytes.filter(|&n| n > 0);
    let mut put_futs = Vec::with_capacity(pending.len());
    for (f, sha) in pending {
        let uploaded = &uploaded;
        let paced_wait_ms = &paced_wait_ms;
        let progress = &progress;
        let upload_id = init.upload_id.as_str();
        let staging = staging.as_deref();
        let patching = &patching;
        let cand = candidates
            .get(f.relative_path.as_str())
            .filter(|c| bases_ok.contains(c.sha.as_str()) && c.sha != sha);
        let allow_v2 = patching.allow_inflated_v2 && crate::ai::compress::is_enabled();
        let allow_v3_patch = patching.allow_v3_patch && crate::ai::compress::is_enabled();
        let try_lepton = patching.allow_lepton
            && upload_compression_enabled()
            && crate::ai::compress::is_enabled()
            && is_jpeg_candidate(f);
        let try_v3_standalone = patching.allow_v3_standalone
            && staging.is_some()
            && crate::ai::compress::is_enabled()
            && !crate::ai::compress::is_game_active()
            && is_v3_candidate(f);
        put_futs.push(
            async move {
                if let Some(cand) = cand {
                    let base = cand.sha.as_str();
                    if let Some((patch, encoding)) = patching
                        .try_patch(f, &sha, cand, allow_v2, allow_v3_patch)
                        .await
                    {
                        if let Some(part_size) =
                            max_part_bytes.filter(|&cap| (patch.len() as u64) > cap)
                        {
                            cas_upload_bytes_in_parts(
                                client,
                                upload_id,
                                &sha,
                                &f.relative_path,
                                f.size_bytes,
                                &patch,
                                part_size,
                                Some(encoding),
                                Some(base),
                                paced_wait_ms,
                                uploaded,
                                denom,
                                progress,
                            )
                            .await?;
                        } else {
                            put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                                client
                                    .cas_upload_patch(
                                        upload_id,
                                        &sha,
                                        patch.clone(),
                                        base,
                                        encoding,
                                    )
                                    .await
                                    .with_context(|| format!("uploading {}", f.relative_path))?;
                                Ok(())
                            })
                            .await?;
                            let done =
                                uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                            progress(done, denom);
                        }
                        patching.patched(&sha, base, f, encoding, cand.cur_sketch.clone());
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                if try_lepton {
                    if let Some(lep) = make_lepton_for(f, &sha).await {
                        if let Some(part_size) =
                            max_part_bytes.filter(|&cap| (lep.len() as u64) > cap)
                        {
                            cas_upload_bytes_in_parts(
                                client,
                                upload_id,
                                &sha,
                                &f.relative_path,
                                f.size_bytes,
                                &lep,
                                part_size,
                                Some(crate::delta::LEPTON_JPEG),
                                None,
                                paced_wait_ms,
                                uploaded,
                                denom,
                                progress,
                            )
                            .await?;
                        } else {
                            put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                                client
                                    .cas_upload_encoded_blob(
                                        upload_id,
                                        &sha,
                                        lep.clone(),
                                        crate::delta::LEPTON_JPEG,
                                    )
                                    .await
                                    .with_context(|| format!("uploading {}", f.relative_path))?;
                                Ok(())
                            })
                            .await?;
                            let done =
                                uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                            progress(done, denom);
                        }
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                if try_v3_standalone {
                    if let Some(v3_blob) = make_v3_standalone_for(save_id, f, &sha).await {
                        if let Some(part_size) =
                            max_part_bytes.filter(|&cap| (v3_blob.len() as u64) > cap)
                        {
                            cas_upload_bytes_in_parts(
                                client,
                                upload_id,
                                &sha,
                                &f.relative_path,
                                f.size_bytes,
                                &v3_blob,
                                part_size,
                                Some(crate::delta::V3_STANDALONE),
                                None,
                                paced_wait_ms,
                                uploaded,
                                denom,
                                progress,
                            )
                            .await?;
                        } else {
                            put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                                client
                                    .cas_upload_encoded_blob(
                                        upload_id,
                                        &sha,
                                        v3_blob.clone(),
                                        crate::delta::V3_STANDALONE,
                                    )
                                    .await
                                    .with_context(|| format!("uploading {}", f.relative_path))?;
                                Ok(())
                            })
                            .await?;
                            let done =
                                uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                            progress(done, denom);
                        }
                        patching.keep_v3_base(f, &sha);
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                let staged = match staging {
                    Some(dir) => prepare_compressed(save_id, dir, &sha, f).await,
                    None => Staged::Unknown,
                };
                if let Staged::Zstd(tmp, stored) = &staged {
                    let put = if let Some(part_size) = max_part_bytes.filter(|&cap| *stored > cap) {
                        cas_upload_file_in_parts(
                            client,
                            upload_id,
                            &sha,
                            &f.relative_path,
                            tmp,
                            *stored,
                            f.size_bytes,
                            part_size,
                            Some("zstd"),
                            false,
                            paced_wait_ms,
                            uploaded,
                            denom,
                            progress,
                        )
                        .await
                    } else {
                        let res = put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                            let file = tokio::fs::File::open(tmp)
                                .await
                                .with_context(|| format!("opening {}", tmp.display()))?;
                            let stream = tokio_util::io::ReaderStream::new(file);
                            client
                                .cas_upload_blob(
                                    upload_id,
                                    &sha,
                                    reqwest::Body::wrap_stream(stream),
                                    *stored,
                                    true,
                                )
                                .await
                                .with_context(|| format!("uploading {}", f.relative_path))?;
                            Ok(())
                        })
                        .await;
                        if res.is_ok() {
                            let done =
                                uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                            progress(done, denom);
                        }
                        res
                    };
                    if let Err(e) = put {
                        let _ = tokio::fs::remove_file(tmp).await;
                        return Err(e);
                    }
                    if !patching.keep_staged(f, &sha, tmp) {
                        let _ = tokio::fs::remove_file(tmp).await;
                    }
                    return Ok::<_, anyhow::Error>(());
                }
                if let Some(part_size) = max_part_bytes.filter(|&cap| f.size_bytes > cap) {
                    cas_upload_file_in_parts(
                        client,
                        upload_id,
                        &sha,
                        &f.relative_path,
                        &f.absolute_path,
                        f.size_bytes,
                        f.size_bytes,
                        part_size,
                        None,
                        true,
                        paced_wait_ms,
                        uploaded,
                        denom,
                        progress,
                    )
                    .await?;
                } else {
                    put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                        let file = tokio::fs::File::open(&f.absolute_path)
                            .await
                            .with_context(|| format!("opening {}", f.absolute_path.display()))?;
                        let (stream, sent) = verified_stream(file, &sha, f.size_bytes);
                        let put = client
                            .cas_upload_blob(
                                upload_id,
                                &sha,
                                reqwest::Body::wrap_stream(stream),
                                f.size_bytes,
                                false,
                            )
                            .await;
                        // The server turns a blob down when its content is not its
                        // sha, so nothing wrong lands either way. Read here all the
                        // same: "the game rewrote the save" can be acted on, the
                        // server's 400 and a dropped connection cannot.
                        let sent = sent.lock().map_err(|_| anyhow!("upload hasher poisoned"))?;
                        if put.is_ok() || sent.refused {
                            verify_sent(&f.relative_path, &sha, f.size_bytes, &sent)?;
                        }
                        put.with_context(|| format!("uploading {}", f.relative_path))?;
                        Ok(())
                    })
                    .await?;
                    let done = uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                    progress(done, denom);
                }
                patching.keep_original(f, &sha);
                Ok::<_, anyhow::Error>(())
            }
            .boxed(),
        );
    }
    let sent = stream::iter(put_futs)
        .buffer_unordered(TRANSFER_CONCURRENCY)
        .try_collect::<Vec<()>>()
        .await;
    if let Err(e) = sent {
        patching.failed(&e).await;
        return Err(e);
    }
    progress(denom, denom);

    let snapshot = client
        .cas_commit(
            save_id,
            &CasCommit {
                upload_id: init.upload_id,
                base_version,
                device_name: crate::logship::device_name(),
                notes: origin.as_note().map(str::to_string),
                files: manifest,
            },
        )
        .await;
    let snapshot = match snapshot {
        Ok(s) => s,
        Err(e) => {
            patching.failed(&e).await;
            return Err(e).context("cas commit");
        }
    };
    patching.landed().await;
    crate::ai::compress::flush_memory();

    Ok(UploadOutcome {
        snapshot,
        file_count: files.len(),
        total_bytes,
        // Filled in by `upload_directory`, which is what sets the unreadable ones
        // aside.
        unreadable: Vec::new(),
        // With no plan there is no per-save cap to trim against.
        trimmed: None,
        landed: false,
    })
}

/// Hoard Cloud upload (content-addressed): hash each file, declare the manifest,
/// upload only the blobs the server is missing, commit.
///
/// Unlike the old archive path this never packs the whole save: each file is its
/// own R2 object keyed by its whole-file SHA-256, so a 600 MB save the game
/// rewrote in place with 10 MB of real change costs a 10 MB upload. Files are
/// never decompressed; the game's `.v3` and zip blobs are deduped whole.
#[allow(clippy::too_many_arguments)]
async fn upload_directory_cloud<F>(
    client: &ApiClient,
    save_id: &str,
    game_slug: &str,
    label: &str,
    root: &Path,
    files: &[UploadFile],
    total_bytes: u64,
    base_version: Option<i64>,
    head: Option<&ServerHead>,
    origin: VersionOrigin,
    progress: F,
    cache: &std::sync::Mutex<crate::hashcache::HashCache>,
) -> Result<UploadOutcome>
where
    F: Fn(u64, u64) + Send + Sync,
{
    progress(0, total_bytes);

    // 1. Whole-file SHA-256 of every file, the dedup key. Hashed once up front and
    //    cached by path so a per-save-cap trim-and-retry (below) does not re-read
    //    the files.
    let sha_by_path = hash_manifest(files, cache).await?;

    // 1b. Is it already up there? (ADR 0021 D.8.3.) With the hashes already
    // computed, asking the server's truth whether this exact content is its head
    // costs neither a request nor another read, and if it is, the upload a daemon
    // restart left half done did commit, so uploading again would only create a
    // duplicate version (quota, R2 ops and a pointless pull on every other
    // machine). Anti-relaunch against the server, not against a local flag that
    // does not survive a restart.
    if let Some(head) = head.filter(|h| !h.digest.is_empty()) {
        let digest = manifest_digest(files.iter().map(|f| {
            (
                f.relative_path.as_str(),
                sha_by_path[f.relative_path.as_str()].as_str(),
                f.size_bytes as i64,
            )
        }));
        if digest == head.digest {
            tracing::info!(
                save_id,
                version_num = head.version_num,
                "cloud upload skipped: this exact content is already the server's head"
            );
            return Ok(UploadOutcome {
                snapshot: landed_snapshot(save_id, head, files.len(), total_bytes),
                file_count: files.len(),
                total_bytes,
                unreadable: Vec::new(),
                trimmed: None,
                landed: true,
            });
        }
    }

    // Working set, newest first, so if the save is too big for the plan's per-save
    // cap we keep the most recent saves and drop the oldest: a generic rule
    // (recency and size only, no per-game knowledge) that lets a huge Paradox
    // `save games` folder back up *partially* instead of failing whole. `trimmed`
    // records what was left out for the UI's "your plan isn't big enough" nudge.
    let mut working: Vec<&UploadFile> = files.iter().collect();
    working.sort_by_key(|f| std::cmp::Reverse(f.modified));
    let mut trimmed: Option<TrimInfo> = None;

    // The pre-emptive trim: if we already know this plan's cap, the server does not
    // need to remind us again.
    //
    // The cap is only learned by being refused, since no endpoint states it, so the
    // session's first big copy still costs a 413. The rest do not: they are trimmed
    // here and go up first time. It is the difference between asking once and
    // asking on every autosave, which is what turned five users into 12,996
    // refusals a week.
    if let Some(cap) = client.plan_cap() {
        if total_bytes > cap.limit_bytes {
            if let Some(info) = trim_to_cap(&mut working, cap.limit_bytes, &cap.plan) {
                tracing::debug!(
                    save_id,
                    game_slug,
                    limit_bytes = cap.limit_bytes,
                    kept_files = info.kept_files,
                    omitted_files = info.omitted_files,
                    "cloud: trimmed to the known per-save cap without asking"
                );
                trimmed = Some(info);
            }
        }
    }

    let mut patching = Patching::open(client, root, save_id).await;
    let candidates = patching.candidates(files, &sha_by_path).await;
    // One base per new content: files sharing a sha upload once.
    let mut patch_from: Vec<crate::api::CloudPatchFrom> = Vec::new();
    for (rel, cand) in &candidates {
        let sha = &sha_by_path[*rel];
        if sha != &cand.sha && !patch_from.iter().any(|p| p.sha256 == *sha) {
            patch_from.push(crate::api::CloudPatchFrom {
                sha256: sha.clone(),
                base: cand.sha.clone(),
            });
        }
    }
    patch_from.sort_by(|a, b| a.sha256.cmp(&b.sha256));

    let lepton_shas = if patching.allow_lepton
        && upload_compression_enabled()
        && crate::ai::compress::is_enabled()
    {
        collect_lepton_shas(&working, &sha_by_path).await
    } else {
        Vec::new()
    };

    let v3_shas = if patching.allow_v3_standalone
        && upload_compression_enabled()
        && crate::ai::compress::is_enabled()
        && !crate::ai::compress::is_game_active()
    {
        collect_v3_shas(&working, &sha_by_path).await
    } else {
        Vec::new()
    };

    // 2/3/4. Declare manifest → upload missing blobs → commit. Wrapped in a
    // loop so a per-save-cap 413 can trim the working set and retry exactly
    // once (the trim can only shrink, so it converges).
    let (init, by_sha, file_count, total_bytes) = loop {
        let file_count = working.len();
        let logical: u64 = working.iter().map(|f| f.size_bytes).sum();

        let manifest: Vec<CloudCasFileEntry> = working
            .iter()
            .map(|f| CloudCasFileEntry {
                relative_path: f.relative_path.clone(),
                sha256: sha_by_path[f.relative_path.as_str()].clone(),
                size_bytes: f.size_bytes as i64,
                modified_at: f
                    .modified
                    .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64),
            })
            .collect();

        match client
            .cloud_cas_init(&CloudCasInit {
                save_id: save_id.to_string(),
                game_slug: game_slug.to_string(),
                label: Some(label.to_string()),
                device_name: crate::logship::device_name(),
                notes: origin.as_note().map(str::to_string),
                backup_only: false,
                base_version,
                files: manifest,
                patch_from: patch_from.clone(),
                lepton_shas: lepton_shas.clone(),
                v3_shas: v3_shas.clone(),
                conditional_put: true,
            })
            .await
        {
            Ok(init) => {
                // Files sharing a SHA upload once.
                let mut by_sha: HashMap<&str, &UploadFile> = HashMap::new();
                for f in &working {
                    by_sha
                        .entry(sha_by_path[f.relative_path.as_str()].as_str())
                        .or_insert(*f);
                }
                break (init, by_sha, file_count, logical);
            }
            Err(e) => {
                // Per-save size cap (413). Trim to the newest files that fit
                // under the cap and retry once. Only trim on the first hit
                // (`trimmed.is_none()`) so we can't loop.
                let cap = if trimmed.is_none() {
                    e.downcast_ref::<crate::api::ApiError>()
                        .and_then(|api_err| match api_err {
                            crate::api::ApiError::TooLarge(d) if d.limit_bytes > 0 => {
                                Some(d.clone())
                            }
                            _ => None,
                        })
                } else {
                    None
                };
                let Some(detail) = cap else {
                    return Err(e).context("cloud cas init");
                };
                // Record it before anything else: even if this trim fails, the
                // next copy will not have to ask.
                client.remember_plan_cap(detail.limit_bytes, &detail.plan);
                let Some(info) = trim_to_cap(&mut working, detail.limit_bytes, &detail.plan) else {
                    // Even the single newest file is over the cap, so there is
                    // nothing to trim to; let the caller surface it as terminal
                    // too-large.
                    return Err(e).context("cloud cas init");
                };
                tracing::warn!(
                    save_id,
                    game_slug,
                    plan = %detail.plan,
                    limit_bytes = detail.limit_bytes,
                    kept_files = info.kept_files,
                    omitted_files = info.omitted_files,
                    "cloud: save exceeds plan per-save cap, uploading only the newest files that fit"
                );
                trimmed = Some(info);
                continue;
            }
        }
    };
    let upload_total: u64 = init
        .missing
        .iter()
        .map(|b| b.size_bytes.max(0) as u64)
        .sum();
    // Progress is reported against the bytes actually transferred, so the bar
    // reflects the real (deduped) upload rather than the whole save size.
    let denom = upload_total.max(1);
    // Resolve every missing blob to its source file before moving any bytes,
    // so a manifest mismatch aborts up front rather than mid-upload.
    let mut pending: Vec<(&CloudCasMissingBlob, &UploadFile)> =
        Vec::with_capacity(init.missing.len());
    for blob in &init.missing {
        let Some(f) = by_sha.get(blob.sha256.as_str()) else {
            bail!(
                "server requested a blob not in the manifest: {}",
                blob.sha256
            );
        };
        pending.push((blob, *f));
    }
    // A few PUTs in flight at once: presigned-URL round-trip latency, not
    // bandwidth, dominates the many-small-blobs shape. Completion order is
    // irrelevant, since each blob is its own R2 object, so progress just counts
    // bytes as they land. (An eager Vec of boxed futures for the same
    // trait-inference reason as the hashing pass above.)
    let uploaded = AtomicU64::new(0);
    // Shared across every worker: the pacer waits are the same queue, so the
    // give-up budget has to be counted once for the whole upload.
    let paced_wait_ms = AtomicU64::new(0);
    progress(0, denom);
    // Where the compressed copies live while they are being sent. Deliberately
    // the cache directory and not the system temp: on most Linux boxes `/tmp` is
    // a tmpfs, so staging a compressed save there would spend RAM to save
    // bandwidth, which on a Steam Deck is the wrong trade entirely.
    //
    // An `Err` here is not fatal. Compression is an optimisation, so a machine
    // that will not give us a scratch directory uploads raw exactly as before.
    //
    // `HOARD_UPLOAD_COMPRESS=0` turns it off. It exists so `hoard-pruebas` can
    // measure the same upload both ways in one run, and it doubles as the way
    // out if compressing on the client ever turns out to be the wrong trade on
    // some machine: no release needed, no server change.
    // Gated on the server saying it understands compressed blobs, exactly like
    // the self-hosted path. Without this a 1.1.7 client against a server still
    // on 1.1.6 would compress, the server would file the bytes under the raw
    // sha with no encoding recorded anywhere, and that version would never
    // restore again: the download hands back zstd bytes that fail their own sha
    // check. The upload reports success, so nobody finds out until somebody
    // tries to get their save back.
    //
    // It also settles the release order. The rule here is normally app first
    // and server an hour later; for this change that order is backwards, and
    // this gate is what makes it stop mattering.
    let server_takes_zstd = client.accepts_compressed_blobs().await;
    let staging = if !server_takes_zstd || !upload_compression_enabled() {
        None
    } else {
        match upload_staging_dir().await {
            Ok(dir) => Some(dir),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "no staging dir, uploading uncompressed");
                None
            }
        }
    };
    let compressed_shas = std::sync::Mutex::new(Vec::<String>::new());
    let raw_shas = std::sync::Mutex::new(Vec::<String>::new());
    let lepton_committed = std::sync::Mutex::new(Vec::<String>::new());
    let v3_committed = std::sync::Mutex::new(Vec::<String>::new());
    if staging.is_none() {
        patching.store = None;
    }

    let mut small_futs = Vec::new();
    let mut large_futs = Vec::new();
    for (blob, f) in pending {
        let uploaded = &uploaded;
        let paced_wait_ms = &paced_wait_ms;
        let progress = &progress;
        let staging = staging.as_deref();
        let compressed_shas = &compressed_shas;
        let raw_shas = &raw_shas;
        let lepton_committed = &lepton_committed;
        let v3_committed = &v3_committed;
        let patching = &patching;
        let cand_opt = candidates.get(f.relative_path.as_str());
        // The server's word on the base, and its own links: a patch never goes
        // where the whole blob does.
        let patch_to = blob.patch.as_ref().filter(|p| p.base != blob.sha256);
        let queue = if f.size_bytes < SMALL_BLOB_BYTES {
            &mut small_futs
        } else {
            &mut large_futs
        };
        queue.push(
            async move {
                if let Some(to) = patch_to {
                    let allow_v2 =
                        to.inflated_v2_upload.is_some() && crate::ai::compress::is_enabled();
                    let allow_v3_patch =
                        to.v3_upload.is_some() && crate::ai::compress::is_enabled();
                    let fallback_cand = CandidateBase {
                        sha: to.base.clone(),
                        sk_hits: 0,
                        cur_sketch: Vec::new(),
                        cur_kind_tag: 0,
                    };
                    let cand = cand_opt
                        .filter(|c| c.sha == to.base)
                        .unwrap_or(&fallback_cand);
                    if let Some((patch, encoding)) = patching
                        .try_patch(f, &blob.sha256, cand, allow_v2, allow_v3_patch)
                        .await
                    {
                        let base = &to.base;
                        let url = match encoding {
                            crate::delta::V3_PATCH => to.v3_upload.as_ref().unwrap_or(&to.upload),
                            crate::delta::INFLATED_V2 => to
                                .inflated_v2_upload
                                .as_ref()
                                .unwrap_or(&to.inflated_upload),
                            crate::delta::INFLATED => &to.inflated_upload,
                            _ => &to.upload,
                        };
                        let len = patch.len() as u64;
                        let patch = bytes::Bytes::from(patch);
                        put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                            let body = stream::once(std::future::ready(Ok(patch.clone())));
                            client
                                .put_presigned(url, body, len)
                                .await
                                .with_context(|| format!("uploading {}", f.relative_path))?;
                            Ok(())
                        })
                        .await?;
                        patching.patched(&blob.sha256, base, f, encoding, cand.cur_sketch.clone());
                        let done =
                            uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                        progress(done, denom);
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                if let Some(lep_url) = blob
                    .lepton_upload
                    .as_ref()
                    .filter(|_| staging.is_some() && crate::ai::compress::is_enabled())
                {
                    if let Some(lep) = make_lepton_for(f, &blob.sha256).await {
                        let len = lep.len() as u64;
                        let lep = bytes::Bytes::from(lep);
                        put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                            let body = stream::once(std::future::ready(Ok(lep.clone())));
                            client
                                .put_presigned(lep_url, body, len)
                                .await
                                .with_context(|| format!("uploading {}", f.relative_path))
                        })
                        .await?;
                        // A 412 counts too: this key only ever holds this content in
                        // this encoding, left there by an attempt that was cut short.
                        // Left unsaid, the server looks for the whole blob, does not
                        // find it and refuses every retry.
                        if let Ok(mut l) = lepton_committed.lock() {
                            l.push(blob.sha256.clone());
                        }
                        let done =
                            uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                        progress(done, denom);
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                if let Some(v3_url) = blob.v3_upload.as_ref().filter(|_| {
                    staging.is_some()
                        && crate::ai::compress::is_enabled()
                        && !crate::ai::compress::is_game_active()
                }) {
                    if let Some(v3_blob) = make_v3_standalone_for(save_id, f, &blob.sha256).await {
                        let len = v3_blob.len() as u64;
                        let v3_blob = bytes::Bytes::from(v3_blob);
                        put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                            let body = stream::once(std::future::ready(Ok(v3_blob.clone())));
                            client
                                .put_presigned(v3_url, body, len)
                                .await
                                .with_context(|| format!("uploading {}", f.relative_path))
                        })
                        .await?;
                        // A 412 counts too, as with lepton above.
                        if let Ok(mut v) = v3_committed.lock() {
                            v.push(blob.sha256.clone());
                        }
                        patching.keep_v3_base(f, &blob.sha256);
                        let done =
                            uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                        progress(done, denom);
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                let staged = match staging {
                    Some(dir) => prepare_compressed(save_id, dir, &blob.sha256, f).await,
                    None => Staged::Unknown,
                };

                if let Staged::Zstd(tmp, stored) = &staged {
                    let put = put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                        let file = tokio::fs::File::open(tmp)
                            .await
                            .with_context(|| format!("opening {}", tmp.display()))?;
                        let stream = tokio_util::io::ReaderStream::new(file);
                        client
                            .put_presigned(&blob.upload, stream, *stored)
                            .await
                            .with_context(|| format!("uploading {}", f.relative_path))
                    })
                    .await;
                    let outcome = match put {
                        Ok(o) => o,
                        Err(e) => {
                            let _ = tokio::fs::remove_file(tmp).await;
                            return Err(e);
                        }
                    };
                    if !patching.keep_staged(f, &blob.sha256, tmp) {
                        let _ = tokio::fs::remove_file(tmp).await;
                    }
                    // Only declare zstd when our PUT actually stored the object.
                    // On 412 (`AlreadyStored`), an earlier attempt may have put
                    // raw bytes at the key, and tagging that row `zstd` would
                    // break every future download.
                    if matches!(outcome, PutOutcome::Stored) {
                        if let Ok(mut c) = compressed_shas.lock() {
                            c.push(blob.sha256.clone());
                        }
                    }
                } else {
                    let outcome = put_blob_paced(&f.relative_path, paced_wait_ms, || async {
                        let file = tokio::fs::File::open(&f.absolute_path)
                            .await
                            .with_context(|| format!("opening {}", f.absolute_path.display()))?;
                        let (stream, sent) = verified_stream(file, &blob.sha256, f.size_bytes);
                        let put = client
                            .put_presigned(&blob.upload, stream, f.size_bytes)
                            .await;
                        // What must not happen, and what did, is a version being
                        // confirmed that points at bytes that are not its own. The
                        // stream refuses to finish a PUT whose bytes don't match, so a
                        // file that changed under us ends as a cut-short request and
                        // nothing lands; the next backup picks up the new contents.
                        let sent = sent.lock().map_err(|_| anyhow!("upload hasher poisoned"))?;
                        match put {
                            Ok(PutOutcome::Stored) => {
                                verify_sent(&f.relative_path, &blob.sha256, f.size_bytes, &sent)?;
                                Ok(PutOutcome::Stored)
                            }
                            // Not ours to check: the bytes were already at the key, and
                            // this send may never have been read.
                            Ok(PutOutcome::AlreadyStored) => Ok(PutOutcome::AlreadyStored),
                            Err(e) => {
                                if sent.refused {
                                    verify_sent(
                                        &f.relative_path,
                                        &blob.sha256,
                                        f.size_bytes,
                                        &sent,
                                    )?;
                                }
                                Err(e.context(format!("uploading {}", f.relative_path)))
                            }
                        }
                    })
                    .await?;
                    if matches!(staged, Staged::Raw) && matches!(outcome, PutOutcome::Stored) {
                        if let Ok(mut r) = raw_shas.lock() {
                            r.push(blob.sha256.clone());
                        }
                    }
                    patching.keep_original(f, &blob.sha256);
                }
                let done = uploaded.fetch_add(f.size_bytes, Ordering::Relaxed) + f.size_bytes;
                progress(done, denom);
                Ok::<_, anyhow::Error>(())
            }
            .boxed(),
        );
    }
    let sent = futures::try_join!(
        stream::iter(small_futs)
            .buffer_unordered(SMALL_TRANSFER_CONCURRENCY)
            .try_collect::<Vec<()>>(),
        stream::iter(large_futs)
            .buffer_unordered(TRANSFER_CONCURRENCY)
            .try_collect::<Vec<()>>(),
    );
    if let Err(e) = sent {
        patching.failed(&e).await;
        return Err(e);
    }

    // 4. Commit: the server verifies the new blobs landed and finalizes. The commit
    // must target the *canonical* cloud save id: when another device already
    // created this (game, label) under a different id, the server resolved ours to
    // that one at init, and committing against our local id would 404 forever.
    let canonical_id = init.save_id.as_deref().unwrap_or(save_id);
    if canonical_id != save_id {
        tracing::info!(
            local_save_id = save_id,
            canonical_save_id = canonical_id,
            game_slug,
            label,
            "cloud save id diverged, committing against the canonical cloud id"
        );
    }
    let compressed_shas = compressed_shas
        .into_inner()
        .map_err(|_| anyhow!("compressed blob list poisoned"))?;
    let raw_shas = raw_shas
        .into_inner()
        .map_err(|_| anyhow!("raw blob list poisoned"))?;
    let lepton_committed = lepton_committed
        .into_inner()
        .map_err(|_| anyhow!("lepton blob list poisoned"))?;
    let v3_committed = v3_committed
        .into_inner()
        .map_err(|_| anyhow!("v3 blob list poisoned"))?;
    let commit = client
        .cloud_cas_commit(
            canonical_id,
            init.version_num,
            init.upload_id,
            &compressed_shas,
            &raw_shas,
            &patching.patches(),
            &lepton_committed,
            &v3_committed,
        )
        .await;
    let commit = match commit {
        Ok(c) => c,
        Err(e) => {
            patching.failed(&e).await;
            return Err(e).context("cloud cas commit");
        }
    };
    patching.landed().await;
    crate::ai::compress::flush_memory();

    // Synthesize a Snapshot for the shared `UploadOutcome` shape.
    // `total_size_bytes` is the logical save size (sum of file sizes), matching
    // self-hosted snapshot semantics.
    let snapshot = Snapshot {
        id: String::new(),
        // The canonical id comes back from the cloud commit; if it arrived in a
        // shape the gate does not recognise, the synthetic `Snapshot` goes
        // without it rather than bringing down a backup that ALREADY uploaded
        // the bytes.
        save_id: SaveId::parse(&commit.save_id).ok(),
        version_num: commit.version_num,
        parent_version: base_version,
        device_name: crate::logship::device_name(),
        notes: origin.as_note().map(str::to_string),
        file_count: file_count as i64,
        total_size_bytes: total_bytes as i64,
        is_pinned: false,
        pin_order: None,
        name: None,
        keeper: false,
        created_at: OffsetDateTime::now_utc(),
        deleted_at: None,
        // Derived server-side from the manifest, and the cloud commit response
        // doesn't carry it back. Nothing is lost: this synthetic snapshot only
        // reports what just landed, and the History view reads the real row.
        insight: None,
    };
    Ok(UploadOutcome {
        snapshot,
        file_count,
        total_bytes,
        unreadable: Vec::new(),
        trimmed,
        landed: false,
    })
}

struct CandidateBase {
    sha: String,
    sk_hits: usize,
    cur_sketch: Vec<u64>,
    cur_kind_tag: u8,
}

/// Whole copies kept on this machine, which one each file of this save last
/// was, and what this upload leaves behind for the next one. Empty when the
/// server doesn't take patches.
struct Patching {
    save_id: String,
    store: Option<crate::bases::BaseStore>,
    keyframes: Option<crate::bases::Keyframes>,
    allow_inflated_v2: bool,
    allow_lepton: bool,
    allow_v3_standalone: bool,
    allow_v3_patch: bool,
    // One patch at a time: base and file are both held in memory.
    gate: tokio::sync::Semaphore,
    uploaded: std::sync::Mutex<Vec<Uploaded>>,
    refreshed: std::sync::Mutex<Vec<(String, PathBuf, u64)>>,
}

enum Uploaded {
    Patch {
        sha: String,
        base: String,
        rel: String,
        encoding: &'static str,
        delta_sketch: Vec<u64>,
    },
    /// The compressed copy staged for the upload: ours to move or delete.
    Staged {
        sha: String,
        rel: String,
        tmp: PathBuf,
        orig_path: PathBuf,
        raw_len: u64,
    },
    /// The user's file, sent raw or as `hoard-v3`: copied, never moved or deleted.
    Original {
        sha: String,
        rel: String,
        path: PathBuf,
        raw_len: u64,
    },
}

impl Patching {
    async fn open(client: &ApiClient, root: &Path, save_id: &str) -> Self {
        let store = if upload_compression_enabled() && client.accepts_patches().await {
            crate::bases::BaseStore::open()
        } else {
            None
        };
        let allow_inflated_v2 = client.accepts_encoding(crate::delta::INFLATED_V2).await;
        let allow_lepton = client.accepts_encoding(crate::delta::LEPTON_JPEG).await;
        let allow_v3_standalone = client.accepts_encoding(crate::delta::V3_STANDALONE).await;
        let allow_v3_patch = client.accepts_encoding(crate::delta::V3_PATCH).await;
        let keyframes = store.as_ref().map(|_| crate::bases::Keyframes::open(root));
        Self {
            save_id: save_id.to_string(),
            store,
            keyframes,
            allow_inflated_v2,
            allow_lepton,
            allow_v3_standalone,
            allow_v3_patch,
            gate: tokio::sync::Semaphore::new(1),
            uploaded: Default::default(),
            refreshed: Default::default(),
        }
    }

    /// Each qualifying file's best local base copy via Buzhash CDC bottom-64
    /// MinHash, exact path, normalized stem, and dir+ext fallback. Files whose
    /// patch drift passed the keyframe-refresh bar skip patching so they upload
    /// whole as a fresh depth-1 base.
    async fn candidates<'a>(
        &self,
        files: &'a [UploadFile],
        sha_by_path: &HashMap<&str, String>,
    ) -> HashMap<&'a str, CandidateBase> {
        let (Some(st), Some(kf)) = (&self.store, &self.keyframes) else {
            return HashMap::new();
        };
        let ai_on = crate::ai::compress::is_enabled();
        let mut out = HashMap::new();
        for f in files.iter().filter(|f| keeps(f)) {
            if ai_on
                && crate::ai::compress::should_refresh_keyframe(
                    &self.save_id,
                    &f.relative_path,
                    &f.absolute_path,
                    f.size_bytes,
                )
            {
                if let Ok(mut r) = self.refreshed.lock() {
                    r.push((
                        f.relative_path.clone(),
                        f.absolute_path.clone(),
                        f.size_bytes,
                    ));
                }
                continue;
            }
            let cur_sha = sha_by_path
                .get(f.relative_path.as_str())
                .map(String::as_str)
                .unwrap_or("");
            let need_content_probe = !kf.has_exact(&f.relative_path, st) || kf.has_fingerprints();
            let (cdc_sketch, kind_tag, legacy_fp) = if need_content_probe {
                let p = f.absolute_path.clone();
                let need_legacy = !kf.has_exact(&f.relative_path, st);
                crate::ai::compress::worker::run(move || {
                    let cdc = crate::bases::compute_cdc_sketch_file(&p);
                    let legacy = if need_legacy {
                        crate::bases::compute_simhash_file(&p)
                    } else {
                        None
                    };
                    (cdc, legacy)
                })
                .await
                .ok()
                .map(|(cdc, legacy)| {
                    let (sk, kt) = cdc.unwrap_or_default();
                    (sk, kt, legacy)
                })
                .unwrap_or_default()
            } else {
                (Vec::new(), 0, None)
            };
            if let Some((base_sha, sk_hits)) = kf.best_candidate_cdc(
                &f.relative_path,
                cur_sha,
                f.size_bytes,
                (!cdc_sketch.is_empty()).then_some(cdc_sketch.as_slice()),
                legacy_fp.as_ref(),
                st,
            ) {
                let sk_hits = if sk_hits == 0 && !cdc_sketch.is_empty() {
                    kf.base_sketch(&base_sha)
                        .map(|bs| crate::bases::cdc_sketch_overlap(&cdc_sketch, bs))
                        .unwrap_or(0)
                } else {
                    sk_hits
                };
                out.insert(
                    f.relative_path.as_str(),
                    CandidateBase {
                        sha: base_sha,
                        sk_hits,
                        cur_sketch: cdc_sketch,
                        cur_kind_tag: kind_tag,
                    },
                );
            }
        }
        out
    }

    async fn try_patch(
        &self,
        f: &UploadFile,
        sha: &str,
        cand: &CandidateBase,
        allow_v2: bool,
        allow_v3: bool,
    ) -> Option<(Vec<u8>, &'static str)> {
        let store = self.store.as_ref()?;
        let (patch, encoding, standalone_est) = make_patch_for(
            &self.save_id,
            store,
            &cand.sha,
            cand.sk_hits,
            f,
            sha,
            allow_v2,
            allow_v3,
            &self.gate,
        )
        .await?;
        let fast_accept = patch.len() < 128
            || (patch.len() < 4096 && (patch.len() as u64).saturating_mul(200) < f.size_bytes);
        if !fast_accept {
            if let Some(kf) = &self.keyframes {
                if !kf.should_use_delta(
                    &f.relative_path,
                    &cand.sha,
                    f.size_bytes,
                    cand.cur_kind_tag,
                    &cand.cur_sketch,
                    patch.len() as u64,
                    standalone_est,
                ) {
                    return None;
                }
            }
        }
        Some((patch, encoding))
    }

    fn push(&self, s: Uploaded) {
        if let Ok(mut v) = self.uploaded.lock() {
            v.push(s);
        }
    }

    fn patched(
        &self,
        sha: &str,
        base: &str,
        f: &UploadFile,
        encoding: &'static str,
        delta_sketch: Vec<u64>,
    ) {
        self.push(Uploaded::Patch {
            sha: sha.to_string(),
            base: base.to_string(),
            rel: f.relative_path.clone(),
            encoding,
            delta_sketch,
        });
    }

    /// Whether `tmp` stays as the next base; if not, the caller deletes it.
    fn keep_staged(&self, f: &UploadFile, sha: &str, tmp: &Path) -> bool {
        let keep_mem = !crate::ai::compress::is_enabled()
            || crate::ai::compress::should_keep_base(
                &self.save_id,
                &f.relative_path,
                &f.absolute_path,
                f.size_bytes,
            );
        let kept = self.store.is_some() && keeps(f) && keep_mem;
        if kept {
            self.push(Uploaded::Staged {
                sha: sha.to_string(),
                rel: f.relative_path.clone(),
                tmp: tmp.to_path_buf(),
                orig_path: f.absolute_path.clone(),
                raw_len: f.size_bytes,
            });
        }
        kept
    }

    fn keep_original(&self, f: &UploadFile, sha: &str) {
        let keep_mem = !crate::ai::compress::is_enabled()
            || crate::ai::compress::should_keep_base(
                &self.save_id,
                &f.relative_path,
                &f.absolute_path,
                f.size_bytes,
            );
        if self.store.is_some()
            && keeps(f)
            && keep_mem
            && crate::bases::keeps_raw_base(&f.absolute_path)
        {
            self.push(Uploaded::Original {
                sha: sha.to_string(),
                rel: f.relative_path.clone(),
                path: f.absolute_path.clone(),
                raw_len: f.size_bytes,
            });
        }
    }

    /// Keeps a local base copy for a file uploaded standalone as `hoard-v3`
    /// so later versions can emit `hoard-patch-v3` deltas against it.
    fn keep_v3_base(&self, f: &UploadFile, sha: &str) {
        if self.store.is_some() && keeps(f) {
            self.push(Uploaded::Original {
                sha: sha.to_string(),
                rel: f.relative_path.clone(),
                path: f.absolute_path.clone(),
                raw_len: f.size_bytes,
            });
        }
    }

    /// (sha, base, encoding) of what went up as a patch.
    fn patches(&self) -> Vec<(String, String, &'static str)> {
        let Ok(v) = self.uploaded.lock() else {
            return Vec::new();
        };
        v.iter()
            .filter_map(|s| match s {
                Uploaded::Patch {
                    sha,
                    base,
                    encoding,
                    ..
                } => Some((sha.clone(), base.clone(), *encoding)),
                _ => None,
            })
            .collect()
    }

    fn take_uploaded(&mut self) -> Vec<Uploaded> {
        self.uploaded
            .get_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Drops the staged copies, and a base the server no longer has, so the
    /// retry sends that file whole.
    async fn failed(&mut self, e: &anyhow::Error) {
        for s in self.take_uploaded() {
            if let Uploaded::Staged { tmp, .. } = s {
                let _ = tokio::fs::remove_file(tmp).await;
            }
        }
        let gone = e.chain().find_map(|c| match c.downcast_ref() {
            Some(crate::api::ApiError::PatchBaseGone(base)) => Some(base.clone()),
            _ => None,
        });
        if let (Some(base), Some(st), Some(kf)) = (gone, &self.store, self.keyframes.as_mut()) {
            st.forget(&base);
            kf.forget_sha(&base);
            kf.save();
        }
    }

    /// What went up whole is the next base; a patched file keeps its base.
    async fn landed(&mut self) {
        let sent = self.take_uploaded();
        let refreshed = self
            .refreshed
            .get_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        for (rel, path, size) in refreshed {
            crate::ai::compress::note_keyframe_refreshed(&self.save_id, &rel, &path, size);
        }
        let (Some(st), Some(kf)) = (&self.store, self.keyframes.as_mut()) else {
            return;
        };
        for s in sent {
            match s {
                Uploaded::Patch {
                    base,
                    rel,
                    delta_sketch,
                    ..
                } => kf.record_delta_used(&rel, &base, delta_sketch),
                Uploaded::Staged {
                    sha,
                    rel,
                    tmp,
                    orig_path,
                    raw_len,
                } => {
                    let p_cdc = orig_path.clone();
                    let (cdc, fp) = crate::ai::compress::worker::run(move || {
                        let cdc = crate::bases::compute_cdc_sketch_file(&p_cdc);
                        let fp = crate::bases::compute_simhash_file(&p_cdc);
                        (cdc, fp)
                    })
                    .await
                    .ok()
                    .unwrap_or((None, None));
                    st.adopt(&sha, &tmp);
                    if let Some((sketch, kind_tag)) = cdc {
                        kf.set_with_cdc(&rel, &sha, sketch, raw_len, kind_tag);
                    }
                    if fp.is_some() {
                        kf.set_with_fp(&rel, &sha, fp);
                    }
                }
                Uploaded::Original {
                    sha,
                    rel,
                    path,
                    raw_len,
                } => {
                    let fp_path = path.clone();
                    let (cdc, fp) = crate::ai::compress::worker::run(move || {
                        let cdc = crate::bases::compute_cdc_sketch_file(&fp_path);
                        let fp = crate::bases::compute_simhash_file(&fp_path);
                        (cdc, fp)
                    })
                    .await
                    .ok()
                    .unwrap_or((None, None));
                    st.keep_file(&sha, &path).await;
                    if let Some((sketch, kind_tag)) = cdc {
                        kf.set_with_cdc(&rel, &sha, sketch, raw_len, kind_tag);
                    }
                    if fp.is_some() {
                        kf.set_with_fp(&rel, &sha, fp);
                    }
                }
            }
        }
        kf.save();
        st.prune();
    }
}

/// Files worth a base: big enough for a patch to pay, small enough to hold.
fn keeps(f: &UploadFile) -> bool {
    (crate::bases::PATCH_MIN_BYTES..=crate::bases::PATCH_MAX_BYTES).contains(&f.size_bytes)
}

const LEPTON_MIN_BYTES: u64 = 4096;
const LEPTON_MAX_BYTES: u64 = 64 << 20;

fn is_jpeg_candidate(f: &UploadFile) -> bool {
    if !(LEPTON_MIN_BYTES..=LEPTON_MAX_BYTES).contains(&f.size_bytes) {
        return false;
    }
    let ext = f
        .relative_path
        .rsplit('/')
        .next()
        .and_then(|n| n.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()))
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "jfif" | "thm" | "thumb" | "pic" | "img" | ""
    )
}

async fn collect_lepton_shas(
    working: &[&UploadFile],
    sha_by_path: &HashMap<&str, String>,
) -> Vec<String> {
    let candidates: Vec<(PathBuf, String)> = working
        .iter()
        .filter(|f| is_jpeg_candidate(f))
        .map(|f| {
            (
                f.absolute_path.clone(),
                sha_by_path[f.relative_path.as_str()].clone(),
            )
        })
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    crate::ai::compress::worker::run(move || {
        use std::io::Read;
        let mut out = Vec::new();
        for (path, sha) in candidates {
            let mut head = [0u8; 3];
            let is_jpg = std::fs::File::open(&path)
                .and_then(|mut f| f.read_exact(&mut head))
                .is_ok()
                && head == [0xff, 0xd8, 0xff];
            if is_jpg && !out.contains(&sha) {
                out.push(sha);
            }
        }
        out.sort();
        out
    })
    .await
    .unwrap_or_default()
}

async fn make_lepton_for(f: &UploadFile, sha: &str) -> Option<Vec<u8>> {
    let path = f.absolute_path.clone();
    let sha = sha.to_string();
    let rel = f.relative_path.clone();
    match crate::ai::compress::worker::run(move || -> Result<Option<Vec<u8>>> {
        let raw = std::fs::read(&path)?;
        crate::delta::make_lepton(&raw, &sha)
    })
    .await
    {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            tracing::warn!(path = %rel, error = %format!("{e:#}"), "lepton encode failed, falling back");
            None
        }
        Err(_) => None,
    }
}

const V3_MIN_BYTES: u64 = 1024;
const V3_MAX_BYTES: u64 = 64 << 20;

fn is_v3_candidate(f: &UploadFile) -> bool {
    (V3_MIN_BYTES..=V3_MAX_BYTES).contains(&f.size_bytes)
}

async fn collect_v3_shas(
    working: &[&UploadFile],
    sha_by_path: &HashMap<&str, String>,
) -> Vec<String> {
    let candidates: Vec<(PathBuf, String)> = working
        .iter()
        .filter(|f| is_v3_candidate(f))
        .take(2_000)
        .map(|f| {
            (
                f.absolute_path.clone(),
                sha_by_path[f.relative_path.as_str()].clone(),
            )
        })
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    crate::ai::compress::worker::run(move || {
        use std::io::Read;
        let mut out = Vec::new();
        for (path, sha) in candidates {
            let mut head = [0u8; 64];
            let Ok(mut file) = std::fs::File::open(&path) else {
                continue;
            };
            let Ok(n) = file.read(&mut head) else {
                continue;
            };
            let h = &head[..n];
            if h.len() < 16
                || h.starts_with(&[0xff, 0xd8, 0xff])
                || h.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
                || h.starts_with(b"OggS")
                || (h.len() >= 12 && &h[4..8] == b"ftyp")
                || hoard_deflate::struct_bin::looks_text_like(h)
            {
                continue;
            }
            if !out.contains(&sha) {
                out.push(sha);
            }
        }
        out.sort();
        out
    })
    .await
    .unwrap_or_default()
}

async fn make_v3_standalone_for(save_id: &str, f: &UploadFile, sha: &str) -> Option<Vec<u8>> {
    let save_id = save_id.to_string();
    let rel = f.relative_path.clone();
    let path = f.absolute_path.clone();
    let sha = sha.to_string();
    let size_bytes = f.size_bytes;
    let res = crate::ai::compress::worker::run(move || -> Result<Option<Vec<u8>>> {
        let raw = std::fs::read(&path)?;
        if hex::encode(Sha256::digest(&raw)) != sha {
            return Ok(None);
        }
        let head = &raw[..raw.len().min(4096)];
        let (magic_tag, ent_bucket, hint_raw, hint_zlib) =
            crate::ai::compress::deflate_hints(&save_id, &rel, &path, size_bytes);
        let (sb_magic, head4, sb_ent, sb_hint, sb_cooldown) =
            crate::ai::compress::struct_bin_hint(&save_id, &rel, head, size_bytes);
        let zstd_level = crate::ai::compress::whole_file_zstd_level(
            crate::ai::compress::features::CompressAction::ZstdFast,
            size_bytes,
            false,
        );
        let budget = crate::ai::compress::memory_budget();
        let out = crate::delta::make_v3_standalone(
            &raw,
            &sha,
            zstd_level,
            budget.max_inflated,
            budget.max_window_log,
            budget.allow_sync_flush,
            hint_raw,
            hint_zlib,
            sb_hint,
            sb_cooldown,
        )?;
        let Some(v3) = out else {
            return Ok(None);
        };
        if v3.tried_struct_bin {
            crate::ai::compress::record_struct_bin_outcome(
                &save_id,
                &rel,
                sb_magic,
                head4,
                sb_ent,
                size_bytes,
                v3.struct_bin_won,
            );
        }
        if v3.blob.is_empty() {
            return Ok(None);
        }
        if v3.hint_raw.is_some() || v3.hint_zlib.is_some() {
            let ratio = v3.blob.len() as f32 / raw.len().max(1) as f32;
            crate::ai::compress::record_outcome(
                &save_id,
                &rel,
                magic_tag,
                ent_bucket,
                size_bytes,
                crate::ai::compress::features::CompressAction::UnwrapPreflate,
                crate::ai::compress::features::CompressAction::UnwrapPreflate,
                ratio,
                v3.hint_raw,
                v3.hint_zlib,
            );
        } else {
            crate::ai::report::file(&crate::ai::report::File {
                save_id: &save_id,
                rel: &rel,
                size_bytes,
                tried: "HOARD_V3",
                used: if v3.struct_bin_won.is_some() {
                    "STRUCT_BIN"
                } else {
                    "HOARD_V3"
                },
                ratio: v3.blob.len() as f32 / raw.len().max(1) as f32,
                magic_tag,
            });
        }
        Ok(Some(v3.blob))
    })
    .await;
    match res {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            tracing::warn!(
                path = %f.relative_path,
                error = %format!("{e:#}"),
                "hoard-v3 standalone encode failed, falling back"
            );
            None
        }
        Err(_) => None,
    }
}

fn offered_bases(candidates: &HashMap<&str, CandidateBase>) -> Vec<String> {
    let mut offered: Vec<String> = candidates.values().map(|c| c.sha.clone()).collect();
    offered.sort();
    offered.dedup();
    offered
}

/// The patch to upload for `f` against `base`, its encoding, and the standalone
/// size estimate used by the base-promotion guard. Verified bit-for-bit on the
/// single low-priority compression worker thread.
#[allow(clippy::too_many_arguments)]
async fn make_patch_for(
    save_id: &str,
    store: &crate::bases::BaseStore,
    base: &str,
    sk_hits: usize,
    f: &UploadFile,
    sha: &str,
    allow_v2: bool,
    allow_v3: bool,
    gate: &tokio::sync::Semaphore,
) -> Option<(Vec<u8>, &'static str, u64)> {
    let _permit = gate.acquire().await.ok()?;
    let (save_id, store, base, path, sha, rel, size_bytes) = (
        save_id.to_string(),
        store.clone(),
        base.to_string(),
        f.absolute_path.clone(),
        sha.to_string(),
        f.relative_path.clone(),
        f.size_bytes,
    );
    let made = crate::ai::compress::worker::run(
        move || -> Result<Option<(Vec<u8>, &'static str, u64)>> {
            use crate::ai::compress::features::CompressAction;
            use crate::ai::compress::memory::CompressionMemory;

            let Some(base_raw) = store.load(&base) else {
                return Ok(None);
            };
            let new = std::fs::read(&path)?;
            // Changed since it was hashed: the normal path catches that properly.
            if hex::encode(Sha256::digest(&new)) != sha {
                return Ok(None);
            }
            let plain = crate::delta::plain_estimate(&new);
            let ai_on = crate::ai::compress::is_enabled();
            let live = crate::ai::compress::is_game_active();
            let worthwhile = |patch_len: usize| -> bool {
                if ai_on {
                    if new.len() < 64 * 1024 {
                        patch_len + 256 < plain
                            && patch_len.saturating_mul(100) < plain.saturating_mul(80)
                    } else {
                        CompressionMemory::patch_worthwhile(
                            patch_len as u64,
                            plain as u64,
                            new.len() as u64,
                        )
                    }
                } else {
                    patch_len * 2 < plain
                }
            };
            let (magic_tag, ent_bucket, hint_raw, hint_zlib) = if ai_on {
                crate::ai::compress::deflate_hints(&save_id, &rel, &path, size_bytes)
            } else {
                (0, 1, None, None)
            };

            if allow_v3 && ai_on {
                let head = &new[..new.len().min(4096)];
                let (_, _, _, struct_hint, struct_cooldown) =
                    crate::ai::compress::struct_bin_hint(&save_id, &rel, head, size_bytes);
                let struct_hint = (!struct_cooldown).then_some(struct_hint).flatten();
                let budget = crate::ai::compress::memory_budget();
                let allow_sync_flush = !live && budget.allow_sync_flush;
                match crate::delta::make_v3_patch(
                    &base_raw,
                    &new,
                    &sha,
                    sk_hits,
                    !live,
                    allow_sync_flush,
                    budget.max_inflated,
                    budget.max_window_log,
                    hint_raw,
                    hint_zlib,
                    struct_hint,
                ) {
                    Ok(Some(res)) if worthwhile(res.blob.len()) => {
                        let ratio = res.blob.len() as f32 / new.len().max(1) as f32;
                        let act = if res.used_container {
                            CompressAction::UnwrapPreflate
                        } else {
                            CompressAction::DeltaRaw
                        };
                        crate::ai::compress::record_outcome(
                            &save_id,
                            &rel,
                            magic_tag,
                            ent_bucket,
                            size_bytes,
                            act,
                            act,
                            ratio,
                            res.hint_raw,
                            res.hint_zlib,
                        );
                        return Ok(Some((res.blob, crate::delta::V3_PATCH, plain as u64)));
                    }
                    Ok(_) => {
                        crate::ai::compress::record_outcome(
                            &save_id,
                            &rel,
                            magic_tag,
                            ent_bucket,
                            size_bytes,
                            CompressAction::DeltaRaw,
                            CompressAction::Raw,
                            1.0,
                            None,
                            None,
                        );
                        return Ok(None);
                    }
                    Err(e) => {
                        tracing::warn!(
                            path = %rel,
                            error = %format!("{e:#}"),
                            "v3 patch failed, falling back"
                        );
                    }
                }
            }

            let has_streams = hoard_deflate::has_embedded_streams(&new[..new.len().min(4096)]);
            if has_streams {
                if allow_v2 {
                    let opts = hoard_deflate::InflateOpts {
                        max_inflated: crate::ai::compress::max_inflated_bytes(),
                        allow_slow: !live,
                        preflate_chain_len: 4096,
                        hint_raw,
                        hint_zlib,
                    };
                    match crate::delta::make_inflated_v2(&base_raw, &new, &sha, opts) {
                        Ok(Some(res)) if worthwhile(res.blob.len()) => {
                            if ai_on {
                                let ratio = res.blob.len() as f32 / new.len().max(1) as f32;
                                crate::ai::compress::record_outcome(
                                    &save_id,
                                    &rel,
                                    magic_tag,
                                    ent_bucket,
                                    size_bytes,
                                    CompressAction::UnwrapPreflate,
                                    CompressAction::UnwrapPreflate,
                                    ratio,
                                    res.hint_raw,
                                    res.hint_zlib,
                                );
                            }
                            return Ok(Some((res.blob, crate::delta::INFLATED_V2, plain as u64)));
                        }
                        Ok(_) => {}
                        Err(e) => {
                            tracing::warn!(
                                path = %rel,
                                error = %format!("{e:#}"),
                                "inflated-v2 patch failed"
                            );
                        }
                    }
                } else {
                    match crate::delta::make_inflated(&base_raw, &new, &sha) {
                        Ok(Some(blob)) if worthwhile(blob.len()) => {
                            if ai_on {
                                let ratio = blob.len() as f32 / new.len().max(1) as f32;
                                crate::ai::compress::record_outcome(
                                    &save_id,
                                    &rel,
                                    magic_tag,
                                    ent_bucket,
                                    size_bytes,
                                    CompressAction::UnwrapPreflate,
                                    CompressAction::UnwrapPreflate,
                                    ratio,
                                    None,
                                    None,
                                );
                            }
                            return Ok(Some((blob, crate::delta::INFLATED, plain as u64)));
                        }
                        Ok(_) => {}
                        Err(e) => {
                            tracing::warn!(
                                path = %rel,
                                error = %format!("{e:#}"),
                                "inflated patch failed"
                            );
                        }
                    }
                }
            }

            let combined = base_raw.len().saturating_add(new.len());
            let p_level = if !ai_on || live || combined > (16 << 20) {
                3
            } else if combined > (4 << 20) {
                4
            } else {
                5
            };
            let mut patch = crate::delta::make_with_level(&base_raw, &new, p_level)?;
            if ai_on
                && !live
                && combined <= (16 << 20)
                && patch.len().saturating_mul(100) >= new.len().saturating_mul(10)
                && patch.len().saturating_mul(100) <= new.len().saturating_mul(96)
            {
                if let Ok(p9) = crate::delta::make_with_level(&base_raw, &new, 9) {
                    if p9.len() < patch.len() {
                        patch = p9;
                    }
                }
            }
            if !worthwhile(patch.len()) {
                if ai_on {
                    let attempted = if has_streams {
                        CompressAction::UnwrapPreflate
                    } else {
                        CompressAction::DeltaRaw
                    };
                    crate::ai::compress::record_outcome(
                        &save_id,
                        &rel,
                        magic_tag,
                        ent_bucket,
                        size_bytes,
                        attempted,
                        CompressAction::Raw,
                        1.0,
                        None,
                        None,
                    );
                }
                return Ok(None);
            }
            let len = new.len();
            drop(new);
            let rebuilt = crate::delta::apply(&base_raw, &patch, len)?;
            anyhow::ensure!(
                hex::encode(Sha256::digest(&rebuilt)) == sha,
                "the patch doesn't rebuild the file"
            );
            if ai_on {
                let ratio = patch.len() as f32 / len.max(1) as f32;
                crate::ai::compress::record_outcome(
                    &save_id,
                    &rel,
                    magic_tag,
                    ent_bucket,
                    size_bytes,
                    CompressAction::DeltaRaw,
                    CompressAction::DeltaRaw,
                    ratio,
                    None,
                    None,
                );
            }
            Ok(Some((patch, crate::delta::ENCODING, plain as u64)))
        },
    )
    .await;
    match made {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            tracing::warn!(
                path = %f.relative_path,
                error = %format!("{e:#}"),
                "patch failed, sending it whole"
            );
            None
        }
        Err(_) => None,
    }
}

/// The `Snapshot` describing an upload that had already landed: the version is the
/// server's rather than an invented one, and the count is the local content's,
/// which by definition is the same. The server is not asked: the whole point of
/// D.8.3 is saving the round trip, and all the caller needs is which version we
/// are now synced to.
fn landed_snapshot(
    save_id: &str,
    head: &ServerHead,
    file_count: usize,
    total_bytes: u64,
) -> Snapshot {
    Snapshot {
        id: String::new(),
        save_id: SaveId::parse(save_id).ok(),
        version_num: head.version_num,
        parent_version: None,
        device_name: crate::logship::device_name(),
        notes: None,
        file_count: file_count as i64,
        total_size_bytes: total_bytes as i64,
        is_pinned: false,
        pin_order: None,
        name: None,
        keeper: false,
        created_at: OffsetDateTime::now_utc(),
        deleted_at: None,
        insight: None,
    }
}

/// SHA-256 of a file's bytes, read in fixed-size chunks.
///
/// Shared with the restore side: the same whole-file digest that keys the upload's
/// dedup against the server's blobs keys the download's dedup against the local
/// disk (ADR 0021 D.13). There is no per-file hash *cache* to reuse, since
/// `state.json`'s `set_hash` is a signature over the whole set (paths, sizes and
/// mtimes, plus a content hash of the concatenation) rather than per-file digests,
/// so both sides hash on demand.
pub(crate) async fn hash_file(path: &Path) -> Result<String> {
    Ok(hash_and_len(path).await?.0)
}

/// [`hash_file`], with how many bytes went into it.
pub(crate) async fn hash_and_len(path: &Path) -> Result<(String, u64)> {
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("hashing {}", path.display()))?;
    let mut h = Sha256::new();
    let mut len = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .await
            .with_context(|| format!("reading {}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        len += n as u64;
    }
    Ok((hex::encode(h.finalize()), len))
}

/// Wrap a file as a streaming reqwest body for the presigned PUT.
/// What really went out over the socket on a PUT.
#[derive(Default)]
pub(crate) struct Sent {
    digest: Sha256,
    len: u64,
    /// [`verified_stream`] cut the upload short because the bytes didn't match.
    refused: bool,
}

impl Sent {
    fn sha256(&self) -> String {
        hex::encode(self.digest.clone().finalize())
    }
}

/// The file as a stream that hashes what is *sent*, rather than trusting what was
/// read earlier, and won't let a wrong upload finish.
///
/// The hash and the PUT are two separate reads of the same file, and between them
/// the game may have rotated the save (`save` to `save.bak`, with a new `save` in
/// its place: the ordinary autosave pattern). When that happens, the NEW bytes go
/// into the bucket under the OLD sha: a blob whose content is not what its name
/// promises. Restoring it hands back a different save, or junk, and nothing along
/// the way complains. It is the only silent corruption we have found (aug-2026,
/// about 1.7% of the population at risk).
///
/// A cloud PUT goes straight to the bucket, which keeps whatever arrives under
/// the sha it was given, so checking after the PUT is too late: the bytes are
/// already there. With a conditional link they would also stay there, and the
/// next attempt would be told the blob is already stored. So the last chunk is
/// held back until the whole file has been hashed. If the sha or the length is
/// not what was declared, the stream fails instead of ending, the request stops
/// short of its `content-length`, and the bucket stores nothing.
fn verified_stream(
    file: tokio::fs::File,
    declared_sha: &str,
    declared_len: u64,
) -> (
    impl futures::Stream<Item = std::io::Result<bytes::Bytes>>,
    std::sync::Arc<std::sync::Mutex<Sent>>,
) {
    struct Verifying {
        inner: tokio_util::io::ReaderStream<tokio::fs::File>,
        held: Option<bytes::Bytes>,
        done: bool,
        sent: std::sync::Arc<std::sync::Mutex<Sent>>,
        sha: String,
        len: u64,
    }
    fn refuse(sent: &std::sync::Mutex<Sent>) -> std::io::Error {
        if let Ok(mut s) = sent.lock() {
            s.refused = true;
        }
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the file changed while it was being uploaded",
        )
    }

    let sent = std::sync::Arc::new(std::sync::Mutex::new(Sent::default()));
    let start = Verifying {
        inner: tokio_util::io::ReaderStream::new(file),
        held: None,
        done: false,
        sent: sent.clone(),
        sha: declared_sha.to_string(),
        len: declared_len,
    };
    let stream = stream::unfold(start, |mut st| async move {
        if st.done {
            return None;
        }
        loop {
            match st.inner.next().await {
                Some(Ok(chunk)) => {
                    let over = match st.sent.lock() {
                        Ok(mut s) => {
                            s.digest.update(&chunk);
                            s.len += chunk.len() as u64;
                            s.len > st.len
                        }
                        Err(_) => true,
                    };
                    if over {
                        st.done = true;
                        return Some((Err(refuse(&st.sent)), st));
                    }
                    if let Some(prev) = st.held.replace(chunk) {
                        return Some((Ok(prev), st));
                    }
                }
                Some(Err(e)) => {
                    st.done = true;
                    return Some((Err(e), st));
                }
                None => {
                    st.done = true;
                    let intact = st
                        .sent
                        .lock()
                        .map(|s| s.len == st.len && s.sha256() == st.sha)
                        .unwrap_or(false);
                    if !intact {
                        return Some((Err(refuse(&st.sent)), st));
                    }
                    let last = st.held.take()?;
                    return Some((Ok(last), st));
                }
            }
        }
    });
    (stream, sent)
}

/// Is compressing uploads switched on at all?
///
/// `HOARD_UPLOAD_COMPRESS=0` turns it off. It exists so `hoard-pruebas` can
/// measure the same upload both ways in one run, and it doubles as the way out
/// if compressing on the client ever turns out to be the wrong trade on some
/// machine: no release needed, no server change.
fn upload_compression_enabled() -> bool {
    std::env::var("HOARD_UPLOAD_COMPRESS")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

/// What [`prepare_compressed`] made of one blob.
enum Staged {
    /// The compressed copy and how many bytes it holds.
    Zstd(PathBuf, u64),
    /// Not worth it: send raw and tell the server, so its sweep skips it.
    Raw,
    /// Nothing decided (an error, or the file changed under us): send raw.
    Unknown,
}

/// Compress one blob into `dir` if it is worth it.
///
/// Anything but [`Staged::Zstd`] means send the file as it is, and that is the
/// answer for every case that goes wrong as well as every case that does not
/// pay. Compression saves the user bandwidth; it must never be the reason a
/// backup does not happen.
async fn prepare_compressed(save_id: &str, dir: &Path, sha: &str, f: &UploadFile) -> Staged {
    if !crate::ai::compress::is_enabled() {
        if !worth_compressing(&f.relative_path, f.size_bytes) {
            return Staged::Raw;
        }
        if !sample_compresses(&f.absolute_path, f.size_bytes).await {
            return Staged::Raw;
        }
        let dest = dir.join(format!("{sha}.{}.zst", uuid::Uuid::new_v4().simple()));
        let (src, dest_w) = (f.absolute_path.clone(), dest.clone());
        let res = crate::ai::compress::worker::run(move || {
            compress_for_upload_sync(
                &src,
                &dest_w,
                3,
                false,
                0,
                hoard_deflate::v3::DEFAULT_MAX_WINDOW_LOG,
            )
        })
        .await;
        return match res {
            Ok(Ok((raw_sha, raw_len, stored))) => {
                let pays = stored.saturating_add(stored / 20) < raw_len;
                let intact = raw_sha == sha && raw_len == f.size_bytes;
                if pays && intact {
                    return Staged::Zstd(dest, stored);
                }
                let _ = tokio::fs::remove_file(&dest).await;
                if intact {
                    Staged::Raw
                } else {
                    Staged::Unknown
                }
            }
            Ok(Err(e)) => {
                tracing::warn!(
                    path = %f.relative_path,
                    error = %format!("{e:#}"),
                    "compressing for upload failed, sending it raw"
                );
                let _ = tokio::fs::remove_file(&dest).await;
                Staged::Unknown
            }
            Err(_) => {
                let _ = tokio::fs::remove_file(&dest).await;
                Staged::Unknown
            }
        };
    }

    let save_id_w = save_id.to_string();
    let rel_w = f.relative_path.clone();
    let src_w = f.absolute_path.clone();
    let size_bytes = f.size_bytes;
    let dest = dir.join(format!("{sha}.{}.zst", uuid::Uuid::new_v4().simple()));
    let dest_w = dest.clone();
    let sha_w = sha.to_string();

    enum WorkerOutcome {
        Zstd(u64),
        Raw,
        Unknown(Option<anyhow::Error>),
    }

    let res = crate::ai::compress::worker::run(move || {
        use crate::ai::compress::features::CompressAction;

        let decision =
            crate::ai::compress::decide_whole_file(&save_id_w, &rel_w, &src_w, size_bytes);
        if decision.action.zstd_level().is_none() {
            crate::ai::compress::record_outcome(
                &save_id_w,
                &rel_w,
                decision.magic_tag,
                decision.ent_bucket,
                size_bytes,
                CompressAction::Raw,
                CompressAction::Raw,
                1.0,
                None,
                None,
            );
            return WorkerOutcome::Raw;
        }
        let live = crate::ai::compress::is_game_active();
        let level = crate::ai::compress::whole_file_zstd_level(decision.action, size_bytes, live);
        let allow_ldm = !live && size_bytes >= 512 * 1024;
        let max_wlog = crate::ai::compress::memory_budget().max_window_log;

        match compress_for_upload_sync(&src_w, &dest_w, level, allow_ldm, size_bytes, max_wlog) {
            Ok((raw_sha, raw_len, stored)) => {
                let pays = crate::ai::compress::zstd_worth_keeping(stored, raw_len);
                let intact = raw_sha == sha_w && raw_len == size_bytes;
                let ratio = stored as f32 / raw_len.max(1) as f32;
                if pays && intact {
                    crate::ai::compress::record_outcome(
                        &save_id_w,
                        &rel_w,
                        decision.magic_tag,
                        decision.ent_bucket,
                        size_bytes,
                        decision.action,
                        decision.action,
                        ratio,
                        None,
                        None,
                    );
                    WorkerOutcome::Zstd(stored)
                } else {
                    let _ = std::fs::remove_file(&dest_w);
                    if intact {
                        crate::ai::compress::record_outcome(
                            &save_id_w,
                            &rel_w,
                            decision.magic_tag,
                            decision.ent_bucket,
                            size_bytes,
                            decision.action,
                            CompressAction::Raw,
                            ratio,
                            None,
                            None,
                        );
                        WorkerOutcome::Raw
                    } else {
                        WorkerOutcome::Unknown(None)
                    }
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&dest_w);
                WorkerOutcome::Unknown(Some(e))
            }
        }
    })
    .await;

    match res {
        Ok(WorkerOutcome::Zstd(stored)) => Staged::Zstd(dest, stored),
        Ok(WorkerOutcome::Raw) => Staged::Raw,
        Ok(WorkerOutcome::Unknown(Some(e))) => {
            tracing::warn!(
                path = %f.relative_path,
                error = %format!("{e:#}"),
                "compressing for upload failed, sending it raw"
            );
            Staged::Unknown
        }
        Ok(WorkerOutcome::Unknown(None)) | Err(_) => {
            let _ = tokio::fs::remove_file(&dest).await;
            Staged::Unknown
        }
    }
}

/// Synchronous zstd compression run inside the single low-priority worker
/// thread, hashing raw bytes on the fly.
fn compress_for_upload_sync(
    src: &Path,
    dest: &Path,
    level: i32,
    allow_ldm: bool,
    size_hint: u64,
    max_window_log: u32,
) -> Result<(String, u64, u64)> {
    use std::io::{Read, Write};

    let mut input =
        std::fs::File::open(src).with_context(|| format!("opening {}", src.display()))?;
    let out =
        std::fs::File::create(dest).with_context(|| format!("creating {}", dest.display()))?;
    let mut encoder = zstd::stream::write::Encoder::new(out, level)
        .with_context(|| format!("initializing zstd encoder for {}", dest.display()))?;
    if allow_ldm && size_hint >= 512 * 1024 {
        let _ = encoder.long_distance_matching(true);
        let wcap = max_window_log.clamp(10, 27);
        let wlog =
            (u64::BITS - size_hint.max(1 << 10).saturating_sub(1).leading_zeros()).clamp(10, wcap);
        let _ = encoder.window_log(wlog);
    }
    let mut digest = Sha256::new();
    let mut raw_len: u64 = 0;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = input
            .read(&mut buf)
            .with_context(|| format!("reading {}", src.display()))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
        raw_len += n as u64;
        encoder
            .write_all(&buf[..n])
            .with_context(|| format!("compressing into {}", dest.display()))?;
    }
    encoder
        .finish()
        .with_context(|| format!("finishing {}", dest.display()))?;
    let stored = std::fs::metadata(dest)
        .with_context(|| format!("sizing {}", dest.display()))?
        .len();
    Ok((hex::encode(digest.finalize()), raw_len, stored))
}

/// Scratch directory for blobs being compressed on their way out.
///
/// Under the cache directory rather than the system temp on purpose: `/tmp` is
/// a tmpfs on most Linux installs, so staging a compressed save there would
/// spend RAM to save bandwidth. On a handheld that is exactly backwards.
///
/// Anything left behind by a crash is swept on the way in: the files are named
/// by sha and are worthless once their upload is over, so an old one is only
/// ever waste. An hour is long enough that a live upload is never touched.
async fn upload_staging_dir() -> Result<PathBuf> {
    let dir = crate::config::CliConfig::cache_dir()?.join("upload-tmp");
    tokio::fs::create_dir_all(&dir)
        .await
        .with_context(|| format!("creating {}", dir.display()))?;

    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        let cutoff = SystemTime::now() - Duration::from_secs(3600);
        while let Ok(Some(entry)) = entries.next_entry().await {
            let stale = match entry.metadata().await.and_then(|m| m.modified()) {
                Ok(modified) => modified < cutoff,
                Err(_) => false,
            };
            if stale {
                let _ = tokio::fs::remove_file(entry.path()).await;
            }
        }
    }
    Ok(dir)
}

/// Compress `src` into `dest`, hashing the *raw* bytes on the way through.
///
/// Returns the raw sha, the raw length and the length that landed in `dest`.
/// The sha of a blob is always the digest of its raw content, so it has to be
/// taken here, before the encoder, and never off the bytes that travel.
///
/// Level 3 rather than the 9 the server's sweep uses: this runs on the player's
/// machine while they are playing, and the ratio between the two is worth a few
/// percent of storage against several times the CPU. The number is a knob, and
/// `hoard-pruebas` is where it gets argued with measurements rather than taste.
/// Does a taste of this file compress enough to be worth compressing all of it?
///
/// Measured on a real 463 MiB Factorio save: 1.050 of its 1.100 files paid a
/// full pass over their bytes and gave nothing back, because the `level.dat*`
/// files are already dense and nothing in their name says so. That was 366 MiB
/// read and 389 MiB written to the scratch directory to save 38 MiB.
///
/// A sample answers the same question for a fixed 128 KiB. Save files are
/// homogeneous enough that the head predicts the rest: a format that packs its
/// own data does it from the first byte. The threshold is deliberately looser
/// than the one the caller applies to the finished file, so a file that only
/// just misses on its sample still gets the full attempt.
///
/// Files at or below the sample size are not sampled at all: compressing them
/// twice to save compressing them once is not a saving.
async fn sample_compresses(path: &Path, size_bytes: u64) -> bool {
    const SAMPLE: usize = 128 * 1024;
    if size_bytes <= SAMPLE as u64 {
        return true;
    }

    let Ok(mut file) = tokio::fs::File::open(path).await else {
        // Unreadable here means unreadable in a moment, when the real attempt
        // reports it properly. Do not swallow the error into a skip.
        return true;
    };
    let mut head = vec![0u8; SAMPLE];
    let mut filled = 0usize;
    while filled < SAMPLE {
        match tokio::io::AsyncReadExt::read(&mut file, &mut head[filled..]).await {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return true,
        }
    }
    head.truncate(filled);
    if head.is_empty() {
        return true;
    }

    let mut encoder =
        async_compression::tokio::write::ZstdEncoder::with_quality(Vec::new(), Level::Precise(3));
    use tokio::io::AsyncWriteExt;
    if encoder.write_all(&head).await.is_err() || encoder.shutdown().await.is_err() {
        return true;
    }
    let squashed = encoder.into_inner().len() as u64;
    let raw = head.len() as u64;
    // Three percent on the sample against five on the whole file: the gap is
    // the margin for a file whose head is denser than its body.
    squashed.saturating_add(squashed / 33) < raw
}

#[doc(hidden)]
pub async fn sample_compresses_for_bench(path: &Path, size_bytes: u64) -> bool {
    sample_compresses(path, size_bytes).await
}

#[doc(hidden)]
pub async fn compress_for_upload(src: &Path, dest: &Path) -> Result<(String, u64, u64)> {
    use tokio::io::AsyncWriteExt;

    let mut input = tokio::fs::File::open(src)
        .await
        .with_context(|| format!("opening {}", src.display()))?;
    let out = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("creating {}", dest.display()))?;
    let mut encoder =
        async_compression::tokio::write::ZstdEncoder::with_quality(out, Level::Precise(3));

    let mut digest = Sha256::new();
    let mut raw_len: u64 = 0;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = tokio::io::AsyncReadExt::read(&mut input, &mut buf)
            .await
            .with_context(|| format!("reading {}", src.display()))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
        raw_len += n as u64;
        encoder
            .write_all(&buf[..n])
            .await
            .with_context(|| format!("compressing into {}", dest.display()))?;
    }
    encoder
        .shutdown()
        .await
        .with_context(|| format!("finishing {}", dest.display()))?;

    let stored = tokio::fs::metadata(dest)
        .await
        .with_context(|| format!("sizing {}", dest.display()))?
        .len();
    Ok((hex::encode(digest.finalize()), raw_len, stored))
}

/// Is compressing this blob worth the CPU, the temporary file and the risk of
/// getting nothing back?
///
/// Two gates, both cheap. Small files pay a per-file cost (a temp file, a read,
/// a write) against a saving that cannot be large in absolute terms, and the
/// already-compressed formats a save folder is full of (screenshots, packed
/// archives, audio) give back nothing at all for a full pass over their bytes.
/// Whatever slips through both is still checked against the real ratio after
/// the fact, so these only exist to avoid the wasted work, never to be right.
#[doc(hidden)]
pub fn worth_compressing(relative_path: &str, size_bytes: u64) -> bool {
    const FLOOR: u64 = 16 * 1024;
    if size_bytes < FLOOR {
        return false;
    }
    let ext = relative_path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(
        ext.as_str(),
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

/// Is what went out what was declared? Pure, so it can be tested without a network.
///
/// Size alone is not enough: a rotation can leave a file of the same length. The
/// sha decides; the size is checked as well because a mismatch there also means the
/// PUT's `content-length` lied.
fn verify_sent(
    relative_path: &str,
    declared_sha: &str,
    declared_len: u64,
    sent: &Sent,
) -> Result<()> {
    let actual = sent.sha256();
    if actual == declared_sha && sent.len == declared_len {
        return Ok(());
    }
    Err(FileChanged {
        relative_path: relative_path.to_string(),
        detail: format!(
            "declared {declared_sha} / {declared_len} B, sent {actual} / {} B",
            sent.len
        ),
    }
    .into())
}

/// Skip-aware wrapper around [`upload_directory`] (ADR 0019).
///
/// Two-tier check against the persisted composite `prev_signature`:
/// 1. Cheap `(path, size, mtime)` signature matches → [`BackupResult::Skipped`],
///    no file read, no network.
/// 2. Cheap drifted (usually just an mtime bump from a game/daemon rewriting
///    saves on a timer) → read bytes once; if the content hash matches the
///    stored one → [`BackupResult::Unchanged`] carrying the refreshed composite
///    so the next cycle hits the fast path again instead of re-hashing.
/// 3. Bytes actually moved → upload and return [`BackupResult::Uploaded`].
///
/// **Both gates are skipped for a deliberate copy** ([`VersionOrigin::is_deliberate`]:
/// the user's own "back up now" and the safety net taken before a restore
/// overwrites the folder). A copy the user
/// asked for is a marker they placed ("right here, before the boss") and
/// whether the bytes happen to match the last autosave is beside the point. It
/// used to fall through the same gate as a watcher no-op, so pressing the button
/// with nothing changed did nothing at all: no version, no message, just an INFO
/// line in a log file the user never opens (ago-2026). The rest of the design
/// already assumes a deliberate copy is worth keeping on its own terms: manual
/// versions have their own budget precisely so an autosave burst can't evict
/// them.
///
/// It cannot loop: the gates exist to stop the watcher re-cutting identical
/// snapshots on a timer, and this path only runs when a person presses a button.
/// It costs no transfer either, since the content is addressed, so the blobs are
/// already there and the commit only adds a version row.
///
/// The signature persisted by the caller is `"<cheap>:<content>"`.
#[allow(clippy::too_many_arguments)]
pub async fn upload_directory_checked<F, G>(
    client: &ApiClient,
    save_id: &str,
    game_slug: &str,
    label: &str,
    source: &Path,
    prev_signature: Option<&str>,
    base_version: Option<i64>,
    head: Option<&ServerHead>,
    origin: VersionOrigin,
    busy: BusyFiles,
    progress: F,
    on_upload_start: G,
) -> Result<BackupResult>
where
    F: Fn(u64, u64) + Send + Sync,
    G: FnOnce(),
{
    // Before the disk is touched: an impossible root is not walked. Walking a whole
    // Proton prefix to discover it should not be uploaded costs exactly what we are
    // trying to avoid.
    if let Some(reason) = crate::junkdirs::dangerous_sync_root(&crate::filegroup::folder_of(source))
    {
        return Err(UnsafeSource {
            path: source.to_path_buf(),
            reason,
        }
        .into());
    }
    let canonical = crate::filegroup::canonicalize(source)
        .with_context(|| format!("source path does not exist: {}", source.display()))?;
    let folder = crate::filegroup::folder_of(&canonical);
    if !folder.is_dir() && !folder.is_file() {
        bail!("source must be a folder or a file: {}", canonical.display());
    }
    // And again over the resolved path: an innocent symlink can point at the whole
    // profile, and what gets walked is the destination.
    if let Some(reason) = crate::junkdirs::dangerous_sync_root(&folder) {
        return Err(UnsafeSource {
            path: canonical,
            reason,
        }
        .into());
    }
    let filter = SourceFilter::for_slug(game_slug);
    learn_newest(client, save_id, &canonical, &filter).await?;
    let files = walk_source(&canonical, &filter)?;
    if files.is_empty() {
        return Err(EmptySource { path: canonical }.into());
    }
    let (prev_cheap, prev_content) = split_signature(prev_signature);
    let cheap = compute_set_signature(&files);
    // `is_deliberate` rather than `== Manual`: the safety net taken before a
    // restore counts too, and skipping it there is worse, since it is the copy that
    // lets a wrong restore be undone.
    let deliberate = origin.is_deliberate();
    if !deliberate && prev_cheap == Some(cheap.as_str()) {
        // Fast path: the cheap (path, size, mtime) signature is unchanged, so
        // the bytes can't have moved either, so skip without reading any file.
        return Ok(BackupResult::Skipped);
    }
    // The cheap signature drifted. That's often just an mtime bump (a game or
    // background daemon rewriting save files on a timer), so confirm whether
    // the actual bytes changed before cutting a snapshot.
    let cache = std::sync::Mutex::new(crate::hashcache::HashCache::open(&canonical));
    let legacy = prev_content.is_some_and(|c| !c.starts_with(CONTENT_SIG_V2));
    let (mut content, legacy_content, mut sig_had_unreadable) =
        compute_content_signature(&files, &[], &cache, legacy).await;
    if let Ok(mut c) = cache.lock() {
        let seen: std::collections::HashSet<&str> =
            files.iter().map(|f| f.relative_path.as_str()).collect();
        c.retain(|k| seen.contains(k));
        c.save();
    }
    let unchanged = prev_content.is_some()
        && (prev_content == Some(content.as_str()) || prev_content == legacy_content.as_deref());
    if !deliberate && unchanged {
        let cheap_out = if sig_had_unreadable {
            PARTIAL_CHEAP_SIG
        } else {
            cheap.as_str()
        };
        return Ok(BackupResult::Unchanged {
            signature: join_signature(cheap_out, &content),
        });
    }
    // The bytes genuinely moved: we're about to push a real snapshot. Signal
    // it now (after every skip/unchanged check) so callers only surface a
    // "uploading…" notice when something actually uploads.
    on_upload_start();
    let mut steady = Steady::new(files);
    let outcome = loop {
        let tried = upload_directory_with(
            client,
            save_id,
            game_slug,
            label,
            &canonical,
            steady.files.clone(),
            base_version,
            head,
            origin,
            &progress,
            &cache,
        )
        .await;
        match &tried {
            Err(e) if steady.settle(e, busy, &cache).await => {}
            _ => break tried,
        }
        // What goes up now is not what was signed above, and the signature has to
        // describe the version: signing the earlier bytes would call the save
        // unchanged the day the file went back to them.
        (content, _, sig_had_unreadable) =
            compute_content_signature(&steady.files, &steady.left_out, &cache, false).await;
        if !deliberate && prev_content == Some(content.as_str()) {
            // Only the file left out has moved since the last version, and there
            // is no use in one version after another without it.
            return Ok(BackupResult::Unchanged {
                signature: join_signature(
                    &steady.cheap_signature(sig_had_unreadable || !steady.left_out.is_empty()),
                    &content,
                ),
            });
        }
    };
    if let Ok(c) = cache.lock() {
        c.save();
    }
    let mut outcome = outcome?;
    outcome.unreadable.append(&mut steady.left_out);
    let cheap_out = steady.cheap_signature(sig_had_unreadable || !outcome.unreadable.is_empty());
    let signature = join_signature(&cheap_out, &content);
    // The content was already up there (D.8.3): there was no upload, but there is a
    // version we are now synced to. It is kept apart from `Uploaded` because the
    // caller must NOT count it as a committing backup: moving the min-interval
    // anchor with something that was not uploaded is the R.E.P.O. regression.
    if outcome.landed {
        return Ok(BackupResult::AlreadyLanded {
            version_num: outcome.snapshot.version_num,
            signature,
        });
    }
    Ok(BackupResult::Uploaded { outcome, signature })
}

/// Persist (or refresh) the `(save_id → local_path)` mapping in `state.json`.
///
/// If `remember` is true, fetch the save's metadata from the server and write
/// a fresh entry. If false but an entry already exists, just bump the
/// `last_backup_at` and `last_version_num` fields.
pub async fn remember_save(
    client: &ApiClient,
    state: &mut CliState,
    save_id: &str,
    local_path: &Path,
    last_version_num: i64,
    remember: bool,
) -> Result<()> {
    if remember {
        let save = client.get_save(save_id).await?;
        // Preserve any user-set pause flag if the entry already existed:
        // re-fetching from the server shouldn't silently un-pause it.
        let was_paused = state.saves.get(save_id).map(|s| s.paused).unwrap_or(false);
        let left_to_steam = state.saves.get(save_id).is_some_and(|s| s.left_to_steam);
        // Preserve the skip-by-hash signature across a metadata refresh too,
        // so re-remembering a save doesn't force a redundant next upload.
        let prev_hash = state.saves.get(save_id).and_then(|s| s.set_hash.clone());
        let prev_preset = state.saves.get(save_id).and_then(|s| s.preset.clone());
        let prev_processes = state
            .saves
            .get(save_id)
            .map(|s| s.processes.clone())
            .unwrap_or_default();
        let prev_shared = state.saves.get(save_id).is_some_and(|s| s.shared_processes);
        // Same as the pause flag and the preset: a metadata refresh cannot undo
        // a user setting. This one decides whether their config gets written on
        // restore, so losing it here would be losing it silently.
        let prev_allow_device_local = state.saves.get(save_id).and_then(|s| s.allow_device_local);
        let prev_backup_on_close = state.saves.get(save_id).and_then(|s| s.backup_on_close);
        state.saves.insert(
            save_id.to_string(),
            SaveState {
                local_path: local_path.to_path_buf(),
                game_slug: save.game_slug.into_inner(),
                label: save.label,
                last_backup_at: Some(OffsetDateTime::now_utc()),
                last_version_num: Some(last_version_num),
                paused: was_paused,
                left_to_steam,
                preset: prev_preset,
                set_hash: prev_hash,
                processes: prev_processes,
                shared_processes: prev_shared,
                allow_device_local: prev_allow_device_local,
                backup_on_close: prev_backup_on_close,
            },
        );
    } else if let Some(existing) = state.saves.get(save_id).cloned() {
        state.saves.insert(
            save_id.to_string(),
            SaveState {
                last_backup_at: Some(OffsetDateTime::now_utc()),
                last_version_num: Some(last_version_num),
                ..existing
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod trim_tests {
    use super::*;

    fn f(path: &str, size: u64, secs: u64) -> UploadFile {
        UploadFile {
            relative_path: path.to_string(),
            absolute_path: PathBuf::from(path),
            size_bytes: size,
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
        }
    }

    /// The trim keeps the newest, not the first ones it sees.
    #[test]
    fn keeps_the_newest_files_that_fit() {
        let files = [f("old", 60, 100), f("new", 30, 300), f("mid", 30, 200)];
        let mut working: Vec<&UploadFile> = files.iter().collect();
        working.sort_by_key(|f| std::cmp::Reverse(f.modified));

        let info = trim_to_cap(&mut working, 60, "free").expect("something fits");

        let kept: Vec<&str> = working.iter().map(|f| f.relative_path.as_str()).collect();
        assert_eq!(kept, ["new", "mid"]);
        assert_eq!(info.kept_bytes, 60);
        assert_eq!(info.omitted_files, 1);
        assert_eq!(info.omitted_bytes, 60);
        assert_eq!(info.limit_bytes, 60);
    }

    /// Not even the newest fits: there is no trim, and the caller has to treat it
    /// as a terminal "too large" rather than uploading an empty copy.
    #[test]
    fn refuses_when_even_the_newest_file_is_over_the_cap() {
        let files = [f("huge", 500, 300)];
        let mut working: Vec<&UploadFile> = files.iter().collect();
        assert!(trim_to_cap(&mut working, 100, "free").is_none());
        // And it does not touch the set: nothing has been decided yet.
        assert_eq!(working.len(), 1);
    }

    /// Everything fits: it is kept whole and the report says nothing was omitted.
    #[test]
    fn keeps_everything_when_it_all_fits() {
        let files = [f("a", 10, 100), f("b", 10, 200)];
        let mut working: Vec<&UploadFile> = files.iter().collect();
        let info = trim_to_cap(&mut working, 1000, "pro").expect("all fits");
        assert_eq!(working.len(), 2);
        assert_eq!(info.omitted_files, 0);
        assert_eq!(info.omitted_bytes, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rels(files: &[UploadFile]) -> Vec<String> {
        files.iter().map(|f| f.relative_path.clone()).collect()
    }

    #[test]
    fn an_install_keeps_only_its_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for (rel, body) in [
            ("Galak-Z.x86_64", "x"),
            ("Galak-Z_Data/Managed/Assembly-CSharp.dll", "x"),
            (
                "Galak-Z_Data/StreamingAssets/Bundles/RequiredPrefabs.unity3d",
                "x",
            ),
            ("SaveData.dat", "progress"),
            ("launcher.cfg", "x"),
            ("profile.bank", "x"),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        // Everything but the game itself.
        let without = SourceFilter {
            narrow_non_saves: true,
            ..SourceFilter::default()
        };
        assert_eq!(
            rels(&walk_source(root, &without).unwrap()),
            ["SaveData.dat", "launcher.cfg"]
        );
        // What the catalogue names goes up even when it looks like the game.
        let with_pattern = SourceFilter {
            install_saves: vec!["profile.bank".into()],
            narrow_non_saves: true,
            ..SourceFilter::default()
        };
        assert_eq!(
            rels(&walk_source(root, &with_pattern).unwrap()),
            ["SaveData.dat", "launcher.cfg", "profile.bank"]
        );
        // Indexing walks leave the folder whole.
        assert_eq!(
            walk_source(root, &SourceFilter::default()).unwrap().len(),
            6
        );
    }

    #[test]
    fn a_wine_prefix_keeps_the_users_data_not_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for rel in [
            "system.reg",
            "drive_c/windows/system32/d3d9.dll",
            "drive_c/windows/win.ini",
            "drive_c/users/steamuser/Saved Games/Hell Is Us/slot0.sav",
            "drive_c/users/steamuser/AppData/Local/Game/Content/Saves/slot1.sav",
            "drive_c/Program Files/Old Game/oldgame.exe",
            "drive_c/Program Files/Old Game/SAVE/slot1.sav",
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        std::fs::create_dir_all(root.join("dosdevices")).unwrap();
        let files = walk_source(
            root,
            &SourceFilter {
                narrow_non_saves: true,
                ..SourceFilter::default()
            },
        )
        .unwrap();
        assert_eq!(
            rels(&files),
            [
                "drive_c/Program Files/Old Game/SAVE/slot1.sav",
                "drive_c/users/steamuser/AppData/Local/Game/Content/Saves/slot1.sav",
                "drive_c/users/steamuser/Saved Games/Hell Is Us/slot0.sav",
                "system.reg"
            ]
        );
    }

    fn uf(rel: &str, size: u64, mtime_secs: u64) -> UploadFile {
        UploadFile {
            relative_path: rel.to_string(),
            absolute_path: PathBuf::from("/x").join(rel),
            size_bytes: size,
            modified: Some(UNIX_EPOCH + std::time::Duration::from_secs(mtime_secs)),
        }
    }

    /// The heart of the issue #17 fix: a server that answers and closes without
    /// draining the body must be recognised as pacing.
    ///
    /// Assuming the `io::Error` survives the `reqwest` → `hyper` → `anyhow`
    /// trip is not good enough, so the real failure is manufactured here: a
    /// listener that accepts, reads a little and aborts with RST while the
    /// client is still writing a large body. Exactly what the per-IP limiter
    /// does when it turns a PUT away.
    #[tokio::test]
    async fn a_reset_while_writing_the_body_reads_as_pacing() {
        use tokio::io::AsyncReadExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            // Just enough for the client to have started writing the body.
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            // Closed with the body half-arrived. The client keeps writing,
            // those bytes land on a closed socket and the server's stack
            // answers RST: exactly what a client sees when its PUT is turned
            // away undrained.
            drop(sock);
        });

        // Large, lazy body: it has to still be writing when the RST lands, or
        // the failure would be reading the response rather than writing.
        let body = reqwest::Body::wrap_stream(stream::iter(
            (0..4096).map(|_| Ok::<_, std::io::Error>(vec![0u8; 16 * 1024])),
        ));
        let sent = reqwest::Client::new()
            .put(format!("http://{addr}/v1/cas/blobs/x/y"))
            .body(body)
            .send()
            .await;

        let err = anyhow::Error::from(sent.expect_err("the server aborts the connection"))
            .context("uploading promo/sandbox/junkyard.jpg");

        assert!(
            is_body_write_reset(&err),
            "an aborted body write must be recognised; got: {err:#}"
        );
        assert_eq!(
            paced_wait_hint(&err),
            Some(0),
            "and must be treated as pacing without a hint"
        );
    }

    /// The other half: an error that is not a socket teardown still aborts the
    /// batch. Without this the pacer would swallow any failure and retry a blob
    /// that is never going to upload six times over.
    #[test]
    fn an_unrelated_error_is_not_pacing() {
        let err = anyhow::anyhow!("opening /x/save.dat: no such file or directory");
        assert!(!is_body_write_reset(&err));
        assert_eq!(paced_wait_hint(&err), None);
    }

    /// Everything a stream let out, and whether it ended in an error.
    async fn drain(
        stream: impl futures::Stream<Item = std::io::Result<bytes::Bytes>>,
    ) -> (u64, bool) {
        let mut out = 0u64;
        let mut failed = false;
        futures::pin_mut!(stream);
        while let Some(item) = stream.next().await {
            match item {
                Ok(chunk) => out += chunk.len() as u64,
                Err(_) => failed = true,
            }
        }
        (out, failed)
    }

    #[tokio::test]
    async fn a_verified_stream_sends_an_intact_file_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("save.dat");
        let bytes: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let sha = hash_file(&path).await.unwrap();

        let file = tokio::fs::File::open(&path).await.unwrap();
        let (stream, sent) = verified_stream(file, &sha, bytes.len() as u64);
        let (out, failed) = drain(stream).await;
        assert!(!failed);
        assert_eq!(out, bytes.len() as u64);
        let sent = sent.lock().unwrap();
        assert!(!sent.refused);
        assert!(verify_sent("save.dat", &sha, out, &sent).is_ok());
    }

    /// The rotation: the old save's sha is declared and the new one's bytes are
    /// what is there now, of the same length. The bucket must never see the last
    /// byte, or it would keep the new save under the old sha.
    #[tokio::test]
    async fn a_verified_stream_never_finishes_a_rotated_file() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old.dat");
        let new_file = tmp.path().join("new.dat");
        let a: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
        let mut b = a.clone();
        b[39_999] ^= 1;
        std::fs::write(&old, &a).unwrap();
        std::fs::write(&new_file, &b).unwrap();
        let sha_old = hash_file(&old).await.unwrap();

        let file = tokio::fs::File::open(&new_file).await.unwrap();
        let (stream, sent) = verified_stream(file, &sha_old, a.len() as u64);
        let (out, failed) = drain(stream).await;
        assert!(failed);
        assert!(out < a.len() as u64, "sent {out} of {}", a.len());
        let sent = sent.lock().unwrap();
        assert!(sent.refused);
        let err = verify_sent("save.dat", &sha_old, a.len() as u64, &sent).unwrap_err();
        assert!(
            err.to_string()
                .contains("changed while it was being uploaded"),
            "{err}"
        );
        assert_eq!(
            err.downcast_ref::<FileChanged>().unwrap().relative_path,
            "save.dat"
        );
    }

    /// A file that grew is cut off before it can fill the declared length.
    #[tokio::test]
    async fn a_verified_stream_stops_a_file_that_grew() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("save.dat");
        let bytes: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes[..20_000]).unwrap();
        let sha = hash_file(&path).await.unwrap();
        std::fs::write(&path, &bytes).unwrap();

        let file = tokio::fs::File::open(&path).await.unwrap();
        let (stream, sent) = verified_stream(file, &sha, 20_000);
        let (out, failed) = drain(stream).await;
        assert!(failed);
        assert!(out < 20_000, "sent {out}");
        assert!(sent.lock().unwrap().refused);
    }

    #[tokio::test]
    async fn a_verified_stream_of_an_empty_file_just_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("empty.dat");
        std::fs::write(&path, b"").unwrap();
        let sha = hash_file(&path).await.unwrap();

        let file = tokio::fs::File::open(&path).await.unwrap();
        let (stream, _) = verified_stream(file, &sha, 0);
        assert_eq!(drain(stream).await, (0, false));
    }

    /// The listing keeps the old size while the game holds the file open.
    #[cfg(windows)]
    #[test]
    fn a_file_held_open_is_walked_at_its_real_size() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let mut game = std::fs::File::create(tmp.path().join("save.dat")).unwrap();
        for n in 1..=3u64 {
            game.write_all(&[7u8; 45]).unwrap();
            let files = walk_source(tmp.path(), &SourceFilter::default()).unwrap();
            assert_eq!(files[0].size_bytes, 45 * n);
        }
    }

    #[tokio::test]
    async fn a_file_that_rests_is_copied_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("save.dat");
        std::fs::write(&live, b"one").unwrap();
        let f = UploadFile {
            absolute_path: live.clone(),
            ..uf("save.dat", 3, 1)
        };
        std::fs::write(&live, b"grown since").unwrap();
        let copy = tmp.path().join("copy");
        let Held::Copied(held) = hold_still(&f, &copy).await.unwrap() else {
            panic!("it is not moving");
        };
        assert_eq!(held.size_bytes, 11);
        assert_eq!(std::fs::read(&held.absolute_path).unwrap(), b"grown since");
        assert_eq!(
            held.modified,
            std::fs::metadata(&live).unwrap().modified().ok(),
            "the save's date, not the copy's"
        );
    }

    #[tokio::test]
    async fn a_file_deleted_for_good_leaves_the_upload() {
        let tmp = tempfile::tempdir().unwrap();
        let f = UploadFile {
            absolute_path: tmp.path().join("autosave3.dat"),
            ..uf("autosave3.dat", 3, 1)
        };
        let held = hold_still(&f, &tmp.path().join("copy")).await.unwrap();
        assert!(matches!(held, Held::Gone));
    }

    #[test]
    fn signature_stable_for_identical_set() {
        let a = vec![uf("a.sav", 10, 100), uf("b.sav", 20, 200)];
        let b = vec![uf("a.sav", 10, 100), uf("b.sav", 20, 200)];
        assert_eq!(compute_set_signature(&a), compute_set_signature(&b));
    }

    #[test]
    fn signature_changes_on_size_mtime_or_path() {
        let base = [uf("a.sav", 10, 100)];
        let base_sig = compute_set_signature(&base);
        assert_ne!(base_sig, compute_set_signature(&[uf("a.sav", 11, 100)]));
        assert_ne!(base_sig, compute_set_signature(&[uf("a.sav", 10, 101)]));
        assert_ne!(base_sig, compute_set_signature(&[uf("b.sav", 10, 100)]));
    }

    #[test]
    fn signature_distinguishes_extra_file() {
        let one = vec![uf("a.sav", 10, 100)];
        let two = vec![uf("a.sav", 10, 100), uf("b.sav", 5, 50)];
        assert_ne!(compute_set_signature(&one), compute_set_signature(&two));
    }

    #[test]
    fn split_join_round_trip() {
        assert_eq!(split_signature(None), (None, None));
        // Legacy cheap-only state (pre-fallback): no content half.
        assert_eq!(split_signature(Some("abc")), (Some("abc"), None));
        let composite = join_signature("cheap", "content");
        assert_eq!(composite, "cheap:content");
        assert_eq!(
            split_signature(Some(&composite)),
            (Some("cheap"), Some("content"))
        );
    }

    /// The manifest's digest has to be the same number the server computes when it
    /// commits a content-addressed version
    /// (`hoard-server/src/cloud/routes/saves.rs`, `cas_commit`): sha256 of
    /// `path \0 sha \0 size(i64 le) \0` per row, sorted by path. If our half
    /// drifted, D.8.3's check would never find a match and we would silently go
    /// back to uploading too much: no error to look at, only a bill. That is why
    /// the vector is fixed and computed separately rather than derived from this
    /// same function.
    #[test]
    fn manifest_digest_matches_the_servers_algorithm() {
        let rows = [
            ("saves/autosave.sav", "9f".repeat(32), 4096i64),
            ("saves/slot1.sav", "ab".repeat(32), 12i64),
        ];
        let digest = manifest_digest(rows.iter().map(|(p, sha, size)| (*p, sha.as_str(), *size)));
        assert_eq!(
            digest, "729ed0eaf73d058e463dea699aa20a6d131b9a347d5ace1c4f93fdda86cac9fe",
            "the manifest digest drifted from the server's"
        );
    }

    /// And all three things that make it up count: the order, the size and the
    /// path. A digest ignoring any of them could call content "already uploaded"
    /// when it is not up there, which is the only way this check can lose data.
    #[test]
    fn manifest_digest_is_sensitive_to_order_size_and_path() {
        let sha_a = "11".repeat(32);
        let sha_b = "22".repeat(32);
        let base =
            manifest_digest([("a", sha_a.as_str(), 1i64), ("b", sha_b.as_str(), 2i64)].into_iter());
        let swapped =
            manifest_digest([("b", sha_b.as_str(), 2i64), ("a", sha_a.as_str(), 1i64)].into_iter());
        let resized =
            manifest_digest([("a", sha_a.as_str(), 9i64), ("b", sha_b.as_str(), 2i64)].into_iter());
        let renamed = manifest_digest(
            [("a2", sha_a.as_str(), 1i64), ("b", sha_b.as_str(), 2i64)].into_iter(),
        );
        assert_ne!(base, swapped);
        assert_ne!(base, resized);
        assert_ne!(base, renamed);
    }

    async fn content_sig(files: &[UploadFile]) -> String {
        let cache = std::sync::Mutex::new(crate::hashcache::HashCache::empty());
        compute_content_signature(files, &[], &cache, false).await.0
    }

    /// The untagged digest the state files of every earlier version hold: the
    /// bytes themselves, path by path.
    async fn old_content_sig(files: &[UploadFile]) -> String {
        let mut h = Sha256::new();
        for f in files {
            h.update(f.relative_path.as_bytes());
            h.update([0u8]);
            h.update(std::fs::read(&f.absolute_path).unwrap());
            h.update([0u8]);
        }
        hex::encode(h.finalize())
    }

    #[tokio::test]
    async fn the_legacy_digest_is_still_the_old_one() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.sav"), b"one").unwrap();
        std::fs::write(tmp.path().join("b.sav"), b"two two").unwrap();
        let files = walk_source(tmp.path(), &SourceFilter::default()).unwrap();
        let cache = std::sync::Mutex::new(crate::hashcache::HashCache::empty());
        let (v2, legacy, _) = compute_content_signature(&files, &[], &cache, true).await;
        assert!(v2.starts_with(CONTENT_SIG_V2));
        assert_eq!(legacy, Some(old_content_sig(&files).await));
    }

    /// A state file from before the cache: same bytes must still read as
    /// unchanged, and the signature handed back is the new one.
    #[tokio::test]
    async fn an_old_signature_is_not_a_change() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.sav"), b"same bytes").unwrap();
        let files = walk_source(tmp.path(), &SourceFilter::default()).unwrap();
        let prev = format!("stale-cheap:{}", old_content_sig(&files).await);
        let client = ApiClient::new("http://127.0.0.1:9", "tok").unwrap();
        let result = upload_directory_checked(
            &client,
            "save",
            "game",
            "main",
            tmp.path(),
            Some(&prev),
            None,
            None,
            VersionOrigin::Automatic,
            BusyFiles::Refuse,
            |_, _| {},
            || panic!("nothing changed, nothing to upload"),
        )
        .await
        .unwrap();
        match result {
            BackupResult::Unchanged { signature } => {
                let (_, content) = split_signature(Some(&signature));
                assert!(content.unwrap().starts_with(CONTENT_SIG_V2));
            }
            other => panic!("expected Unchanged, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn content_signature_ignores_mtime_but_tracks_bytes() {
        let dir = std::env::temp_dir().join(format!("hoard-sig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.dat");
        std::fs::write(&path, b"hello world").unwrap();
        let mk = |mtime: u64| UploadFile {
            relative_path: "save.dat".to_string(),
            absolute_path: path.clone(),
            size_bytes: 11,
            modified: Some(UNIX_EPOCH + std::time::Duration::from_secs(mtime)),
        };
        // Cheap signature drifts with mtime, content signature does not.
        let a = vec![mk(100)];
        let b = vec![mk(999)];
        assert_ne!(compute_set_signature(&a), compute_set_signature(&b));
        assert_eq!(content_sig(&a).await, content_sig(&b).await);
        // Changing the bytes does move the content signature.
        let before = content_sig(&a).await;
        std::fs::write(&path, b"hello WORLD").unwrap();
        let after = content_sig(&a).await;
        assert_ne!(before, after);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The bug: a single unreadable file brought the content signature down, and
    /// the whole snapshot with it. The walk already skipped what it could not
    /// interrogate; the read propagated the error with `?`. One OneDrive
    /// placeholder inside one game's save was enough for 3,934 attempts in 13 days
    /// without a single version uploaded.
    #[cfg(unix)]
    #[tokio::test]
    async fn one_unreadable_file_does_not_kill_the_signature() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("good.sav"), b"real save").unwrap();
        let bad = root.join("bad.sav");
        std::fs::write(&bad, b"placeholder").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o000)).unwrap();

        let files = walk_source(root, &SourceFilter::default()).unwrap();
        assert_eq!(files.len(), 2, "the walk does see the file: it can stat it");
        let sig = content_sig(&files).await;
        // And it is stable while it stays unreadable: if it were not, every pass
        // would see a change and we would be back to the upload loop.
        assert_eq!(sig, content_sig(&files).await);

        // The readable one's bytes do count.
        std::fs::write(root.join("good.sav"), b"moved on").unwrap();
        let moved = walk_source(root, &SourceFilter::default()).unwrap();
        assert_ne!(sig, content_sig(&moved).await);

        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    /// An unreadable file must not be confused with an empty one: if the marker
    /// did not enter the digest, "it will not be read" and "it is empty" would
    /// sign the same, and a folder that regains access to an empty file would not
    /// be re-uploaded.
    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_and_empty_do_not_sign_the_same() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let f = root.join("a.sav");
        std::fs::write(&f, b"").unwrap();
        let as_empty = content_sig(&walk_source(root, &SourceFilter::default()).unwrap()).await;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
        let as_unreadable =
            content_sig(&walk_source(root, &SourceFilter::default()).unwrap()).await;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_ne!(as_empty, as_unreadable);
    }

    /// The upload's filter: the unreadable ones leave the list and get reported,
    /// and the rest travel. It is what stops the file reappearing inside the cloud
    /// path's tar or the CAS hashing.
    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_files_are_split_off_and_reported() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("a.sav"), b"one").unwrap();
        std::fs::write(root.join("c.sav"), b"three").unwrap();
        let bad = root.join("b.sav");
        std::fs::write(&bad, b"two").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o000)).unwrap();

        let (ok, skipped) =
            split_unreadable(walk_source(root, &SourceFilter::default()).unwrap()).await;
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o644)).unwrap();

        assert_eq!(
            ok.iter()
                .map(|f| f.relative_path.as_str())
                .collect::<Vec<_>>(),
            ["a.sav", "c.sav"],
            "the order by path is preserved: the manifest digest depends on it"
        );
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].relative_path, "b.sav");
        assert!(
            !skipped[0].error.is_empty(),
            "the system error is the only actionable thing the user sees"
        );
    }

    /// A subfolder without permission cannot bring down the whole game's backup:
    /// on Windows the profile's legacy junctions return access denied as a matter
    /// of course.
    /// forma rutinaria.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_subdir_is_skipped_not_fatal() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("save.dat"), b"real save").unwrap();
        let locked = root.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("inner.dat"), b"x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

        let files = walk_source(root, &SourceFilter::default())
            .expect("un subdir ilegible no debe abortar el walk");
        // Restore the permissions so the tempdir can be cleaned up.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(
            files
                .iter()
                .map(|f| f.relative_path.as_str())
                .collect::<Vec<_>>(),
            ["save.dat"],
            "el save legible debe seguir estando"
        );
    }

    /// The root IS a hard error: if it cannot be read there is no backup to make.
    /// y decirlo en voz alta es lo correcto.
    #[test]
    fn an_unreadable_root_is_still_an_error() {
        let missing = std::path::Path::new("/definitely/not/here/hoard-test");
        assert!(walk_source(missing, &SourceFilter::default()).is_err());
    }

    /// A single-file save: 4,900 games in the catalogue have only templates
    /// pointing at a file. The snapshot comes out with the same shape as one from
    /// a folder with a file in it, so signature,
    /// dedup y restore siguen funcionando sin cambios.
    /// The backup path's guard: an impossible root is rejected before anything is
    /// walked. It is the aug-2026 Steam Deck case, where the save had been tracked
    /// long before, and the structural guard only ran on adding, so that row never
    /// went through it again.
    ///
    /// It is checked with a REAL, populated folder: if the rejection depended on
    /// the path not existing or being empty, this test would pass for the wrong
    /// reason.
    /// equivocado.
    #[tokio::test]
    async fn a_whole_proton_prefix_is_refused_before_walking_it() {
        let tmp = tempfile::tempdir().unwrap();
        // .../compatdata/423230/pfx with content in it, like the real one.
        let save_dir = tmp.path().join(
            "steamapps/compatdata/423230/pfx/drive_c/users/steamuser/AppData/LocalLow/TheGameBakers/Furi",
        );
        std::fs::create_dir_all(&save_dir).unwrap();
        std::fs::write(save_dir.join("algo.dat"), b"x").unwrap();
        let prefix_root = tmp.path().join("steamapps/compatdata/423230/pfx");

        let client = crate::api::ApiClient::new("http://127.0.0.1:1", "t").unwrap();
        let err = upload_directory_checked(
            &client,
            "save-1",
            "furi",
            "main",
            &prefix_root,
            None,
            None,
            None,
            VersionOrigin::Automatic,
            BusyFiles::Refuse,
            |_, _| {},
            || {},
        )
        .await
        .expect_err("un prefijo entero no puede subirse");

        let unsafe_src = err
            .chain()
            .find_map(|c| c.downcast_ref::<UnsafeSource>())
            .expect("debe ser UnsafeSource, no un error de red ni de walk");
        assert!(
            unsafe_src.reason.to_lowercase().contains("prefix"),
            "el motivo debe nombrar el prefijo: {}",
            unsafe_src.reason
        );

        // And the good folder INSIDE the prefix is not rejected here: it will fail
        // later for not being able to reach the server, which is a different thing.
        // Mind the path: `drive_c/users/steamuser` on its own is a whole profile
        // and the guard rejects it quite rightly (the Windows rules are reused
        // inside the prefix). It has to be the game's own folder.
        // juego de verdad.
        let err = upload_directory_checked(
            &client,
            "save-1",
            "furi",
            "main",
            &save_dir,
            None,
            None,
            None,
            VersionOrigin::Automatic,
            BusyFiles::Refuse,
            |_, _| {},
            || {},
        )
        .await
        .expect_err("sin servidor, falla igual");
        assert!(
            !err.chain().any(|c| c.is::<UnsafeSource>()),
            "la carpeta de dentro no puede rechazarse por forma: {err:#}"
        );
    }

    /// The real Cell to Singularity folder: saves and Unity telemetry mixed
    /// together. The snapshot used to take both, and a log rewritten on
    /// every launch cut a new cloud version every time the user opened the game.
    #[test]
    fn the_walk_leaves_engine_telemetry_out_of_the_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (rel, body) in [
            ("savedGames.gd", "partida"),
            ("savedGames2.gd", "partida"),
            ("Player.log", "log"),
            ("Player-prev.log", "log"),
            ("steam_autocloud.vdf", "vdf"),
        ] {
            std::fs::write(root.join(rel), body).unwrap();
        }
        let analytics = root.join("Unity/0a8833bc-a8ad/Analytics");
        std::fs::create_dir_all(&analytics).unwrap();
        std::fs::write(analytics.join("values"), "telemetry").unwrap();

        let files = walk_source(root, &SourceFilter::default()).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
        assert_eq!(names, vec!["savedGames.gd", "savedGames2.gd"], "{names:?}");
    }

    /// Config does upload: losing it is not an option, and the protection against
    /// the crash lives in the restore, not here.
    #[test]
    fn config_still_goes_up() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("slot1.sav"), "partida").unwrap();
        std::fs::write(root.join("graphics.ini"), "res=1920x1080").unwrap();

        let files = walk_source(root, &SourceFilter::default()).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
        assert_eq!(names, vec!["graphics.ini", "slot1.sav"], "{names:?}");
    }

    /// The log the game rewrites on every launch no longer moves the signature, so
    /// it stops cutting a version per session.
    #[test]
    fn a_rewritten_engine_log_no_longer_drifts_the_signature() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("slot1.sav"), "partida").unwrap();
        std::fs::write(root.join("Player.log"), "arranque 1").unwrap();
        let before = compute_set_signature(&walk_source(root, &SourceFilter::default()).unwrap());

        std::fs::write(root.join("Player.log"), "launch 2, longer").unwrap();
        let after = compute_set_signature(&walk_source(root, &SourceFilter::default()).unwrap());
        assert_eq!(before, after, "the log must not move the signature");

        // And the save does move it, which is what has to keep happening.
        std::fs::write(root.join("slot1.sav"), "partida avanzada").unwrap();
        assert_ne!(
            before,
            compute_set_signature(&walk_source(root, &SourceFilter::default()).unwrap())
        );
    }

    /// The manifest's shields rescue what the name rules would take: `.log` is the
    /// save pattern of 64 catalogue templates.
    #[test]
    fn a_manifest_pattern_rescues_a_file_the_rules_would_drop() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("player.log"), "this one really is the save").unwrap();

        assert!(walk_source(root, &SourceFilter::default())
            .unwrap()
            .is_empty());
        let shielded =
            walk_source(root, &SourceFilter::shields_only(&["*.log".to_string()])).unwrap();
        assert_eq!(shielded.len(), 1);
    }

    /// Tracking the folder that holds one subfolder per save takes every save
    /// under it, new ones included, which is the whole point of pointing Hoard at the
    /// parent instead of filing each save by hand. Detection is what used to
    /// stand in the way (see `detection::is_nest_of_save_dirs`); the walk never
    /// did, and this pins that down so no future depth cap quietly breaks it.
    #[test]
    fn tracking_the_parent_takes_every_save_folder_under_it() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Cyberpunk 2077");
        for slot in ["AutoSave-0", "ManualSave-0", "QuickSave-0"] {
            let dir = game.join(slot);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("sav.dat"), b"save").unwrap();
            std::fs::write(dir.join("metadata.9.json"), b"{}").unwrap();
        }

        let files = walk_source(&game, &SourceFilter::default()).unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "AutoSave-0/metadata.9.json",
                "AutoSave-0/sav.dat",
                "ManualSave-0/metadata.9.json",
                "ManualSave-0/sav.dat",
                "QuickSave-0/metadata.9.json",
                "QuickSave-0/sav.dat",
            ]
        );
    }

    /// A single-file save uploads even when its name looks like config: the user
    /// pointed at that file, and that outweighs any rule.
    #[test]
    fn a_single_file_save_is_never_filtered_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.ini");
        std::fs::write(&file, "en realidad es la partida").unwrap();
        let files = walk_source(&file, &SourceFilter::default()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].relative_path, "settings.ini");
    }

    #[test]
    fn a_single_file_save_walks_to_one_entry_named_after_it() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("ssr_save.bin");
        std::fs::write(&file, b"0123456789").unwrap();

        let files = walk_source(&file, &SourceFilter::default()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].relative_path, "ssr_save.bin");
        assert_eq!(files[0].absolute_path, file);
        assert_eq!(files[0].size_bytes, 10);
        assert!(files[0].modified.is_some());
    }

    /// And its signature behaves like any other: it changes with the content,
    /// which is what keeps skip-by-set-hash correct.
    #[test]
    fn a_single_file_saves_signature_tracks_its_content() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("save.dat");
        std::fs::write(&file, b"a").unwrap();
        let before = compute_set_signature(&walk_source(&file, &SourceFilter::default()).unwrap());
        // A different size moves the signature even when the mtime has little
        // resolution on this filesystem.
        std::fs::write(&file, b"bbbb").unwrap();
        let after = compute_set_signature(&walk_source(&file, &SourceFilter::default()).unwrap());
        assert_ne!(before, after);
    }
}

#[cfg(test)]
mod paced_upload_tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    fn paced_error() -> anyhow::Error {
        anyhow!(ApiError::RateLimited {
            kind: RateLimitKind::Paced,
            retry_after_seconds: 0,
            body: "Too Many Requests! Wait for 0s".into(),
        })
        .context("uploading AutoSave-6/sav.dat")
    }

    fn budget_error() -> anyhow::Error {
        anyhow!(ApiError::RateLimited {
            kind: RateLimitKind::Budget,
            retry_after_seconds: 420,
            body: r#"{"code":"bandwidth_limit","retry_after_seconds":420}"#.into(),
        })
        .context("uploading AutoSave-6/sav.dat")
    }

    /// The bug this whole path exists for: a save with more blobs than the
    /// server's burst allows used to lose every blob it had already uploaded
    /// the moment the pacer turned one away.
    #[tokio::test(start_paused = true)]
    async fn a_paced_blob_is_retried_rather_than_dropped() {
        let calls = AtomicU32::new(0);
        let waited = AtomicU64::new(0);
        let r = put_blob_paced("AutoSave-6/sav.dat", &waited, || async {
            match calls.fetch_add(1, Ordering::Relaxed) {
                0 | 1 => Err(paced_error()),
                _ => Ok(()),
            }
        })
        .await;
        assert!(r.is_ok(), "{:?}", r.err());
        assert_eq!(calls.load(Ordering::Relaxed), 3);
    }

    /// A budget is the opposite instruction: the operation doesn't fit right
    /// now, and re-sending the same PUT can only make it worse. It has to
    /// travel up untouched so the agent parks the save and comes back later.
    #[tokio::test(start_paused = true)]
    async fn a_budget_429_is_not_retried() {
        let calls = AtomicU32::new(0);
        let waited = AtomicU64::new(0);
        let r = put_blob_paced("AutoSave-6/sav.dat", &waited, || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err::<(), _>(budget_error())
        })
        .await;
        assert!(r.is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let api = r.unwrap_err();
        let api = api.chain().find_map(|c| c.downcast_ref::<ApiError>());
        assert!(matches!(
            api,
            Some(ApiError::RateLimited {
                kind: RateLimitKind::Budget,
                ..
            })
        ));
    }

    /// A server whose limit is simply too tight for this save has to fail
    /// loudly and quickly. Crawling for an hour while pretending to work is
    /// worse than a clear error the operator can act on.
    #[tokio::test(start_paused = true)]
    async fn a_pacer_that_never_relents_gives_up() {
        let calls = AtomicU32::new(0);
        let waited = AtomicU64::new(0);
        let r = put_blob_paced("AutoSave-6/sav.dat", &waited, || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err::<(), _>(paced_error())
        })
        .await;
        assert!(r.is_err());
        assert_eq!(
            calls.load(Ordering::Relaxed),
            MAX_PACED_RETRIES_PER_BLOB + 1
        );
        assert!(format!("{:#}", r.unwrap_err()).contains("too tight"));
    }

    /// Anything that isn't a pacer keeps its old behaviour: straight up, no
    /// retry. A blob whose bytes stopped matching its sha must not be re-sent.
    #[tokio::test(start_paused = true)]
    async fn a_real_failure_is_not_retried() {
        let calls = AtomicU32::new(0);
        let waited = AtomicU64::new(0);
        let r = put_blob_paced("AutoSave-6/sav.dat", &waited, || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err::<(), _>(anyhow!("the game rotated the save while it was uploading"))
        })
        .await;
        assert!(r.is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

#[cfg(test)]
mod compress_upload_tests {
    use super::*;

    /// The invariant the whole scheme rests on: compressing changes the bytes
    /// that travel and nothing else. The sha stays the digest of the raw
    /// content, because that is the dedup key the server matches on and the
    /// value the client recomputes to know what is missing. Hash the compressed
    /// bytes by mistake and every upload becomes a new blob forever.
    #[tokio::test]
    async fn compressing_preserves_the_raw_digest_and_length() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("save.dat");
        let dest = dir.path().join("save.dat.zst");
        let raw = b"a save that repeats itself over and over ".repeat(500);
        tokio::fs::write(&src, &raw).await.unwrap();

        let (sha, raw_len, stored) = compress_for_upload(&src, &dest).await.unwrap();

        assert_eq!(sha, hex::encode(Sha256::digest(&raw)), "the raw digest");
        assert_eq!(raw_len, raw.len() as u64, "the raw length");
        assert!(
            stored < raw_len,
            "this fixture has to compress, got {stored} from {raw_len}"
        );
        assert_eq!(
            tokio::fs::metadata(&dest).await.unwrap().len(),
            stored,
            "the reported size is the file on disk, which is the content-length"
        );
    }

    /// Incompressible input still round-trips correctly. It just will not pass
    /// the caller's "is this worth it" gate afterwards.
    #[tokio::test]
    async fn incompressible_input_still_reports_the_truth() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("noise.bin");
        let dest = dir.path().join("noise.bin.zst");
        // A counter is not random, but it is varied enough that zstd cannot do
        // much with it, which is the shape being tested.
        let raw: Vec<u8> = (0..40_000u32).flat_map(|n| n.to_le_bytes()).collect();
        tokio::fs::write(&src, &raw).await.unwrap();

        let (sha, raw_len, _stored) = compress_for_upload(&src, &dest).await.unwrap();
        assert_eq!(sha, hex::encode(Sha256::digest(&raw)));
        assert_eq!(raw_len, raw.len() as u64);
    }

    /// An empty file is a real thing in save folders and must not panic or
    /// produce a bogus digest.
    #[tokio::test]
    async fn an_empty_file_compresses_without_drama() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("empty.dat");
        let dest = dir.path().join("empty.dat.zst");
        tokio::fs::write(&src, b"").await.unwrap();

        let (sha, raw_len, _) = compress_for_upload(&src, &dest).await.unwrap();
        assert_eq!(sha, hex::encode(Sha256::digest(b"")));
        assert_eq!(raw_len, 0);
    }

    /// The sample gate, which is the one that pays for itself. Measured on a
    /// real 463 MiB Factorio save it cut the compression pass from 1,25 s of
    /// CPU to 0,54 and the scratch writes from 389 MiB to 51, while sending
    /// byte for byte the same upload: 425,0 MiB either way. It only ever skips
    /// files that would have been thrown away after being compressed in full.
    #[tokio::test]
    async fn the_sample_gate_skips_dense_data_and_keeps_compressible_data() {
        let dir = tempfile::tempdir().unwrap();

        // Incompressible: high-entropy bytes from a fixed xorshift, which is
        // what a save format that packs its own data looks like from outside.
        // A counter is NOT this: its high bytes repeat and zstd eats it, which
        // is how the first version of this test managed to fail.
        let dense = dir.path().join("dense.dat");
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let bytes: Vec<u8> = (0..1_600_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect();
        tokio::fs::write(&dense, &bytes).await.unwrap();
        assert!(
            !sample_compresses(&dense, bytes.len() as u64).await,
            "dense data must be skipped before it is compressed in full"
        );

        // Compressible: the shape of an uncompressed save.
        let loose = dir.path().join("loose.dat");
        let bytes = b"the same structure over and over ".repeat(40_000);
        tokio::fs::write(&loose, &bytes).await.unwrap();
        assert!(
            sample_compresses(&loose, bytes.len() as u64).await,
            "compressible data must get its full attempt"
        );
    }

    /// A file no bigger than the sample is not sampled: compressing it twice to
    /// avoid compressing it once saves nothing.
    #[tokio::test]
    async fn small_files_skip_the_sample_entirely() {
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("small.dat");
        let bytes: Vec<u8> = (0..5_000u32).flat_map(|n| n.to_le_bytes()).collect();
        tokio::fs::write(&small, &bytes).await.unwrap();
        assert!(
            sample_compresses(&small, bytes.len() as u64).await,
            "under the sample size the answer is always yes"
        );
    }

    /// A file that cannot be read is not silently skipped: the real attempt has
    /// to run so the failure is reported where it can say what went wrong.
    #[tokio::test]
    async fn an_unreadable_file_is_not_quietly_dropped() {
        assert!(
            sample_compresses(Path::new("/nonexistent/save.dat"), 10_000_000).await,
            "an unreadable sample must not turn into a silent skip"
        );
    }

    /// The gate exists to avoid wasted work, not to be clever. Tiny files and
    /// formats that are already compressed give back nothing for a full pass
    /// over their bytes plus a temporary copy of them.
    #[test]
    fn the_worth_it_gate_skips_the_pointless_cases() {
        assert!(!worth_compressing("save.dat", 1024), "too small to bother");
        assert!(worth_compressing("save.dat", 1024 * 1024), "worth a look");
        assert!(
            !worth_compressing("screenshot.PNG", 5 * 1024 * 1024),
            "already compressed"
        );
        assert!(!worth_compressing("archive.zip", 5 * 1024 * 1024));
        assert!(!worth_compressing("clip.mp4", 50 * 1024 * 1024));
        assert!(
            worth_compressing("no_extension_at_all", 1024 * 1024),
            "a file with no extension is worth trying"
        );
    }

    /// A ticked type comes in, with its mark; an unticked one goes, saves
    /// included; a telemetry folder stays out whatever is ticked.
    #[test]
    fn the_type_rule_reaches_the_walk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("slot1.sav"), b"save").unwrap();
        std::fs::write(root.join("old.bak"), b"bak").unwrap();
        std::fs::write(root.join("crash.dmp"), b"dump").unwrap();
        std::fs::write(root.join("graphics.ini"), b"res").unwrap();
        std::fs::create_dir_all(root.join("Unity/x/Analytics")).unwrap();
        std::fs::write(root.join("Unity/x/Analytics/q.dmp"), b"q").unwrap();
        // Marks an older app restored to disk are not the folder's.
        std::fs::create_dir_all(root.join(".hoard-shared")).unwrap();
        std::fs::write(root.join(".hoard-shared/ini"), b"").unwrap();

        let filter = SourceFilter::default();
        let mut narrowing = Narrowing::of(root, &filter);
        narrowing.rules = fileclass::FileRules {
            include: ["dmp".to_string()].into_iter().collect(),
            exclude: ["bak".to_string()].into_iter().collect(),
            ..Default::default()
        };
        let elsewhere = tempfile::tempdir().unwrap();
        let mark = elsewhere.path().join("mark");
        std::fs::write(&mark, b"").unwrap();
        let files = walk_narrowed(root, narrowing, || Some(mark.clone())).unwrap();
        let rels: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
        assert_eq!(
            rels,
            vec![
                ".hoard-shared/dmp",
                "crash.dmp",
                "graphics.ini",
                "slot1.sav"
            ]
        );
        assert_eq!((files[0].size_bytes, files[0].modified), (0, None));
    }

    /// A version's saves are saves on a machine that never saw the game write them.
    /// Not the game that heads from before learn mode carry, nor what the user took
    /// out here.
    #[test]
    fn a_version_says_which_files_are_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for f in ["Game.exe", "Engine.dll", "mods/m.pak", "saves/1.sav"] {
            let path = root.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, f).unwrap();
        }
        let version: Vec<(String, u64)> = [
            "Game.exe",
            "Engine.dll",
            "mods/m.pak",
            "saves/1.sav",
            "saves/2.sav",
            "saves/old.sav",
        ]
        .map(|f| (f.to_string(), 9))
        .into();

        let filter = SourceFilter {
            narrow_non_saves: true,
            learn: true,
            ..SourceFilter::default()
        };
        let mut narrowing = Narrowing::of(root, &filter);
        narrowing.learned = Some(crate::learned::Folder {
            removed: ["saves/old.sav".to_string()].into(),
            ..Default::default()
        });
        assert!(!narrowing.keeps("saves/1.sav", 9));
        let narrowing = narrowing.knowing(root, &filter, &version);
        let kept: Vec<&str> = version
            .iter()
            .map(|(rel, _)| rel.as_str())
            .filter(|rel| narrowing.keeps(rel, 9))
            .collect();
        assert_eq!(kept, ["saves/1.sav", "saves/2.sav"]);
    }

    /// An empty folder stays empty: marks alone never make a version.
    #[test]
    fn marks_never_fill_an_empty_walk() {
        let tmp = tempfile::tempdir().unwrap();
        let filter = SourceFilter::default();
        let mut narrowing = Narrowing::of(tmp.path(), &filter);
        narrowing.rules.include.insert("ini".to_string());
        assert!(walk_narrowed(tmp.path(), narrowing, || None)
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn prepare_compressed_uses_distinct_staging_files_per_call() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("big.sav");
        let data = vec![b'A'; 200 * 1024];
        std::fs::write(&src, &data).unwrap();
        let sha = hex::encode(Sha256::digest(&data));
        let f = UploadFile {
            relative_path: "big.sav".into(),
            absolute_path: src,
            size_bytes: data.len() as u64,
            modified: None,
        };
        let stage_dir = tmp.path().join("stage");
        std::fs::create_dir_all(&stage_dir).unwrap();
        let Staged::Zstd(p1, _) = prepare_compressed("test-save", &stage_dir, &sha, &f).await
        else {
            panic!("expected compressible file to stage as zstd");
        };
        let Staged::Zstd(p2, _) = prepare_compressed("test-save", &stage_dir, &sha, &f).await
        else {
            panic!("expected compressible file to stage as zstd");
        };
        assert_ne!(p1, p2, "concurrent uploads must not share one staging path");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unreadable_file_flags_content_signature_and_changes_when_readable() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores chmod 0o000; skip if running as uid 0.
        if std::fs::metadata("/proc/self")
            .ok()
            .map(|_| unsafe { libc::geteuid() == 0 })
            .unwrap_or(false)
        {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.sav");
        let b = tmp.path().join("b.sav");
        std::fs::write(&a, b"good").unwrap();
        std::fs::write(&b, b"locked").unwrap();
        std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o000)).unwrap();

        let files = walk_source(tmp.path(), &SourceFilter::default()).unwrap();
        let cheap = compute_set_signature(&files);
        assert_ne!(cheap, PARTIAL_CHEAP_SIG);
        let cache = std::sync::Mutex::new(crate::hashcache::HashCache::empty());
        let (sig1, _, had_unreadable1) =
            compute_content_signature(&files, &[], &cache, false).await;
        assert!(had_unreadable1);

        std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o644)).unwrap();
        let (sig2, _, had_unreadable2) =
            compute_content_signature(&files, &[], &cache, false).await;
        assert!(!had_unreadable2);
        assert_ne!(sig1, sig2);
    }
}
