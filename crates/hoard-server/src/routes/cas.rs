//! Content-addressed upload, self-hosted (`/v1/saves/{id}/cas/*`).
//!
//! # Why it exists
//!
//! Hoard's storage has deduplicated since ADR 0018: every file is stored once per
//! user under its sha256, and a version is nothing but its list of references.
//! What self-hosted did *not* deduplicate was the transfer. The only way in was
//! the multipart at `POST /v1/saves/{id}/snapshots`, which swallows the whole
//! folder on every copy: the server received 3 GB, wrote them into `tmp/`, hashed
//! them, and found it already had 2.99 GB. It threw those away and kept the 10 MB
//! that were new.
//!
//! That costs three things at once: the user's upload bandwidth, the space in
//! `tmp/` for a full copy, and, the one that actually broke, the request body
//! limit. `storage.max_snapshot_size_mb` and any reverse proxy in front see one
//! request the size of the entire save, so a big save came back 413 with no fix
//! short of raising the cap. Hoard Cloud never had that problem because it
//! negotiates content up front; self-hosted was still dragging the old protocol.
//!
//! # The protocol
//!
//! 1. `POST /v1/saves/{id}/cas/init`: the client declares the manifest (path, sha
//!    and size of each file). The server answers with which shas it does not have
//!    and opens a staging area.
//! 2. `PUT /v1/cas/blobs/{upload_id}/{sha}`: one missing blob, one body. The
//!    server writes it into staging, verifying the hash on the way in.
//! 3. `POST /v1/saves/{id}/cas/commit`: the manifest again; the server places the
//!    new blobs, writes the rows and advances the head.
//!
//! # Where it departs from cloud, and why
//!
//! Cloud signs presigned R2 URLs and the client writes straight into the bucket.
//! Not here: ADR 0020 says the self-hosted client never talks to storage, because
//! the backend may be local disk, MinIO, an `rclone serve s3` over OneDrive. The
//! server is always in the middle, so step 2 is a PUT against the server itself.
//!
//! Cloud also reserves the version in the `init` with a pending row
//! (`sha256 = ''`) and confirms it afterwards. Here the `init` writes nothing to
//! the database: it is a query. The manifest travels again in the commit, which is
//! what assigns the version number inside the same transaction that checks the
//! head. An abandoned init leaves no pending row to clean up and no phantom
//! version in the history; all it leaves is bytes in `tmp/`, which
//! `retention.tmp_cleanup_hours` already sweeps.
//!
//! # Chunking is still the server's business
//!
//! A file above `chunking::CHUNK_THRESHOLD` is split into content-defined chunks
//! exactly as in the multipart path (ADR 0019), and for the same reason: a
//! monolithic save that rewrites a few KB per version must not re-store the whole
//! file. The client neither knows nor needs to: it negotiates whole files, and the
//! server decides how it stores them.
//!
//! The other side of that: a chunked file has no row in `blobs`, so asking only
//! that table would call it absent and the client would re-upload it whole every
//! time. [`stored_representation`] also looks at the user's `snapshot_files`, and
//! the commit *copies the chunk list* from the old version instead of asking for
//! the bytes.

use axum::{
    body::Body,
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use futures::StreamExt;
use hoard_core::wire::{
    CasCommit, CasCompleteBlob, CasFile, CasInit, CasInitOut, CasMissing, Snapshot,
};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::routes::health::ServerState;
use crate::routes::snapshots::{
    blob_in_db, chunk_in_db, err, internal, internal_logged, is_safe_relative_path,
    ownership_check, prune_over_version_cap, snapshot_too_large, snapshot_too_large_declared,
};

type ApiError = (StatusCode, Json<serde_json::Value>);

/// Cap on files per version. The same as the multipart's packed mode: there is no
/// handle and no round trip per file here either, so what gets bounded is the size
/// of the transaction, not the cost of the transfer.
const MAX_FILES: usize = 50_000;

/// How the server already holds a given piece of content.
#[derive(Debug, Clone)]
enum Stored {
    /// A whole-file blob, with a row in `blobs`.
    Blob { size_bytes: i64 },
    /// Chunked (ADR 0019). `file_id` is a `snapshot_files` row to copy the
    /// ordered chunk list from.
    Chunks { size_bytes: i64, file_id: String },
}

impl Stored {
    fn size_bytes(&self) -> i64 {
        match self {
            Stored::Blob { size_bytes } | Stored::Chunks { size_bytes, .. } => *size_bytes,
        }
    }
}

/// Does the server already have this sha's bytes for this user, and in what shape?
///
/// It asks `blobs` first (the normal case) and, failing that, looks for one of the
/// user's `snapshot_files` with that sha and chunks. Trashed snapshots are
/// deliberately included: a deleted snapshot still pins its bytes against the
/// quota until the purge frees them, so its content is available and referencing
/// it is correct.
async fn stored_representation(
    pool: &sqlx::SqlitePool,
    user_id: &str,
    sha: &str,
) -> Result<Option<Stored>, sqlx::Error> {
    if let Some(size) =
        sqlx::query_scalar::<_, i64>("SELECT size_bytes FROM blobs WHERE user_id=? AND sha256=?")
            .bind(user_id)
            .bind(sha)
            .fetch_optional(pool)
            .await?
    {
        return Ok(Some(Stored::Blob { size_bytes: size }));
    }

    let row = sqlx::query(
        "SELECT sf.id AS id, sf.size_bytes AS size_bytes
           FROM snapshot_files sf
           JOIN snapshots s ON s.id = sf.snapshot_id
           JOIN saves sv ON sv.id = s.save_id
          WHERE sv.user_id = ? AND sf.sha256 = ?
            AND EXISTS (SELECT 1 FROM snapshot_file_chunks c WHERE c.snapshot_file_id = sf.id)
          LIMIT 1",
    )
    .bind(user_id)
    .bind(sha)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| Stored::Chunks {
        size_bytes: r.get("size_bytes"),
        file_id: r.get("id"),
    }))
}

/// An upload's staging folder. It sits flush against `tmp/` so
/// `cleanup::purge_tmp`'s age sweep, which only looks at first-level entries,
/// picks up abandoned uploads.
fn staging_dir(data_dir: &std::path::Path, upload_id: &str) -> PathBuf {
    data_dir.join("tmp").join(format!("cas-{upload_id}"))
}

/// A staging area's owner, written when it is opened.
///
/// The `upload_id` is a v4 UUID minted by the server, so guessing it is not
/// realistic, but "not realistic" is not an access control. With the owner on
/// disk, uploading into somebody else's upload is impossible by construction and
/// does not depend on nobody leaking an id.
fn owner_file(dir: &std::path::Path) -> PathBuf {
    dir.join("owner")
}

/// SHAs `cas_init` asked this upload to provide, one per line, so
/// `upload_blob_part` rejects arbitrary SHAs instead of letting a caller fill
/// disk with unreferenced part folders.
fn expected_file(dir: &std::path::Path) -> PathBuf {
    dir.join("expected")
}

/// Total bytes of already-staged parts in `pdir`, excluding `replacing` (which
/// a retry of the same part index overwrites).
async fn staged_part_bytes(pdir: &std::path::Path, replacing: &str) -> u64 {
    let Ok(mut entries) = tokio::fs::read_dir(pdir).await else {
        return 0;
    };
    let mut total: u64 = 0;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        if name == replacing {
            continue;
        }
        if let Ok(meta) = entry.metadata().await {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Maximum parts a single blob may be split into. At 1 MiB per part this
/// covers 10 TiB while keeping assembly loops bounded.
const MAX_UPLOAD_PARTS: u32 = 10_000;

/// Per-blob part staging directory inside an upload's staging folder.
fn parts_dir(dir: &std::path::Path, sha: &str) -> PathBuf {
    dir.join(format!("{sha}.parts"))
}

/// Validates an `upload_id` *before* it goes into a file path. UUIDs only: no
/// `..`, no separators, no surprises.
fn valid_upload_id(s: &str) -> bool {
    Uuid::parse_str(s).is_ok()
}

/// Canonical lowercase-hex sha256. It gets interpolated into storage keys and
/// staging paths, so it is checked first.
fn valid_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Manifest to unique shas, with each one's declared size. The same content
/// repeated at several paths is uploaded once.
fn unique_shas(files: &[CasFile]) -> Vec<(String, i64)> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for f in files {
        if seen.insert(f.sha256.as_str()) {
            out.push((f.sha256.as_str().to_string(), f.size_bytes.max(0)));
        }
    }
    out
}

/// Checks that apply to both init and commit: a non-empty manifest, within the
/// file cap, with safe paths.
fn validate_manifest(files: &[CasFile]) -> Result<(), ApiError> {
    if files.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "empty manifest"));
    }
    if files.len() > MAX_FILES {
        return Err(err(StatusCode::BAD_REQUEST, "too many files in snapshot"));
    }
    if let Some(bad) = files
        .iter()
        .find(|f| !is_safe_relative_path(&f.relative_path))
    {
        warn!(path = %bad.relative_path, "cas: unsafe relative path in manifest");
        return Err(err(StatusCode::BAD_REQUEST, "unsafe file path"));
    }
    Ok(())
}

// ---- POST /v1/saves/{save_id}/cas/init

pub async fn init(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Path(save_id): Path<String>,
    Json(body): Json<CasInit>,
) -> Result<Json<CasInitOut>, ApiError> {
    let user_id = user.user_id.to_string();
    ownership_check(&state.pool, &save_id, &user_id)
        .await
        .map_err(|e| internal_logged("ownership lookup", e))?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "save not found"))?;

    validate_manifest(&body.files)?;

    // The per-version cap is measured against the save's *logical* size, not
    // against what will be transferred. It is the same promise the multipart makes
    // and the one the operator believes they are configuring: "do not store
    // versions bigger than X". That the bytes now travel in pieces does not change
    // what the version occupies.
    let logical: i64 = body.files.iter().map(|f| f.size_bytes.max(0)).sum();
    let max_per_snapshot = (state.config.storage.max_snapshot_size_mb as i64) * 1024 * 1024;
    if logical > max_per_snapshot {
        // Here the real size is known, because the manifest declares it, unlike
        // the multipart, which aborts mid-transfer and can only say how far it
        // got. It goes out as `actual_bytes` for exactly that reason: not a byte
        // has left here yet, so reporting it as "received" made the client say
        // "3.6 GB sent before stopping".
        return Err(snapshot_too_large_declared(max_per_snapshot, logical));
    }

    // Reject the non-fast-forward *before* a byte moves. In the multipart this
    // check arrives after the whole save has been uploaded; here it is the first
    // thing, which is half the reason for having an `init` at all.
    let head: i64 = sqlx::query_scalar("SELECT latest_version_num FROM saves WHERE id=?")
        .bind(&save_id)
        .fetch_one(&state.pool)
        .await
        .map_err(|e| internal_logged("reading the save's latest version", e))?;

    // No base means the client holds no cursor for this save: a machine that has
    // never synced it, or one whose state was rebuilt. Against a save with
    // history that is the least trustworthy upload there is, and skipping the
    // check for it was the hole: in nov-2026 a second PC played a game for the
    // first time, its fresh folder went up as version N+1 over months of another
    // PC's history, and that PC then pulled it as "newer" and parked its real
    // progress in `conflicts/` (issue #97). So it reads as base 0: fine on a first
    // upload, a non-fast-forward against anything else, which the client answers
    // by reconciling and keeping both. The cloud has done this since aug-2026.
    let base = body.base_version.unwrap_or(0);
    if base != head {
        let mut conn = state
            .pool
            .acquire()
            .await
            .map_err(|e| internal_logged("opening a database connection", e))?;
        match harmless_divergence(&mut conn, &save_id, head, &body.files).await? {
            Some(why) => warn!(
                %save_id,
                head_version = head,
                base_version = base,
                had_base = body.base_version.is_some(),
                why,
                "cas init: base diverges from the head, let through"
            ),
            None => return Err(non_fast_forward(&save_id, head, base)),
        }
    }

    // What is missing. The sizes recorded are the ones the client declares; they
    // are only used for the progress bar and for the quota warning below. The real
    // charge is made by the commit against whatever actually landed.
    let mut missing = Vec::new();
    let mut missing_bytes: i64 = 0;
    for (sha, size) in unique_shas(&body.files) {
        if !valid_sha256(&sha) {
            return Err(err(StatusCode::BAD_REQUEST, "invalid sha256 in manifest"));
        }
        if stored_representation(&state.pool, &user_id, &sha)
            .await
            .map_err(|e| internal_logged("blob dedup lookup", e))?
            .is_none()
        {
            missing_bytes += size;
            missing.push(CasMissing {
                sha256: body
                    .files
                    .iter()
                    .find(|f| f.sha256.as_str() == sha)
                    .map(|f| f.sha256.clone())
                    .expect("sha came from this manifest"),
                size_bytes: size,
            });
        }
    }

    // Early quota warning, using the declared sizes. It is not the gate (that is
    // in the commit, against the real bytes) but it stops somebody uploading 8 GB
    // only to have them refused at the end. A quota of 0 is no limit, the way the
    // desktop app and the panel already read it.
    let (quota, used): (i64, i64) =
        sqlx::query_as("SELECT storage_quota_bytes, storage_used_bytes FROM users WHERE id=?")
            .bind(&user_id)
            .fetch_one(&state.pool)
            .await
            .map_err(|e| internal_logged("quota lookup", e))?;
    if quota > 0 && used + missing_bytes > quota {
        return Err(err(StatusCode::PAYLOAD_TOO_LARGE, "storage quota exceeded"));
    }

    let upload_id = Uuid::new_v4().to_string();
    let dir = staging_dir(&state.config.storage.data_dir, &upload_id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| internal_logged("creating the upload tmp dir", e))?;
    tokio::fs::write(owner_file(&dir), &user_id)
        .await
        .map_err(|e| internal_logged("creating the upload tmp dir", e))?;
    let expected: String = missing
        .iter()
        .map(|m| m.sha256.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    tokio::fs::write(expected_file(&dir), expected)
        .await
        .map_err(|e| internal_logged("creating the upload tmp dir", e))?;

    info!(
        user = %user.username,
        save_id = %save_id,
        files = body.files.len(),
        missing = missing.len(),
        logical_bytes = logical,
        missing_bytes,
        "cas init"
    );

    // Bases a patch may be built on: stored whole (not chunked) for this user.
    // A client offers one per big file.
    let mut bases_ok = Vec::new();
    if !missing.is_empty() {
        for base in body.bases.iter().take(MAX_PATCH_BASES) {
            if matches!(
                stored_representation(&state.pool, &user_id, base.as_str())
                    .await
                    .map_err(|e| internal_logged("base lookup", e))?,
                Some(Stored::Blob { .. })
            ) {
                bases_ok.push(base.clone());
            }
        }
    }

    let max_upload_part_bytes = state
        .config
        .storage
        .upload_part_bytes()
        .map(|p| p.min(max_per_snapshot.max(0) as u64))
        .filter(|&p| p > 0);

    Ok(Json(CasInitOut {
        upload_id,
        version_num: head + 1,
        missing,
        missing_bytes,
        bases_ok,
        max_upload_part_bytes,
    }))
}

/// Whether a push whose base is not the head can go through anyway, and why.
///
/// A mismatched base is refused so a push cannot bury a version it never saw.
/// Two cases have nothing to bury: a save with no live version left, and a
/// manifest that already holds the whole head.
async fn harmless_divergence(
    conn: &mut sqlx::SqliteConnection,
    save_id: &str,
    head: i64,
    files: &[CasFile],
) -> Result<Option<&'static str>, ApiError> {
    if save_has_no_history(&mut *conn, save_id)
        .await
        .map_err(|e| internal_logged("counting the save's live versions", e))?
    {
        return Ok(Some(
            "no live version left, the push starts the history again",
        ));
    }
    if manifest_covers_head(&mut *conn, save_id, head, files).await? {
        return Ok(Some("the manifest holds the whole head"));
    }
    Ok(None)
}

/// Is there no live version left of this save?
///
/// `latest_version_num` never goes back down here: deleting a version only sets
/// its `deleted_at`, so a save whose versions were all deleted still has a head
/// of N with nothing behind it. Refusing a push against that head is a trap with
/// no exit. The client answers a 409 by pulling the head, the head is in the
/// trash, the pull finds nothing, and the next push gets the same 409. There is
/// no content left to protect, so the push goes through and becomes N+1. The
/// cloud asks the same question of an empty row; there the head does drop.
pub(crate) async fn save_has_no_history(
    conn: &mut sqlx::SqliteConnection,
    save_id: &str,
) -> Result<bool, sqlx::Error> {
    let live: i64 =
        sqlx::query_scalar("SELECT count(*) FROM snapshots WHERE save_id=? AND deleted_at IS NULL")
            .bind(save_id)
            .fetch_one(conn)
            .await?;
    Ok(live == 0)
}

/// Does this push bring everything the head has?
///
/// It is the same judgement the agent makes when it reconciles and finds its
/// folder already contains the head, made here from the manifest already in the
/// request, for clients that cannot make it themselves. Reading the head out of
/// a 409 body is from aug-2026; before that a rejection left a client knowing it
/// had diverged but not from what.
///
/// A *strict* superset: it has to bring the whole head *and* something of its own.
/// Dropping a file the head has is precisely the burial the 409 exists to prevent,
/// and it still gets one. Bringing the head and nothing else is a client with no
/// new content to write: the agent settles onto the head rather than re-uploading
/// it, and minting an identical version here would only fatten the history of a
/// machine whose only loss was its place in the queue. A head with no files (a
/// half-built version, or one from before content-addressing) concedes nothing
/// either: there is nothing to compare against.
async fn manifest_covers_head(
    conn: &mut sqlx::SqliteConnection,
    save_id: &str,
    head: i64,
    files: &[CasFile],
) -> Result<bool, ApiError> {
    if head <= 0 {
        return Ok(false);
    }
    let head_files: Vec<(String, String)> = sqlx::query_as(
        "SELECT sf.relative_path, sf.sha256
           FROM snapshot_files sf
           JOIN snapshots s ON s.id = sf.snapshot_id
          WHERE s.save_id = ? AND s.version_num = ?",
    )
    .bind(save_id)
    .bind(head)
    .fetch_all(conn)
    .await
    .map_err(|e| internal_logged("reading the head's manifest", e))?;
    if head_files.is_empty() {
        return Ok(false);
    }
    let incoming: std::collections::HashSet<(&str, &str)> = files
        .iter()
        .map(|f| (f.relative_path.as_str(), f.sha256.as_str()))
        .collect();
    let covers_all = head_files
        .iter()
        .all(|(path, sha)| incoming.contains(&(path.as_str(), sha.as_str())));
    Ok(covers_all && incoming.len() > head_files.len())
}

/// The divergence 409. It carries `save_id` even though here it is always the id
/// the client asked for (self-hosted never relabels rows, and the route already
/// names one) so the body has a single shape across both deployments. On Cloud
/// that field is the canonical row the push was rejected against, which may not be
/// the one the client thought it was writing to, and the client parses one
/// structure instead of branching on which server answered.
fn non_fast_forward(save_id: &str, head: i64, base: i64) -> ApiError {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "non-fast-forward: another device advanced this save since your base version",
            "code": "non_fast_forward",
            "head_version": head,
            "base_version": base,
            "save_id": save_id,
        })),
    )
}

/// Content this version meant to reuse is no longer stored: the trash purge
/// took its last reference between the client's init and this commit. The
/// client's next attempt starts with a fresh init, which lists it as missing,
/// and uploads it.
///
/// A 400 rather than a 409: the client reads any 409 on commit as another
/// device having moved the head, and would go and reconcile a conflict that
/// is not there.
pub(crate) fn blob_gone(sha: &str) -> ApiError {
    warn!(sha = %sha, "cas commit: a reused object is gone; the client will upload it again");
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({
            "error": "content this version reuses is no longer on the server; upload again",
            "code": "blob_gone",
            "sha256": sha,
        })),
    )
}

// ---- PUT /v1/cas/blobs/{upload_id}/{sha256}

/// How much body we swallow as a courtesy before answering an error, while the
/// client is still writing.
///
/// This exists because answering and closing without reading is not free: hyper
/// closes the socket with data unconsumed, TCP sends RST, and **Windows throws
/// away the response already sitting in its receive buffer**. The client never
/// gets to see the 404 or the 413, only an `error writing a body to connection`
/// (os error 10053/10054) that says nothing. Half of issue #17.
///
/// Capped, because the body can be gigabytes and swallowing all of it just to be
/// able to say "no" is exactly the work the error was trying to avoid. Past the
/// cap we stop and the client gets the same reset as before: no worse than it was.
const MAX_DRAIN_BYTES: u64 = 8 * 1024 * 1024;

/// Empty whatever is left of the body (up to [`MAX_DRAIN_BYTES`]) and return the
/// error unchanged, so the response leaves through a socket the client can
/// still read. See [`MAX_DRAIN_BYTES`].
async fn drain_then(
    stream: &mut axum::body::BodyDataStream,
    error: ApiError,
    already_read: u64,
) -> ApiError {
    let mut drained = already_read;
    while drained < MAX_DRAIN_BYTES {
        match stream.next().await {
            Some(Ok(chunk)) => drained += chunk.len() as u64,
            // A body that dies on its own is no longer in the way: nothing to
            // drain.
            Some(Err(_)) | None => break,
        }
    }
    error
}

/// One missing blob. The body is the raw bytes; they get written into staging,
/// hashed on the way, and if the sha does not match the one the URL promises the
/// file is deleted and the request rejected.
///
/// Verifying here rather than in the commit is not politeness: the client hashes
/// the file and *then* reads it again to send it, and between the two reads the
/// game may have rotated the save. If nobody checks, the server ends up storing
/// new bytes under the old bytes' sha, a blob whose content is not what its name
/// promises, which on restore hands back a different save with nothing
/// complaining. That is the silent corruption of aug-2026; the client already
/// defends itself by hashing what leaves the socket, and this is the other half.
/// Header a client sets when the body it is PUTting is zstd rather than the
/// file itself.
///
/// Deliberately not `Content-Encoding`: a self-hosted server usually sits
/// behind nginx, Caddy or a tunnel, and those are entitled to act on
/// `Content-Encoding` (rewrite it, decompress it, refuse it). This is our own
/// header, so nothing in the middle has an opinion about it.
pub const BLOB_ENCODING_HEADER: &str = "x-hoard-blob-encoding";

pub async fn upload_blob(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Path((upload_id, sha)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Result<StatusCode, ApiError> {
    // The client may compress a blob before sending it, which is bandwidth it
    // does not spend, and on a self-hosted server that bandwidth is often a
    // home connection or a tunnel rather than a LAN.
    //
    // What lands on disk is still the raw file. The sha is the digest of the
    // raw content and stays the identity of the blob everywhere, so the bytes
    // are decoded here and everything downstream (dedup, refcounts, the tar
    // rebuild on download, quota) carries on unchanged and unaware.
    let encoding = headers
        .get(BLOB_ENCODING_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_ascii_lowercase);
    let body_is_zstd = encoding.as_deref() == Some("zstd");
    let body_is_lepton = encoding.as_deref() == Some(crate::patch::LEPTON_JPEG);
    let body_is_v3 = encoding.as_deref() == Some(crate::patch::V3_STANDALONE);
    let user_id = user.user_id.to_string();
    if let Some(enc) = encoding.as_deref().filter(|e| crate::patch::is_patch(e)) {
        return upload_patch(&state, &user_id, &upload_id, &sha, &headers, enc, body).await;
    }
    // The body is taken as a stream before the first validation: every error
    // from here on has to empty it before answering, or the client never gets
    // to read the response. See `drain_then`.
    let mut stream = body.into_data_stream();

    if !valid_upload_id(&upload_id) {
        let e = err(StatusCode::BAD_REQUEST, "invalid upload id");
        return Err(drain_then(&mut stream, e, 0).await);
    }
    if !valid_sha256(&sha) {
        let e = err(StatusCode::BAD_REQUEST, "invalid sha256");
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let dir = staging_dir(&state.config.storage.data_dir, &upload_id);
    let owner = match tokio::fs::read_to_string(owner_file(&dir)).await {
        Ok(o) => o,
        Err(_) => {
            let e = err(StatusCode::NOT_FOUND, "upload not found or expired");
            return Err(drain_then(&mut stream, e, 0).await);
        }
    };
    if owner != user_id {
        // The same body as "it does not exist": somebody who is not the owner
        // must not be able to tell a foreign id from an invented one.
        let e = err(StatusCode::NOT_FOUND, "upload not found or expired");
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let dest = dir.join(&sha);
    // Written under a name of its own and renamed once verified: a client that
    // retries a PUT it thinks timed out would otherwise have two requests
    // truncating and writing the same file, and the commit could pick up either
    // half.
    let part = dir.join(format!("{sha}.{}.part", Uuid::new_v4()));
    let max_per_blob = (state.config.storage.max_snapshot_size_mb as i64) * 1024 * 1024;

    let mut file = match tokio::fs::File::create(&part).await {
        Ok(f) => f,
        Err(e) => {
            let e = internal_logged("creating the uploaded file", e);
            return Err(drain_then(&mut stream, e, 0).await);
        }
    };
    let mut hasher = Sha256::new();
    let mut size: i64 = 0;
    if body_is_lepton || body_is_v3 {
        let mut encoded = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    warn!(error = %e, "cas encoded blob stream error");
                    let _ = tokio::fs::remove_file(&part).await;
                    return Err(err(StatusCode::BAD_REQUEST, "stream error"));
                }
            };
            if (encoded.len() + chunk.len()) as i64 > max_per_blob {
                let _ = tokio::fs::remove_file(&part).await;
                let e = snapshot_too_large(max_per_blob, (encoded.len() + chunk.len()) as i64);
                return Err(drain_then(&mut stream, e, encoded.len() as u64).await);
            }
            encoded.extend_from_slice(&chunk);
        }
        let cap = max_per_blob.max(0) as u64;
        let decoded = tokio::task::spawn_blocking(move || {
            if body_is_v3 {
                crate::patch::decode_v3_bytes(&encoded, cap)
            } else {
                crate::patch::decode_lepton_bytes(&encoded, cap)
            }
        })
        .await;
        let raw = match decoded {
            Ok(Ok(r)) => r,
            _ => {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(err(
                    StatusCode::BAD_REQUEST,
                    if body_is_v3 {
                        "the hoard-v3 body could not be decoded"
                    } else {
                        "the lepton-jpeg body could not be decoded"
                    },
                ));
            }
        };
        size = raw.len() as i64;
        if size > max_per_blob {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(snapshot_too_large(max_per_blob, size));
        }
        hasher.update(&raw);
        if let Err(e) = file.write_all(&raw).await {
            warn!(error = %e, "cas lepton write error");
            let _ = tokio::fs::remove_file(&part).await;
            return Err(internal_logged("writing the uploaded blob", e));
        }
    } else if body_is_zstd {
        // Same loop, one decoder in front. The size cap is applied to the
        // decoded bytes, which is both the number that matters (it is what the
        // disk and the quota see) and the guard against a small body that
        // expands without end.
        //
        // The error paths do not call `drain_then`: the raw stream now lives
        // inside the decoder and cannot be drained separately. A failed
        // compressed upload therefore closes rather than draining politely,
        // which costs the client a retry it was going to do anyway.
        let reader = tokio_util::io::StreamReader::new(
            stream.map(|r| r.map_err(|e| std::io::Error::other(e.to_string()))),
        );
        let mut decoder =
            async_compression::tokio::bufread::ZstdDecoder::new(tokio::io::BufReader::new(reader));
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match tokio::io::AsyncReadExt::read(&mut decoder, &mut buf).await {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => {
                    warn!(error = %e, "cas blob decode error");
                    let _ = tokio::fs::remove_file(&part).await;
                    return Err(err(
                        StatusCode::BAD_REQUEST,
                        "the compressed body could not be decoded",
                    ));
                }
            };
            size += n as i64;
            if size > max_per_blob {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(snapshot_too_large(max_per_blob, size));
            }
            hasher.update(&buf[..n]);
            if let Err(e) = file.write_all(&buf[..n]).await {
                warn!(error = %e, "cas blob write error");
                let _ = tokio::fs::remove_file(&part).await;
                return Err(internal_logged("writing the uploaded blob", e));
            }
        }
    } else {
        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    warn!(error = %e, "cas blob stream error");
                    let _ = tokio::fs::remove_file(&part).await;
                    return Err(err(StatusCode::BAD_REQUEST, "stream error"));
                }
            };
            size += chunk.len() as i64;
            if size > max_per_blob {
                let _ = tokio::fs::remove_file(&part).await;
                // What we already read counts against the drain cap: a blob over
                // the server's limit is precisely the one not worth swallowing
                // whole just to reject it politely.
                let e = snapshot_too_large(max_per_blob, size);
                return Err(drain_then(&mut stream, e, size.max(0) as u64).await);
            }
            hasher.update(&chunk);
            if let Err(e) = file.write_all(&chunk).await {
                warn!(error = %e, "cas blob write error");
                let _ = tokio::fs::remove_file(&part).await;
                let e = internal_logged("writing the uploaded blob", e);
                return Err(drain_then(&mut stream, e, size.max(0) as u64).await);
            }
        }
    }
    if let Err(e) = file.flush().await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(internal_logged("writing the uploaded blob", e));
    }
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if actual != sha {
        warn!(
            declared = %sha,
            actual = %actual,
            bytes = size,
            "cas: uploaded blob does not hash to the sha it was announced under — rejected"
        );
        let _ = tokio::fs::remove_file(&part).await;
        return Err(err(
            StatusCode::BAD_REQUEST,
            "uploaded bytes do not match the declared sha256",
        ));
    }
    if let Err(e) = tokio::fs::rename(&part, &dest).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(internal_logged("keeping the uploaded blob", e));
    }

    Ok(StatusCode::NO_CONTENT)
}

const MAX_PATCH_BASES: usize = 2_000;

/// A missing blob sent as a patch (`zstd-patch`, `zstd-patch-inflated`)
/// against a blob this user already has whole. Rebuilt here and checked
/// against its sha, it lands in staging as the raw file, so the commit, the
/// store and every restore never know it was one.
async fn upload_patch(
    state: &ServerState,
    user_id: &str,
    upload_id: &str,
    sha: &str,
    headers: &axum::http::HeaderMap,
    encoding: &str,
    body: Body,
) -> Result<StatusCode, ApiError> {
    // Same rules as a whole blob: every answer before the body is read in
    // full drains it first, and the body goes to disk, never to memory.
    let mut stream = body.into_data_stream();
    if !valid_upload_id(upload_id) || !valid_sha256(sha) {
        let e = err(StatusCode::BAD_REQUEST, "invalid upload id or sha256");
        return Err(drain_then(&mut stream, e, 0).await);
    }
    let dir = staging_dir(&state.config.storage.data_dir, upload_id);
    match tokio::fs::read_to_string(owner_file(&dir)).await {
        Ok(owner) if owner == user_id => {}
        _ => {
            let e = err(StatusCode::NOT_FOUND, "upload not found or expired");
            return Err(drain_then(&mut stream, e, 0).await);
        }
    }
    let Some(base) = headers
        .get(crate::patch::BASE_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|b| valid_sha256(b))
        .map(str::to_string)
    else {
        let e = err(StatusCode::BAD_REQUEST, "a patch needs its base");
        return Err(drain_then(&mut stream, e, 0).await);
    };
    let whole = match stored_representation(&state.pool, user_id, &base).await {
        Ok(stored) => matches!(stored, Some(Stored::Blob { .. })),
        Err(e) => return Err(drain_then(&mut stream, internal_logged("base lookup", e), 0).await),
    };
    if !whole {
        let e = (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "a patch's base is no longer stored whole; upload the file whole",
                "code": "patch_base_gone",
                "base": base,
            })),
        );
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let max_per_blob = state.config.storage.max_snapshot_size_mb * 1024 * 1024;
    let tag = Uuid::new_v4();
    let patch_path = dir.join(format!("{sha}.{tag}.patch"));
    let part = dir.join(format!("{sha}.{tag}.part"));
    let mut file = match tokio::fs::File::create(&patch_path).await {
        Ok(f) => f,
        Err(e) => {
            let e = internal_logged("staging the patch", e);
            return Err(drain_then(&mut stream, e, 0).await);
        }
    };
    let mut read: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                warn!(error = %e, "cas patch stream error");
                let _ = tokio::fs::remove_file(&patch_path).await;
                return Err(err(StatusCode::BAD_REQUEST, "stream error"));
            }
        };
        read += chunk.len() as u64;
        if read > max_per_blob {
            let _ = tokio::fs::remove_file(&patch_path).await;
            let e = snapshot_too_large(max_per_blob as i64, read as i64);
            return Err(drain_then(&mut stream, e, read).await);
        }
        if let Err(e) = file.write_all(&chunk).await {
            let _ = tokio::fs::remove_file(&patch_path).await;
            let e = internal_logged("staging the patch", e);
            return Err(drain_then(&mut stream, e, read).await);
        }
    }
    if let Err(e) = file.flush().await {
        let _ = tokio::fs::remove_file(&patch_path).await;
        return Err(internal_logged("staging the patch", e));
    }
    drop(file);

    apply_staged_patch(
        state,
        user_id,
        &dir,
        sha,
        &base,
        encoding,
        &patch_path,
        &part,
    )
    .await
}

/// Apply a staged patch file against `base`, verify the rebuilt blob's sha256,
/// and move it into `dir/{sha}`. Always removes `patch_path` and any temporary
/// base copy before returning.
#[allow(clippy::too_many_arguments)]
async fn apply_staged_patch(
    state: &ServerState,
    user_id: &str,
    dir: &std::path::Path,
    sha: &str,
    base: &str,
    encoding: &str,
    patch_path: &std::path::Path,
    part: &std::path::Path,
) -> Result<StatusCode, ApiError> {
    let inflated = crate::patch::is_inflated_patch(encoding);
    let inflated_v2 = encoding == crate::patch::INFLATED_V2;
    let is_v3 = encoding == crate::patch::V3_PATCH;
    let max_per_blob = state.config.storage.max_snapshot_size_mb * 1024 * 1024;

    // An inflated or v3 patch's frame holds the transformed form, not the file:
    // its cap is checked while it rebuilds. A plain one names the file's size up front.
    let size = if inflated || is_v3 {
        Some(max_per_blob)
    } else {
        let mut head = [0u8; 32];
        let n = match tokio::fs::File::open(patch_path).await {
            Ok(mut f) => tokio::io::AsyncReadExt::read(&mut f, &mut head)
                .await
                .unwrap_or(0),
            Err(_) => 0,
        };
        crate::patch::content_size(&head[..n]).filter(|n| *n <= max_per_blob)
    };
    let Some(size) = size else {
        let _ = tokio::fs::remove_file(patch_path).await;
        return Err(err(StatusCode::BAD_REQUEST, "patch without a usable size"));
    };

    let base_ref = match state
        .store
        .local_ref(&crate::store::blob_key(user_id, base), dir)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let _ = tokio::fs::remove_file(patch_path).await;
            return Err(internal_logged("reading the patch base", e));
        }
    };
    let (bp, pp, op) = (
        base_ref.path.clone(),
        patch_path.to_path_buf(),
        part.to_path_buf(),
    );
    let rebuilt = tokio::task::spawn_blocking(move || {
        if is_v3 {
            crate::patch::apply_v3_files(&bp, &pp, &op, size, None, false)
        } else if inflated_v2 {
            crate::patch::apply_inflated_v2_files(&bp, &pp, &op, size)
        } else if inflated {
            crate::patch::apply_inflated_files(&bp, &pp, &op, size)
        } else {
            crate::patch::apply_files(&bp, &pp, &op, size)
        }
    })
    .await;
    let _ = tokio::fs::remove_file(patch_path).await;
    if base_ref.cleanup {
        let _ = tokio::fs::remove_file(&base_ref.path).await;
    }
    if !matches!(rebuilt, Ok(Ok(()))) {
        let _ = tokio::fs::remove_file(part).await;
        return Err(err(
            StatusCode::BAD_REQUEST,
            "the patch does not apply to its base",
        ));
    }

    let mut hasher = Sha256::new();
    let mut f = tokio::fs::File::open(part)
        .await
        .map_err(|e| internal_logged("reading the rebuilt blob", e))?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = tokio::io::AsyncReadExt::read(&mut f, &mut buf)
            .await
            .map_err(|e| internal_logged("reading the rebuilt blob", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    if hex::encode(hasher.finalize()) != sha {
        let _ = tokio::fs::remove_file(part).await;
        return Err(err(
            StatusCode::BAD_REQUEST,
            "uploaded bytes do not match the declared sha256",
        ));
    }
    tokio::fs::rename(part, dir.join(sha))
        .await
        .map_err(|e| internal_logged("keeping the uploaded blob", e))?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- PUT /v1/cas/blobs/{upload_id}/{sha256}/parts/{index}

/// One piece of a large blob upload. Written atomically inside the upload's
/// staging folder so retrying a single part on a dropped connection never
/// corrupts an earlier attempt.
pub async fn upload_blob_part(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Path((upload_id, sha, index)): Path<(String, String, u32)>,
    body: Body,
) -> Result<StatusCode, ApiError> {
    let user_id = user.user_id.to_string();
    let mut stream = body.into_data_stream();

    if !valid_upload_id(&upload_id) {
        let e = err(StatusCode::BAD_REQUEST, "invalid upload id");
        return Err(drain_then(&mut stream, e, 0).await);
    }
    if !valid_sha256(&sha) {
        let e = err(StatusCode::BAD_REQUEST, "invalid sha256");
        return Err(drain_then(&mut stream, e, 0).await);
    }
    if index >= MAX_UPLOAD_PARTS {
        let e = err(StatusCode::BAD_REQUEST, "part index out of range");
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let dir = staging_dir(&state.config.storage.data_dir, &upload_id);
    let owner = match tokio::fs::read_to_string(owner_file(&dir)).await {
        Ok(o) => o,
        Err(_) => {
            let e = err(StatusCode::NOT_FOUND, "upload not found or expired");
            return Err(drain_then(&mut stream, e, 0).await);
        }
    };
    if owner != user_id {
        let e = err(StatusCode::NOT_FOUND, "upload not found or expired");
        return Err(drain_then(&mut stream, e, 0).await);
    }
    if let Ok(expected) = tokio::fs::read_to_string(expected_file(&dir)).await {
        if !expected.lines().any(|line| line == sha) {
            let e = err(StatusCode::BAD_REQUEST, "sha256 is not part of this upload");
            return Err(drain_then(&mut stream, e, 0).await);
        }
    }

    let pdir = parts_dir(&dir, &sha);
    if let Err(e) = tokio::fs::create_dir_all(&pdir).await {
        let e = internal_logged("creating the part staging dir", e);
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let max_per_blob = state
        .config
        .storage
        .max_snapshot_size_mb
        .saturating_mul(1024 * 1024);
    let max_per_part = state
        .config
        .storage
        .upload_part_bytes()
        .map_or(max_per_blob, |p| p.min(max_per_blob));

    let dest_name = index.to_string();
    let already_staged = staged_part_bytes(&pdir, &dest_name).await;
    if already_staged >= max_per_blob {
        let e = snapshot_too_large(max_per_blob as i64, already_staged as i64);
        return Err(drain_then(&mut stream, e, 0).await);
    }

    let tmp = pdir.join(format!("{index}.{}.tmp", Uuid::new_v4()));
    let dest = pdir.join(&dest_name);
    let mut file = match tokio::fs::File::create(&tmp).await {
        Ok(f) => f,
        Err(e) => {
            let e = internal_logged("creating the upload part file", e);
            return Err(drain_then(&mut stream, e, 0).await);
        }
    };

    let mut size: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                warn!(error = %e, index, "cas blob part stream error");
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(err(StatusCode::BAD_REQUEST, "stream error"));
            }
        };
        size = size.saturating_add(chunk.len() as u64);
        if size > max_per_part {
            let _ = tokio::fs::remove_file(&tmp).await;
            let e = err(
                StatusCode::PAYLOAD_TOO_LARGE,
                "upload part exceeds the server's part size limit",
            );
            return Err(drain_then(&mut stream, e, size).await);
        }
        if already_staged.saturating_add(size) > max_per_blob {
            let _ = tokio::fs::remove_file(&tmp).await;
            let e = snapshot_too_large(
                max_per_blob as i64,
                already_staged.saturating_add(size) as i64,
            );
            return Err(drain_then(&mut stream, e, size).await);
        }
        if let Err(e) = file.write_all(&chunk).await {
            warn!(error = %e, index, "cas blob part write error");
            let _ = tokio::fs::remove_file(&tmp).await;
            let e = internal_logged("writing the upload part", e);
            return Err(drain_then(&mut stream, e, size).await);
        }
    }
    if size == 0 {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(err(StatusCode::BAD_REQUEST, "empty upload part"));
    }
    if let Err(e) = file.flush().await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(internal_logged("writing the upload part", e));
    }
    drop(file);

    if let Err(e) = tokio::fs::rename(&tmp, &dest).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(internal_logged("keeping the upload part", e));
    }

    Ok(StatusCode::NO_CONTENT)
}

// ---- POST /v1/cas/blobs/{upload_id}/{sha256}/complete

/// Stream part files sequentially so assembly opens one file descriptor at a
/// time and never buffers a whole blob in memory.
fn parts_stream(paths: Vec<PathBuf>) -> impl futures::Stream<Item = std::io::Result<bytes::Bytes>> {
    let queue: VecDeque<PathBuf> = paths.into();
    let current: Option<tokio::fs::File> = None;
    futures::stream::unfold((queue, current), |(mut queue, mut current)| async move {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            if let Some(file) = current.as_mut() {
                match tokio::io::AsyncReadExt::read(file, &mut buf).await {
                    Ok(0) => {
                        current = None;
                        continue;
                    }
                    Ok(n) => {
                        buf.truncate(n);
                        return Some((Ok(bytes::Bytes::from(buf)), (queue, current)));
                    }
                    Err(e) => {
                        queue.clear();
                        return Some((Err(e), (queue, None)));
                    }
                }
            }
            let next = queue.pop_front()?;
            match tokio::fs::File::open(&next).await {
                Ok(f) => current = Some(f),
                Err(e) => {
                    queue.clear();
                    return Some((Err(e), (queue, None)));
                }
            }
        }
    })
}

/// Assemble staged parts `0..body.parts` for one blob into `tmp/cas-{id}/{sha}`,
/// decoding and checking the whole-file sha256 exactly as [`upload_blob`] does.
///
/// Idempotent: if `tmp/cas-{id}/{sha}` is already in place (the previous
/// complete succeeded but its 204 was lost on the wire), this returns 204
/// without requiring the parts to still exist.
pub async fn complete_blob_parts(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Path((upload_id, sha)): Path<(String, String)>,
    Json(body): Json<CasCompleteBlob>,
) -> Result<StatusCode, ApiError> {
    let user_id = user.user_id.to_string();
    if !valid_upload_id(&upload_id) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid upload id"));
    }
    if !valid_sha256(&sha) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid sha256"));
    }
    if body.parts == 0 || body.parts > MAX_UPLOAD_PARTS {
        return Err(err(StatusCode::BAD_REQUEST, "invalid part count"));
    }

    let dir = staging_dir(&state.config.storage.data_dir, &upload_id);
    let owner = tokio::fs::read_to_string(owner_file(&dir))
        .await
        .map_err(|_| err(StatusCode::NOT_FOUND, "upload not found or expired"))?;
    if owner != user_id {
        return Err(err(StatusCode::NOT_FOUND, "upload not found or expired"));
    }

    let dest = dir.join(&sha);
    let pdir = parts_dir(&dir, &sha);
    if tokio::fs::metadata(&dest).await.is_ok() {
        let _ = tokio::fs::remove_dir_all(&pdir).await;
        return Ok(StatusCode::NO_CONTENT);
    }

    let max_per_blob = state
        .config
        .storage
        .max_snapshot_size_mb
        .saturating_mul(1024 * 1024);
    let mut part_paths = Vec::with_capacity(body.parts as usize);
    let mut encoded_total: u64 = 0;
    for i in 0..body.parts {
        let p = pdir.join(i.to_string());
        let meta = match tokio::fs::metadata(&p).await {
            Ok(m) => m,
            Err(_) => {
                if tokio::fs::metadata(&dest).await.is_ok() {
                    return Ok(StatusCode::NO_CONTENT);
                }
                return Err(err(StatusCode::BAD_REQUEST, "missing upload part"));
            }
        };
        encoded_total = encoded_total.saturating_add(meta.len());
        if encoded_total > max_per_blob {
            let _ = tokio::fs::remove_dir_all(&pdir).await;
            return Err(snapshot_too_large(
                max_per_blob as i64,
                encoded_total as i64,
            ));
        }
        part_paths.push(p);
    }

    let encoding = body.encoding.as_deref().map(str::to_ascii_lowercase);
    let tag = Uuid::new_v4();
    let part = dir.join(format!("{sha}.{tag}.part"));

    if let Some(enc) = encoding.as_deref().filter(|e| crate::patch::is_patch(e)) {
        let Some(base) = body
            .base
            .as_ref()
            .map(|b| b.as_str())
            .filter(|b| valid_sha256(b))
        else {
            return Err(err(StatusCode::BAD_REQUEST, "a patch needs its base"));
        };
        let whole = match stored_representation(&state.pool, &user_id, base).await {
            Ok(stored) => matches!(stored, Some(Stored::Blob { .. })),
            Err(e) => return Err(internal_logged("base lookup", e)),
        };
        if !whole {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "a patch's base is no longer stored whole; upload the file whole",
                    "code": "patch_base_gone",
                    "base": base,
                })),
            ));
        }

        let patch_path = dir.join(format!("{sha}.{tag}.patch"));
        let mut out = tokio::fs::File::create(&patch_path)
            .await
            .map_err(|e| internal_logged("staging the patch", e))?;
        let mut buf = vec![0u8; 64 * 1024];
        for p in &part_paths {
            let mut src = match tokio::fs::File::open(p).await {
                Ok(f) => f,
                Err(e) => {
                    let _ = tokio::fs::remove_file(&patch_path).await;
                    if e.kind() == std::io::ErrorKind::NotFound
                        && tokio::fs::metadata(&dest).await.is_ok()
                    {
                        return Ok(StatusCode::NO_CONTENT);
                    }
                    return Err(internal_logged("reading upload part", e));
                }
            };
            loop {
                let n = match tokio::io::AsyncReadExt::read(&mut src, &mut buf).await {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&patch_path).await;
                        return Err(internal_logged("reading upload part", e));
                    }
                };
                if let Err(e) = out.write_all(&buf[..n]).await {
                    let _ = tokio::fs::remove_file(&patch_path).await;
                    return Err(internal_logged("staging the patch", e));
                }
            }
        }
        if let Err(e) = out.flush().await {
            let _ = tokio::fs::remove_file(&patch_path).await;
            return Err(internal_logged("staging the patch", e));
        }
        drop(out);

        let res =
            apply_staged_patch(&state, &user_id, &dir, &sha, base, enc, &patch_path, &part).await;
        if res.is_ok() || matches!(&res, Err((StatusCode::BAD_REQUEST, _))) {
            let _ = tokio::fs::remove_dir_all(&pdir).await;
        }
        return res;
    }

    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| internal_logged("creating the uploaded file", e))?;
    let mut hasher = Sha256::new();
    let mut size: u64 = 0;

    match encoding.as_deref() {
        Some(enc) if enc == crate::patch::LEPTON_JPEG || enc == crate::patch::V3_STANDALONE => {
            let is_v3 = enc == crate::patch::V3_STANDALONE;
            let mut encoded = Vec::with_capacity(encoded_total as usize);
            for p in &part_paths {
                let bytes = match tokio::fs::read(p).await {
                    Ok(b) => b,
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&part).await;
                        if e.kind() == std::io::ErrorKind::NotFound
                            && tokio::fs::metadata(&dest).await.is_ok()
                        {
                            return Ok(StatusCode::NO_CONTENT);
                        }
                        return Err(internal_logged("reading upload part", e));
                    }
                };
                encoded.extend_from_slice(&bytes);
            }
            let decoded = tokio::task::spawn_blocking(move || {
                if is_v3 {
                    crate::patch::decode_v3_bytes(&encoded, max_per_blob)
                } else {
                    crate::patch::decode_lepton_bytes(&encoded, max_per_blob)
                }
            })
            .await;
            let raw = match decoded {
                Ok(Ok(r)) => r,
                _ => {
                    let _ = tokio::fs::remove_file(&part).await;
                    let _ = tokio::fs::remove_dir_all(&pdir).await;
                    return Err(err(
                        StatusCode::BAD_REQUEST,
                        if is_v3 {
                            "the hoard-v3 body could not be decoded"
                        } else {
                            "the lepton-jpeg body could not be decoded"
                        },
                    ));
                }
            };
            size = raw.len() as u64;
            if size > max_per_blob {
                let _ = tokio::fs::remove_file(&part).await;
                let _ = tokio::fs::remove_dir_all(&pdir).await;
                return Err(snapshot_too_large(max_per_blob as i64, size as i64));
            }
            hasher.update(&raw);
            if let Err(e) = file.write_all(&raw).await {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(internal_logged("writing the uploaded blob", e));
            }
        }
        Some("zstd") => {
            let reader = tokio_util::io::StreamReader::new(Box::pin(parts_stream(part_paths)));
            let mut decoder = async_compression::tokio::bufread::ZstdDecoder::new(
                tokio::io::BufReader::new(reader),
            );
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let n = match tokio::io::AsyncReadExt::read(&mut decoder, &mut buf).await {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&part).await;
                        if tokio::fs::metadata(&dest).await.is_ok() {
                            return Ok(StatusCode::NO_CONTENT);
                        }
                        warn!(error = %e, "cas blob parts decode error");
                        let _ = tokio::fs::remove_dir_all(&pdir).await;
                        return Err(err(
                            StatusCode::BAD_REQUEST,
                            "the compressed body could not be decoded",
                        ));
                    }
                };
                size = size.saturating_add(n as u64);
                if size > max_per_blob {
                    let _ = tokio::fs::remove_file(&part).await;
                    let _ = tokio::fs::remove_dir_all(&pdir).await;
                    return Err(snapshot_too_large(max_per_blob as i64, size as i64));
                }
                hasher.update(&buf[..n]);
                if let Err(e) = file.write_all(&buf[..n]).await {
                    let _ = tokio::fs::remove_file(&part).await;
                    return Err(internal_logged("writing the uploaded blob", e));
                }
            }
        }
        None => {
            let mut buf = vec![0u8; 64 * 1024];
            for p in &part_paths {
                let mut src = match tokio::fs::File::open(p).await {
                    Ok(f) => f,
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&part).await;
                        if e.kind() == std::io::ErrorKind::NotFound
                            && tokio::fs::metadata(&dest).await.is_ok()
                        {
                            return Ok(StatusCode::NO_CONTENT);
                        }
                        return Err(internal_logged("reading upload part", e));
                    }
                };
                loop {
                    let n = match tokio::io::AsyncReadExt::read(&mut src, &mut buf).await {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(e) => {
                            let _ = tokio::fs::remove_file(&part).await;
                            return Err(internal_logged("reading upload part", e));
                        }
                    };
                    size = size.saturating_add(n as u64);
                    if size > max_per_blob {
                        let _ = tokio::fs::remove_file(&part).await;
                        let _ = tokio::fs::remove_dir_all(&pdir).await;
                        return Err(snapshot_too_large(max_per_blob as i64, size as i64));
                    }
                    hasher.update(&buf[..n]);
                    if let Err(e) = file.write_all(&buf[..n]).await {
                        let _ = tokio::fs::remove_file(&part).await;
                        return Err(internal_logged("writing the uploaded blob", e));
                    }
                }
            }
        }
        Some(_) => {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(err(StatusCode::BAD_REQUEST, "unsupported blob encoding"));
        }
    }

    if let Err(e) = file.flush().await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(internal_logged("writing the uploaded blob", e));
    }
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if actual != sha {
        warn!(
            declared = %sha,
            actual = %actual,
            bytes = size,
            "cas: assembled blob parts do not hash to declared sha256, rejected"
        );
        let _ = tokio::fs::remove_file(&part).await;
        let _ = tokio::fs::remove_dir_all(&pdir).await;
        return Err(err(
            StatusCode::BAD_REQUEST,
            "uploaded bytes do not match the declared sha256",
        ));
    }

    if let Err(e) = tokio::fs::rename(&part, &dest).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(internal_logged("keeping the uploaded blob", e));
    }
    let _ = tokio::fs::remove_dir_all(&pdir).await;

    Ok(StatusCode::NO_CONTENT)
}

// ---- POST /v1/saves/{save_id}/cas/commit

/// An object placed into the store during this request, so it can be undone if
/// the transaction never commits.
struct Placed {
    key: String,
    sha: String,
    chunk: bool,
}

pub async fn commit(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Path(save_id): Path<String>,
    Json(body): Json<CasCommit>,
) -> Result<(StatusCode, Json<Snapshot>), ApiError> {
    let user_id = user.user_id.to_string();
    ownership_check(&state.pool, &save_id, &user_id)
        .await
        .map_err(|e| internal_logged("ownership lookup", e))?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "save not found"))?;
    validate_manifest(&body.files)?;
    if !valid_upload_id(&body.upload_id) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid upload id"));
    }

    let dir = staging_dir(&state.config.storage.data_dir, &body.upload_id);
    let owner = tokio::fs::read_to_string(owner_file(&dir))
        .await
        .map_err(|_| err(StatusCode::NOT_FOUND, "upload not found or expired"))?;
    if owner != user_id {
        return Err(err(StatusCode::NOT_FOUND, "upload not found or expired"));
    }
    let cleanup_staging = || {
        let p = dir.clone();
        tokio::spawn(async move {
            let _ = tokio::fs::remove_dir_all(&p).await;
        });
    };

    // ---- resolve each sha: was it just uploaded, or did we already have it?
    //
    // `staged` are the ones to store now; `reused` the ones already there that
    // only need referencing. Anything else is a manifest that does not match what
    // was uploaded, and gets rejected before the store is touched.
    let mut staged: HashMap<String, (PathBuf, i64)> = HashMap::new();
    let mut reused: HashMap<String, Stored> = HashMap::new();
    for (sha, _declared) in unique_shas(&body.files) {
        if !valid_sha256(&sha) {
            cleanup_staging();
            return Err(err(StatusCode::BAD_REQUEST, "invalid sha256 in manifest"));
        }
        let path = dir.join(&sha);
        match tokio::fs::metadata(&path).await {
            Ok(meta) => {
                // The size that counts is the file's on disk, never the one the
                // client declared: otherwise declaring 1 byte would be enough to
                // slip past the quota and upload a gigabyte.
                staged.insert(sha, (path, meta.len() as i64));
            }
            Err(_) => {
                let Some(stored) = stored_representation(&state.pool, &user_id, &sha)
                    .await
                    .map_err(|e| {
                        cleanup_staging();
                        internal_logged("blob dedup lookup", e)
                    })?
                else {
                    // Neither sent nor stored. Either the client skipped it, or
                    // the purge took it after init said it was stored; both are
                    // mended by a fresh init that asks for it.
                    cleanup_staging();
                    warn!(sha = %sha, save_id = %save_id, "cas commit: manifest references a blob that is neither uploaded nor stored");
                    return Err(blob_gone(&sha));
                };
                reused.insert(sha, stored);
            }
        }
    }

    // ---- chunk whatever deserves it (ADR 0019)
    // Planning only (hashing), no writing: if the quota refuses further down there
    // is nothing to undo.
    let mut chunk_plans: HashMap<String, Vec<crate::chunking::ChunkPlan>> = HashMap::new();
    for (sha, (path, size)) in &staged {
        if *size as u64 > crate::chunking::CHUNK_THRESHOLD {
            match crate::chunking::plan_chunks(path).await {
                Ok(plan) => {
                    chunk_plans.insert(sha.clone(), plan);
                }
                Err(e) => {
                    cleanup_staging();
                    return Err(internal_logged("chunk planning", e));
                }
            }
        }
    }

    // From here to the commit nothing else may create or remove this user's
    // objects (see `blobs::lock_user`). Taken after the chunk planning, which
    // only hashes the upload's own files and can take a while on a big save.
    let _objects = crate::blobs::lock_user(&user_id).await;

    // ---- genuinely new bytes
    // A chunked file only costs the chunks the user did not already have, so two
    // versions of a monolithic save that changes little cost little, even though
    // the whole file travelled.
    let mut new_bytes: i64 = 0;
    let mut new_chunks: HashSet<String> = HashSet::new();
    for (sha, (_, size)) in &staged {
        if let Some(plan) = chunk_plans.get(sha) {
            for c in plan {
                if new_chunks.contains(&c.sha256) {
                    continue;
                }
                if !chunk_in_db(&state.pool, &user_id, &c.sha256)
                    .await
                    .map_err(|e| {
                        cleanup_staging();
                        internal_logged("chunk dedup lookup", e)
                    })?
                {
                    new_chunks.insert(c.sha256.clone());
                    new_bytes += c.len as i64;
                }
            }
        } else {
            new_bytes += size;
        }
    }

    let (quota, used): (i64, i64) =
        sqlx::query_as("SELECT storage_quota_bytes, storage_used_bytes FROM users WHERE id=?")
            .bind(&user_id)
            .fetch_one(&state.pool)
            .await
            .map_err(|e| {
                cleanup_staging();
                internal_logged("quota lookup", e)
            })?;
    if quota > 0 && used + new_bytes > quota {
        cleanup_staging();
        return Err(err(StatusCode::PAYLOAD_TOO_LARGE, "storage quota exceeded"));
    }

    // The version's size is set by the server, summing what it knows about each
    // piece of content (the staged file, or the row that already existed), not by
    // the client's manifest.
    let mut size_by_sha: HashMap<&str, i64> = HashMap::new();
    for (sha, (_, size)) in &staged {
        size_by_sha.insert(sha.as_str(), *size);
    }
    for (sha, stored) in &reused {
        size_by_sha.insert(sha.as_str(), stored.size_bytes());
    }
    let total_size: i64 = body
        .files
        .iter()
        .map(|f| size_by_sha.get(f.sha256.as_str()).copied().unwrap_or(0))
        .sum();
    let max_per_snapshot = (state.config.storage.max_snapshot_size_mb as i64) * 1024 * 1024;
    if total_size > max_per_snapshot {
        cleanup_staging();
        return Err(snapshot_too_large(max_per_snapshot, total_size));
    }

    // ---- placement: bytes first, database after
    // As in the multipart, and for the same reason: a `put_from_file` against S3
    // is a network upload, and doing it with the transaction open leaves the whole
    // server waiting on SQLite's write lock.
    let store = state.store.clone();
    let mut placed: Vec<Placed> = Vec::new();
    let mut placed_chunks: HashSet<String> = HashSet::new();
    let rollback = {
        let store = store.clone();
        let pool = state.pool.clone();
        let user_id = user_id.clone();
        move |done: &[Placed]| {
            let keys: Vec<(String, String, bool)> = done
                .iter()
                .map(|p| (p.key.clone(), p.sha.clone(), p.chunk))
                .collect();
            let (store, pool, user_id) = (store.clone(), pool.clone(), user_id.clone());
            tokio::spawn(async move {
                // Waits for this request's own lock to drop, then keeps a
                // concurrent commit from placing the same key while we look.
                let _objects = crate::blobs::lock_user(&user_id).await;
                for (key, sha, is_chunk) in keys {
                    // Only what nothing references gets deleted: between the
                    // placement and this rollback another request may have
                    // committed a version pointing at the same key. On a database
                    // error we assume it is referenced: an orphan costs space, an
                    // over-eager delete costs data.
                    let referenced = if is_chunk {
                        chunk_in_db(&pool, &user_id, &sha).await.unwrap_or(true)
                    } else {
                        blob_in_db(&pool, &user_id, &sha).await.unwrap_or(true)
                    };
                    if !referenced {
                        let _ = store.delete(&key).await;
                    }
                }
            });
        }
    };

    // Everything to place is gathered first and placed in one go, so the store
    // can make it durable together rather than a flush at a time.
    let mut batch: Vec<(String, PathBuf)> = Vec::new();
    for (sha, (path, _size)) in &staged {
        if let Some(plan) = chunk_plans.get(sha) {
            for c in plan.iter() {
                if !new_chunks.contains(&c.sha256) || !placed_chunks.insert(c.sha256.clone()) {
                    continue;
                }
                let key = crate::store::chunk_key(&user_id, &c.sha256);
                let stage = dir.join("_stage").join(&c.sha256);
                if let Some(parent) = stage.parent() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
                if crate::chunking::place_chunk(path, c.offset, c.len, &stage)
                    .await
                    .is_err()
                {
                    warn!(sha = %c.sha256, "cas: chunk extraction failed");
                    rollback(&placed);
                    cleanup_staging();
                    return Err(internal());
                }
                batch.push((key.clone(), stage));
                placed.push(Placed {
                    key,
                    sha: c.sha256.clone(),
                    chunk: true,
                });
            }
            continue;
        }
        let key = crate::store::blob_key(&user_id, sha);
        batch.push((key.clone(), path.clone()));
        placed.push(Placed {
            key,
            sha: sha.clone(),
            chunk: false,
        });
    }
    if let Err(e) = store.put_many_from_files(&batch).await {
        warn!(error = %format!("{e:#}"), "cas: blob placement failed");
        // Some may be in and some not: the rollback takes back whatever of the
        // batch nothing references, and a key never placed is a no-op delete.
        rollback(&placed);
        cleanup_staging();
        return Err(internal());
    }

    // ---- transaction: rows only
    let snapshot_id = Uuid::new_v4().to_string();
    let mut tx = state.pool.begin().await.map_err(|e| {
        rollback(&placed);
        cleanup_staging();
        internal_logged("opening the commit transaction", e)
    })?;

    let head: i64 = sqlx::query_scalar("SELECT latest_version_num FROM saves WHERE id=?")
        .bind(&save_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| {
            rollback(&placed);
            cleanup_staging();
            internal_logged("reading the save's latest version", e)
        })?;
    // The init already looked, but minutes can pass between init and commit and
    // another machine may have pushed. This is the check that counts, so it has
    // the init's rules: no base reads as 0, and the same two divergences pass.
    // Fewer rules here would let the init pass a push that then dies at the end
    // with every blob already uploaded.
    let base = body.base_version.unwrap_or(0);
    if base != head {
        match harmless_divergence(&mut tx, &save_id, head, &body.files).await {
            Ok(Some(why)) => warn!(
                %save_id,
                head_version = head,
                base_version = base,
                had_base = body.base_version.is_some(),
                why,
                "cas commit: base diverges from the head, let through"
            ),
            Ok(None) => {
                rollback(&placed);
                cleanup_staging();
                return Err(non_fast_forward(&save_id, head, base));
            }
            Err(e) => {
                rollback(&placed);
                cleanup_staging();
                return Err(e);
            }
        }
    }
    let new_version = head + 1;
    let parent_version: Option<i64> = (head > 0).then_some(head);
    let file_count = body.files.len() as i64;

    let fail = |e: sqlx::Error, step: &'static str| internal_logged(step, e);

    sqlx::query(
        "INSERT INTO snapshots (id, save_id, version_num, device_name, notes,
                                total_size_bytes, file_count, parent_version)
         VALUES (?,?,?,?,?,?,?,?)",
    )
    .bind(&snapshot_id)
    .bind(&save_id)
    .bind(new_version)
    .bind(&body.device_name)
    .bind(&body.notes)
    .bind(total_size)
    .bind(file_count)
    .bind(parent_version)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        rollback(&placed);
        cleanup_staging();
        fail(e, "recording the snapshot")
    })?;

    for f in &body.files {
        let file_id = Uuid::new_v4().to_string();
        let sha = f.sha256.as_str();
        let size = size_by_sha.get(sha).copied().unwrap_or(0);
        sqlx::query(
            "INSERT INTO snapshot_files (id, snapshot_id, relative_path, size_bytes, sha256, modified_at)
             VALUES (?,?,?,?,?,?)",
        )
        .bind(&file_id)
        .bind(&snapshot_id)
        .bind(&f.relative_path)
        .bind(size)
        .bind(sha)
        .bind(f.modified_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            rollback(&placed);
            cleanup_staging();
            fail(e, "recording a snapshot file")
        })?;

        // Chunks: the ones just planned, or the ones copied from the version that
        // already had this content. Either way it is referenced chunk by chunk,
        // since a file can repeat the same chunk and every appearance counts.
        let chunks: Vec<(String, i64)> = if let Some(plan) = chunk_plans.get(sha) {
            plan.iter()
                .map(|c| (c.sha256.clone(), c.len as i64))
                .collect()
        } else if let Some(Stored::Chunks { file_id: src, .. }) = reused.get(sha) {
            sqlx::query(
                "SELECT c.chunk_sha256 AS sha, COALESCE(k.size_bytes, 0) AS size
                   FROM snapshot_file_chunks c
                   LEFT JOIN chunks k ON k.user_id = ? AND k.sha256 = c.chunk_sha256
                  WHERE c.snapshot_file_id = ?
                  ORDER BY c.ordinal",
            )
            .bind(&user_id)
            .bind(src)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| {
                rollback(&placed);
                cleanup_staging();
                fail(e, "copying a chunk list")
            })?
            .into_iter()
            .map(|r| (r.get::<String, _>("sha"), r.get::<i64, _>("size")))
            .collect()
        } else {
            Vec::new()
        };

        if chunks.is_empty() {
            // Reused chunked content whose source version went in the meantime.
            if matches!(reused.get(sha), Some(Stored::Chunks { .. })) {
                rollback(&placed);
                cleanup_staging();
                return Err(blob_gone(sha));
            }
            let counted = if staged.contains_key(sha) {
                sqlx::query(
                    "INSERT INTO blobs (user_id, sha256, size_bytes, refcount)
                     VALUES (?,?,?,1)
                     ON CONFLICT(user_id, sha256) DO UPDATE SET refcount = refcount + 1",
                )
                .bind(&user_id)
                .bind(sha)
                .bind(size)
                .execute(&mut *tx)
                .await
            } else {
                // Not placed by this request: the row has to still be there. An
                // upsert would bring it back with no object behind it.
                sqlx::query(
                    "UPDATE blobs SET refcount = refcount + 1 WHERE user_id = ? AND sha256 = ?",
                )
                .bind(&user_id)
                .bind(sha)
                .execute(&mut *tx)
                .await
            }
            .map_err(|e| {
                rollback(&placed);
                cleanup_staging();
                fail(e, "reference-counting a blob")
            })?;
            if counted.rows_affected() != 1 {
                rollback(&placed);
                cleanup_staging();
                return Err(blob_gone(sha));
            }
            continue;
        }

        for (ordinal, (csha, csize)) in chunks.iter().enumerate() {
            sqlx::query(
                "INSERT INTO snapshot_file_chunks (snapshot_file_id, ordinal, chunk_sha256)
                 VALUES (?,?,?)",
            )
            .bind(&file_id)
            .bind(ordinal as i64)
            .bind(csha)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                rollback(&placed);
                cleanup_staging();
                fail(e, "recording a file's chunks")
            })?;
            let counted = if new_chunks.contains(csha) {
                sqlx::query(
                    "INSERT INTO chunks (user_id, sha256, size_bytes, refcount)
                     VALUES (?,?,?,1)
                     ON CONFLICT(user_id, sha256) DO UPDATE SET refcount = refcount + 1",
                )
                .bind(&user_id)
                .bind(csha)
                .bind(csize)
                .execute(&mut *tx)
                .await
            } else {
                sqlx::query(
                    "UPDATE chunks SET refcount = refcount + 1 WHERE user_id = ? AND sha256 = ?",
                )
                .bind(&user_id)
                .bind(csha)
                .execute(&mut *tx)
                .await
            }
            .map_err(|e| {
                rollback(&placed);
                cleanup_staging();
                fail(e, "reference-counting a chunk")
            })?;
            if counted.rows_affected() != 1 {
                rollback(&placed);
                cleanup_staging();
                return Err(blob_gone(csha));
            }
        }
    }

    sqlx::query("UPDATE saves SET latest_version_num=? WHERE id=?")
        .bind(new_version)
        .bind(&save_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            rollback(&placed);
            cleanup_staging();
            fail(e, "advancing the save head")
        })?;

    let new_used = used + new_bytes;
    sqlx::query("UPDATE users SET storage_used_bytes=? WHERE id=?")
        .bind(new_used)
        .bind(&user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            rollback(&placed);
            cleanup_staging();
            fail(e, "updating storage accounting")
        })?;

    let metadata = serde_json::json!({
        "save_id": save_id,
        "version_num": new_version,
        "files": file_count,
        "bytes": total_size,
        "new_bytes": new_bytes,
        "transport": "cas",
    })
    .to_string();
    sqlx::query(
        "INSERT INTO audit_log (id, user_id, event_type, entity_id, metadata)
         VALUES (?,?,'snapshot.created',?,?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&user_id)
    .bind(&snapshot_id)
    .bind(&metadata)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        rollback(&placed);
        cleanup_staging();
        fail(e, "the commit transaction")
    })?;

    if let Err(e) = tx.commit().await {
        warn!(error = %e, "cas: transaction commit failed");
        rollback(&placed);
        cleanup_staging();
        return Err(internal());
    }
    cleanup_staging();

    info!(
        user = %user.username,
        save_id = %save_id,
        version = new_version,
        files = file_count,
        bytes = total_size,
        new_bytes,
        uploaded_blobs = staged.len(),
        reused_blobs = reused.len(),
        "cas commit"
    );

    {
        let pool = state.pool.clone();
        let uid = user_id.clone();
        let sid = save_id.clone();
        tokio::spawn(async move {
            if let Err(e) = prune_over_version_cap(&pool, &uid, Some(&sid)).await {
                warn!(error = %e, save_id = %sid, "version-cap prune after commit failed");
            }
        });
    }

    state.events.publish(
        user.user_id,
        crate::routes::events::SaveEvent {
            save_id: save_id.clone(),
            version_num: new_version,
        },
    );

    // What the history row will say. After the commit and never fatal: the
    // version is stored, and a row that fails to get a label is cosmetic.
    let insight = match crate::insight::record_selfhosted(&state.pool, &save_id, new_version).await
    {
        Ok(i) => i,
        Err(e) => {
            warn!(error = %e, save_id = %save_id, version = new_version, "insight: not recorded");
            None
        }
    };

    Ok((
        StatusCode::CREATED,
        Json(Snapshot {
            id: snapshot_id,
            save_id: None,
            version_num: new_version,
            parent_version,
            device_name: body.device_name,
            notes: body.notes,
            total_size_bytes: total_size,
            file_count,
            is_pinned: false,
            pin_order: None,
            name: None,
            keeper: false,
            deleted_at: None,
            created_at: time::OffsetDateTime::now_utc(),
            insight,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoard_core::ids::Sha256 as Sha256Hex;
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::SqlitePool;
    use std::str::FromStr;

    fn sha(prefix: &str) -> String {
        let mut s = prefix.to_string();
        while s.len() < 64 {
            s.push('0');
        }
        s
    }

    fn file(path: &str, s: &str, size: i64) -> CasFile {
        CasFile {
            relative_path: path.into(),
            sha256: Sha256Hex::parse(s).unwrap(),
            size_bytes: size,
            modified_at: None,
        }
    }

    async fn mem_pool() -> SqlitePool {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .pragma("foreign_keys", "ON");
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    #[test]
    fn upload_ids_and_shas_are_gated_before_they_reach_a_path() {
        // Whatever gets interpolated into a path is validated first. Without
        // this, an `upload_id` with `..` writes outside `tmp/`.
        assert!(valid_upload_id(&Uuid::new_v4().to_string()));
        assert!(!valid_upload_id("../../etc"));
        assert!(!valid_upload_id(""));

        assert!(valid_sha256(&sha("ab")));
        assert!(!valid_sha256("../x"));
        assert!(!valid_sha256(&sha("AB")), "lowercase hexadecimal only");
        assert!(!valid_sha256("abc"), "longitud exacta");
    }

    #[test]
    fn a_repeated_content_is_negotiated_once() {
        let a = sha("aa");
        let b = sha("bb");
        let files = vec![
            file("save", &a, 10),
            file("save.bak", &a, 10),
            file("other", &b, 20),
        ];
        let u = unique_shas(&files);
        assert_eq!(u.len(), 2);
        assert_eq!(u[0], (a, 10));
        assert_eq!(u[1], (b, 20));
    }

    #[test]
    fn manifests_that_could_write_outside_the_snapshot_are_refused() {
        let s = sha("aa");
        assert!(validate_manifest(&[]).is_err(), "an empty manifest");
        assert!(validate_manifest(&[file("../escape", &s, 1)]).is_err());
        assert!(validate_manifest(&[file("/abs", &s, 1)]).is_err());
        assert!(validate_manifest(&[file("saves/a.sav", &s, 1)]).is_ok());
    }

    /// A blob with a row in `blobs` is recognised, and so is a chunked one even
    /// with no `blobs` row. That is the case which, if forgotten, would make a
    /// monolithic save upload whole on every copy.
    #[tokio::test]
    async fn stored_content_is_recognised_as_blob_or_as_chunks() {
        let pool = mem_pool().await;
        let whole = sha("aa");
        let chunked = sha("bb");
        let absent = sha("cc");
        let chunk1 = sha("c1");

        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES ('u1','user','x')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO games (slug, display_name) VALUES ('g','G')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO saves (id, user_id, game_slug, label, latest_version_num) VALUES ('sv','u1','g','default',1)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO snapshots (id, save_id, version_num, total_size_bytes, file_count) VALUES ('s1','sv',1,300,2)")
            .execute(&pool).await.unwrap();

        sqlx::query(
            "INSERT INTO blobs (user_id, sha256, size_bytes, refcount) VALUES ('u1',?,100,1)",
        )
        .bind(&whole)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO snapshot_files (id, snapshot_id, relative_path, size_bytes, sha256) VALUES ('f1','s1','a',100,?)")
            .bind(&whole).execute(&pool).await.unwrap();

        sqlx::query("INSERT INTO snapshot_files (id, snapshot_id, relative_path, size_bytes, sha256) VALUES ('f2','s1','big',200,?)")
            .bind(&chunked).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO snapshot_file_chunks (snapshot_file_id, ordinal, chunk_sha256) VALUES ('f2',0,?)")
            .bind(&chunk1).execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO chunks (user_id, sha256, size_bytes, refcount) VALUES ('u1',?,200,1)",
        )
        .bind(&chunk1)
        .execute(&pool)
        .await
        .unwrap();

        let got = stored_representation(&pool, "u1", &whole).await.unwrap();
        assert!(matches!(got, Some(Stored::Blob { size_bytes: 100 })));

        let got = stored_representation(&pool, "u1", &chunked).await.unwrap();
        match got {
            Some(Stored::Chunks {
                size_bytes,
                file_id,
            }) => {
                assert_eq!(size_bytes, 200);
                assert_eq!(file_id, "f2");
            }
            other => panic!("expected chunked, got {other:?}"),
        }

        assert!(stored_representation(&pool, "u1", &absent)
            .await
            .unwrap()
            .is_none());
        // Dedup does not cross accounts: another user does not see this content.
        assert!(stored_representation(&pool, "u2", &whole)
            .await
            .unwrap()
            .is_none());
    }
}
