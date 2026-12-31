//! `/v1/cloud/saves*`: upload and download flows for cloud-stored snapshots.

use crate::cloud::auth::CloudUser;
use crate::cloud::bandwidth;
use crate::cloud::blob_refs;
use crate::cloud::errors::CloudError;
use crate::cloud::loopguard;
use crate::cloud::plans::Plan;
use crate::cloud::quota;
use crate::cloud::r2;
use crate::cloud::state::CloudState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Json, Response},
    Extension,
};
use futures::{StreamExt, TryStreamExt};
use hoard_core::wire::{clean_version_name, reorder_top, VersionMarks, VersionOrigin};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

/// 409 response for a divergent (non-fast-forward) push. Carries the current
/// head so the client knows which version it must reconcile against, and the
/// canonical save id it must reconcile *as*.
///
/// The id matters as much as the version. Clients key saves by their own
/// device-local id; `resolve_save_row` accepts one that this server has never
/// seen and resolves it by `(user, game_slug, label)`. When that happens the
/// client is pushing against a row whose id it doesn't know, so it can't find
/// itself in the manifest afterwards: it looks itself up by the local id,
/// finds nothing, concludes there is nothing to pull, and parks the conflict
/// with no way out. Answering with the row we actually rejected against is
/// what lets it reconcile instead of stalling.
#[derive(Debug, Serialize)]
struct NonFastForwardResponse {
    error: &'static str,
    code: &'static str,
    head_version: i64,
    base_version: i64,
    /// The cloud's own id for the save this upload resolved to. Equal to the
    /// requested id in the common case; different when two devices track the
    /// same (game, label) under different local ids.
    save_id: String,
}

impl IntoResponse for NonFastForwardResponse {
    fn into_response(self) -> Response {
        (StatusCode::CONFLICT, Json(self)).into_response()
    }
}

/// 413 response for a single upload that exceeds the per-save cap. Wire
/// shape mirrors the 402 quota response so the client toast layer can
/// reuse one structured-error path.
#[derive(Debug, Serialize)]
struct SaveTooLargeResponse {
    error: &'static str,
    code: &'static str,
    plan: &'static str,
    limit_bytes: u64,
    actual_bytes: u64,
    upgrade_url: String,
}

impl IntoResponse for SaveTooLargeResponse {
    fn into_response(self) -> Response {
        (StatusCode::PAYLOAD_TOO_LARGE, Json(self)).into_response()
    }
}

#[derive(Debug, Serialize)]
pub struct UploadCommitOut {
    pub save_id: String,
    pub version_num: i64,
    pub committed: bool,
}

/// `POST /v1/cloud/saves` and `POST /v1/cloud/saves/{id}/versions/{n}/commit`,
/// the whole-archive upload. No client has called them since 07-06-2026 and
/// production holds no version they made in six months. They took the size
/// from the client, presigned an unconditional PUT, and `download` served the
/// version before it was ever committed: declare one byte, store five
/// gigabytes, never pay for it. An old build gets a reason instead of a 404.
pub async fn legacy_upload_gone() -> Response {
    (
        StatusCode::GONE,
        Json(serde_json::json!({
            "error": "this upload path is gone, update Hoard",
            "code": "update_required",
        })),
    )
        .into_response()
}

// ===========================================================================
// Content-addressed (per-file SHA dedup) upload + download.
//
// The client declares a manifest of (relative_path, sha256, size). The server
// answers which whole-file blobs it doesn't already have; the client PUTs only
// those to R2 (one object per blob, keyed by SHA), then commits. Bytes shared
// with a previous version, even most of a 600 MB save the game rewrote in place,
// are never re-uploaded.
// ===========================================================================

/// One file in a content-addressed manifest.
///
/// Constructible from tests (`orphaned_cursor`), which build manifests to check
/// what a push does and does not cover.
#[derive(Debug, Deserialize)]
pub struct CasFileEntry {
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: i64,
    /// Source file mtime (unix seconds), preserved on restore. Optional.
    #[serde(default)]
    pub modified_at: Option<i64>,
}

/// Under both of these a blocked save's push goes through. An install is
/// thousands of files or gigabytes and a save folder is neither, so the same
/// save syncs again on its own once it is pointed at its real folder.
const BLOCKED_INSTALL_MIN_FILES: usize = 1_000;
const BLOCKED_INSTALL_MIN_BYTES: i64 = 1 << 30;

/// Whether `cloud.blocked_saves` turns this push away.
///
/// The list is for installs someone tracked by hand and keeps pushing. An
/// attempt that never commits leaves its blobs without a `cloud_blobs` row,
/// so the next `cas_init` mints every PUT again. In oct-2026 one account had
/// nine of them in flight, 50,375 blobs and 59 GB a pass, and 34,193 objects
/// in its prefix against 8,321 rows.
pub fn blocked_install(blocked_saves: &str, save_id: &str, files: &[CasFileEntry]) -> bool {
    let listed = blocked_saves.split(',').any(|id| {
        let id = id.trim();
        !id.is_empty() && id == save_id
    });
    if !listed {
        return false;
    }
    let bytes: i64 = files.iter().map(|f| f.size_bytes.max(0)).sum();
    files.len() >= BLOCKED_INSTALL_MIN_FILES || bytes >= BLOCKED_INSTALL_MIN_BYTES
}

/// Whether a save `user` creates now starts with the cap its app asks for:
/// anyone's once `cloud.save_version_cap_default` is on, and before that only
/// the accounts in `cloud.save_version_cap_users`.
pub fn caps_new_saves(cloud: &crate::config::CloudConfig, user: Uuid) -> bool {
    cloud.save_version_cap_default
        || cloud
            .save_version_cap_users
            .split(',')
            .any(|id| id.trim().parse::<Uuid>().is_ok_and(|id| id == user))
}

/// Answered as an archived game on purpose: it is the refusal every shipped
/// client settles quietly, with no retry and no red row, until the folder
/// changes. A new code would land in their generic failure path instead.
fn refuse_blocked_install(user_id: Uuid, body: &CasInit) -> CloudError {
    tracing::info!(
        %user_id,
        save_id = %body.save_id,
        game_slug = %body.game_slug,
        files = body.files.len(),
        "cas_init: refused, the folder is a blocked install"
    );
    CloudError::ForbiddenCode {
        code: "save_archived",
        message: "this folder is the game's install, not its saves",
    }
}

/// Body for `POST /v1/cloud/saves/cas`. Same intent as [`UploadInit`] but
/// carries the per-file manifest instead of a single archive size.
#[derive(Debug, Deserialize)]
pub struct CasInit {
    pub save_id: String,
    pub game_slug: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub backup_only: bool,
    #[serde(default)]
    pub base_version: Option<i64>,
    pub files: Vec<CasFileEntry>,
    /// Files the client could send as a patch: the new content's sha and the
    /// whole copy it holds to patch against.
    #[serde(default)]
    pub patch_from: Vec<PatchFrom>,
    /// Missing JPEG shas the client can upload transcoded as `lepton-jpeg`.
    #[serde(default)]
    pub lepton_shas: Vec<String>,
    /// Missing blob shas the client can upload encoded as `hoard-v3`.
    #[serde(default)]
    pub v3_shas: Vec<String>,
    /// The client sends the headers a link comes with and reads a 412 as "the
    /// bytes are already there", so its PUT links can be conditional (see
    /// `R2Store::presign_put`). Older clients omit it and get the old links,
    /// until `cloud.require_conditional_put` turns them away.
    #[serde(default)]
    pub conditional_put: bool,
    /// The cap on automatic versions a save this upload creates starts with,
    /// as the app chose it (0076). Older apps send none: they could neither
    /// show the cap nor lift it.
    #[serde(default)]
    pub initial_version_cap: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchFrom {
    pub sha256: String,
    pub base: String,
}

/// A blob the server doesn't have yet, so the client must PUT it.
#[derive(Debug, Serialize)]
pub struct CasMissingBlob {
    pub sha256: String,
    pub size_bytes: i64,
    pub r2_key: String,
    pub upload: r2::PresignedUrl,
    /// Where it may go instead as a patch against `base`, a link per encoding
    /// (see `r2::key_for_patch`). Only for an account allowed to send patches,
    /// and a base still held whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<PatchUpload>,
    /// Dedicated presigned PUT for a `lepton-jpeg` blob when the account's
    /// active devices all decode it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lepton_upload: Option<r2::PresignedUrl>,
    /// Dedicated presigned PUT for a `hoard-v3` standalone blob when every
    /// active device on the account supports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v3_upload: Option<r2::PresignedUrl>,
}

#[derive(Debug, Serialize)]
pub struct PatchUpload {
    pub base: String,
    pub upload: r2::PresignedUrl,
    pub inflated_upload: r2::PresignedUrl,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inflated_v2_upload: Option<r2::PresignedUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v3_upload: Option<r2::PresignedUrl>,
}

#[derive(Debug, Serialize)]
pub struct CasInitOut {
    /// Canonical cloud save id. May differ from the id the client sent when
    /// (user, game_slug, label) already resolves to another save, so the client
    /// must use this id for the commit URL and re-key its local state.
    pub save_id: String,
    pub version_num: i64,
    /// Which upload this is. The commit sends it back: the number above is
    /// taken again by the next `cas_init` if this one never closes.
    pub upload_id: i64,
    /// Blobs the client must upload. The full file set is whatever it declared
    /// in `files`; everything not listed here is already stored server-side.
    pub missing: Vec<CasMissingBlob>,
    pub quota: quota::QuotaInfo,
}

pub async fn cas_init(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Json(body): Json<CasInit>,
) -> Result<Response, CloudError> {
    if body.files.is_empty() {
        return Err(CloudError::BadRequest("empty manifest".into()));
    }
    // Every content hash is interpolated into an R2 key and stored verbatim,
    // reject anything that isn't a canonical sha256 before it gets that far.
    if let Some(bad) = body.files.iter().find(|f| !r2::is_valid_sha256(&f.sha256)) {
        return Err(CloudError::BadRequest(format!(
            "invalid sha256 in manifest: {:?}",
            bad.sha256
        )));
    }

    // Don't accept uploads for a game the user archived: it would revive the
    // frozen blobs and re-inflate the quota. The client stops retrying on this.
    crate::cloud::archive::ensure_not_archived(&state, user.user_id, &body.save_id).await?;

    let blocked_saves = state
        .config
        .cloud
        .as_ref()
        .map_or("", |c| c.blocked_saves.as_str());
    if blocked_install(blocked_saves, &body.save_id, &body.files) {
        return Err(refuse_blocked_install(user.user_id, &body));
    }

    let require_conditional = state
        .config
        .cloud
        .as_ref()
        .is_some_and(|c| c.require_conditional_put);
    if require_conditional && !body.conditional_put {
        tracing::info!(
            user_id = %user.user_id,
            save_id = %body.save_id,
            "cas_init: refused, the client can't take conditional PUT links"
        );
        return Ok((
            StatusCode::UPGRADE_REQUIRED,
            Json(serde_json::json!({
                "error": "uploading needs a newer Hoard",
                "code": "update_required",
            })),
        )
            .into_response());
    }

    let (plan, max_save_size_bytes) = match save_limits_for_user(&state, user.user_id).await? {
        Some(p) => p,
        None => return Err(CloudError::NotFound("no profile")),
    };
    let mut limits = plan.limits();
    limits.max_save_size_bytes = max_save_size_bytes;

    // Dedup the manifest down to unique (sha -> size). Then find which of those
    // the user already has stored, so we only charge bandwidth and storage for,
    // and only presign, the genuinely new bytes.
    let mut unique: BTreeMap<String, i64> = BTreeMap::new();
    for f in &body.files {
        unique
            .entry(f.sha256.clone())
            .or_insert(f.size_bytes.max(0));
    }
    let all_shas: Vec<&str> = unique.keys().map(String::as_str).collect();
    let held: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT encode(sha256, 'hex'), size_bytes FROM cloud_blobs
              WHERE user_id = $1
                AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user.user_id)
    .bind(&all_shas)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .collect();
    let existing: std::collections::HashSet<String> = held.keys().cloned().collect();

    // Logical save size = sum of all file sizes. Drives the per-save cap. A file
    // the account already holds counts at the size it was stored with, not the
    // one claimed now: listing a stored gigabyte as one byte would otherwise
    // put any amount of it in the one save the cap is meant to bound.
    let logical_size = body
        .files
        .iter()
        .try_fold(0i64, |sum, f| {
            sum.checked_add(held.get(&f.sha256).copied().unwrap_or(f.size_bytes).max(0))
        })
        .ok_or_else(|| CloudError::BadRequest("manifest sizes overflow".into()))?;
    if logical_size as u64 > limits.max_save_size_bytes {
        let upgrade_url = state
            .config
            .cloud
            .as_ref()
            .map(|c| c.upgrade_url.clone())
            .unwrap_or_else(crate::config::default_upgrade_url);
        log_sync_block(
            &state,
            user.user_id,
            "save_too_large",
            &body.save_id,
            Some(body.game_slug.as_str()),
            logical_size as u64,
        )
        .await;
        return Ok(SaveTooLargeResponse {
            error: "save exceeds per-save size limit",
            code: "save_too_large",
            plan: plan.as_str(),
            limit_bytes: limits.max_save_size_bytes,
            actual_bytes: logical_size as u64,
            upgrade_url,
        }
        .into_response());
    }

    let missing_shas: Vec<(&String, &i64)> = unique
        .iter()
        .filter(|(sha, _)| !existing.contains(*sha))
        .collect();
    let new_bytes = missing_shas
        .iter()
        .try_fold(0u64, |sum, (_, sz)| sum.checked_add(**sz as u64))
        .ok_or_else(|| CloudError::BadRequest("manifest sizes overflow".into()))?;

    // Bandwidth + storage are charged only on the bytes we'll actually move
    // and persist. A save rewritten in place with 10 MB of real change costs
    // 10 MB here, not 600 MB.
    if let Err(resp) = bandwidth::check(&state, user.user_id, new_bytes, &limits).await {
        tracing::warn!(
            user_id = %user.user_id,
            requested_save_id = %body.save_id,
            game_slug = %body.game_slug,
            new_bytes,
            "cas_init: rejected by bandwidth window"
        );
        log_sync_block(
            &state,
            user.user_id,
            "bandwidth_block",
            &body.save_id,
            Some(&body.game_slug),
            new_bytes,
        )
        .await;
        return Ok(resp);
    }
    let info = match quota::check_storage(
        &state,
        user.user_id,
        &body.game_slug,
        &body.save_id,
        new_bytes,
    )
    .await
    {
        Ok(i) => i,
        Err(resp) => {
            tracing::warn!(
                user_id = %user.user_id,
                requested_save_id = %body.save_id,
                game_slug = %body.game_slug,
                new_bytes,
                "cas_init: rejected by storage quota"
            );
            return Ok(paced_quota_reject(
                &state,
                user.user_id,
                &body.save_id,
                Some(&body.game_slug),
                new_bytes,
                resp,
            )
            .await);
        }
    };

    // Ensure the saves row exists (same UPSERT semantics as the archive path).
    //
    // Everything from here to the manifest insert runs in one transaction, and
    // `resolve_save_row` has to run *inside* it: its UPDATE takes the row lock
    // on the saves row, held until commit, and that is what serializes
    // concurrent cas_inits for the same save. Without the lock two requests read
    // the same head and the second INSERT into save_versions dies on the
    // (save_id, version_num) unique constraint: the "db_error" bursts when
    // several devices or sweeps fire at once.
    let mut tx = state.pool.begin().await?;
    // A save this upload creates starts with the cap its app asked for, once
    // `caps_new_saves` says so. Only a new row takes it; every device reads
    // the stored one afterwards, whatever its own app would pick.
    let default_cap = state
        .config
        .cloud
        .as_ref()
        .is_some_and(|c| caps_new_saves(c, user.user_id))
        .then_some(body.initial_version_cap)
        .flatten()
        .filter(|n| (1..=10_000).contains(n))
        .map(|n| n as i32);
    let save_row = resolve_save_row(
        &mut tx,
        &body.save_id,
        user.user_id,
        &body.game_slug,
        &body.label,
        body.backup_only,
        default_cap,
    )
    .await?;
    let head = save_row.1;
    // The same list again under the canonical id, for a device whose local id
    // never matched the row. Dropping `tx` rolls back what the resolve touched.
    if save_row.0 != body.save_id && blocked_install(blocked_saves, &save_row.0, &body.files) {
        return Err(refuse_blocked_install(user.user_id, &body));
    }

    // The client keys saves by its own device-local id; the server keys by
    // (user, game_slug, label). When two devices track the same game with
    // different local ids they resolve to one cloud save here, so log it loudly,
    // it's the usual root cause of "another device is ahead" upload failures.
    if save_row.0 != body.save_id {
        tracing::warn!(
            requested_save_id = %body.save_id,
            canonical_save_id = %save_row.0,
            game_slug = %body.game_slug,
            client_label = body.label.as_deref().unwrap_or("default"),
            head_version = head,
            "cas_init: save id divergence — client save_id resolved to a different cloud save (cross-device collision)"
        );
    }

    tracing::info!(
        user_id = %user.user_id,
        save_id = %save_row.0,
        game_slug = %body.game_slug,
        files = body.files.len(),
        unique_blobs = unique.len(),
        missing_blobs = missing_shas.len(),
        new_bytes,
        head_version = head,
        base_version = ?body.base_version,
        "cas_init: request"
    );

    // An automatic copy of what the head already holds is answered with the head.
    // The commit that follows finds it closed and says yes, so every app out there
    // ends up knowing it is on that version. The ones that forgot what they had
    // uploaded gave 546 versions to 135 people in December, with nothing new in
    // them, and some of those pushed a real one out of a capped history. A copy
    // the user asked for is still theirs to have.
    let automatic = !VersionOrigin::from_note(body.notes.as_deref()).is_deliberate();
    if automatic && missing_shas.is_empty() {
        if let Some(upload_id) =
            version_holding(&mut tx, &save_row.0, head, logical_size, &body.files).await?
        {
            tx.commit().await?;
            tracing::info!(
                save_id = %save_row.0,
                version_num = head,
                base_version = ?body.base_version,
                "cas_init: the head already holds this, no new version"
            );
            return Ok(Json(CasInitOut {
                save_id: save_row.0,
                version_num: head,
                upload_id,
                missing: Vec::new(),
                quota: info,
            })
            .into_response());
        }
    }

    // No base means a null local cursor, which against a save with history is
    // the least trustworthy upload there is; see the same check on the archive
    // path for the incident. Treated as base 0: fine on a first upload, a
    // non-fast-forward against anything else.
    let base = body.base_version.unwrap_or(0);
    // An empty row is the one mismatch that isn't a divergence; see
    // `save_has_no_history`. It reads the versions inside the same transaction
    // that holds the row lock, so a sibling push can't land one in between.
    let orphaned_cursor = base != head && save_has_no_history(&mut tx, &save_row.0, head).await?;
    if orphaned_cursor {
        tracing::warn!(
            user_id = %user.user_id,
            save_id = %save_row.0,
            requested_save_id = %body.save_id,
            game_slug = %body.game_slug,
            base_version = base,
            "cas_init: client cursor outlived the save's history, starting it again"
        );
    }
    // The other way a mismatched base is harmless: the push already contains
    // every file the head has, so nothing of the head's can be lost by writing
    // the next version from it.
    let covers_head = base != head
        && !orphaned_cursor
        && manifest_covers_head(&mut tx, &save_row.0, head, &body.files).await?;
    if covers_head {
        tracing::warn!(
            user_id = %user.user_id,
            save_id = %save_row.0,
            game_slug = %body.game_slug,
            head_version = head,
            base_version = base,
            "cas_init: base diverged but the manifest contains the whole head — fast-forwarding it"
        );
    }
    if base != head && !orphaned_cursor && !covers_head {
        tracing::warn!(
            save_id = %save_row.0,
            requested_save_id = %body.save_id,
            head_version = head,
            base_version = base,
            had_base = body.base_version.is_some(),
            "cas_init: rejected non_fast_forward"
        );
        return Ok(NonFastForwardResponse {
            error: "non-fast-forward: another device advanced this save since your base version",
            code: "non_fast_forward",
            head_version: head,
            base_version: base,
            save_id: save_row.0.clone(),
        }
        .into_response());
    }

    let next_version = next_version_num(&mut tx, &save_row.0, head, orphaned_cursor, base).await?;
    let parent_version: Option<i64> = (head > 0).then_some(head);

    // What the attempt we are about to discard had already promised. Read it
    // before the delete, because those rows are the only record that its blobs
    // exist: once they cascade away, an object uploaded under the old manifest
    // and dropped from the new one is unreachable, and no sweep looks for bytes
    // the database never mentions. Cleaned up after the commit.
    let stale_shas: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT encode(e.sha256, 'hex')
           FROM version_files vf
           JOIN file_entries e ON e.id = vf.entry_id
           JOIN save_versions v ON v.id = vf.version_id
          WHERE v.save_id = $1 AND v.version_num = $2 AND v.sha256 = ''",
    )
    .bind(&save_row.0)
    .bind(next_version)
    .fetch_all(&mut *tx)
    .await?;

    // Replace any stale pending row at this version (an earlier init that never
    // committed). Its manifest rows cascade away with it.
    sqlx::query(
        "DELETE FROM save_versions WHERE save_id = $1 AND version_num = $2 AND sha256 = ''",
    )
    .bind(&save_row.0)
    .bind(next_version)
    .execute(&mut *tx)
    .await?;

    // Pending content-addressed version. sha256 = '' until commit; r2_key is
    // unused (blobs carry their own keys). The storage trigger skips
    // content_addressed rows, so this charges nothing; blobs do, at commit.
    let (version_id,): (i64,) = sqlx::query_as(
        r#"
        INSERT INTO save_versions
            (save_id, version_num, size_bytes, sha256, r2_key, notes, parent_version, file_count, content_addressed, device_name)
        VALUES ($1, $2, $3, '', '', $4, $5, $6, TRUE, $7)
        RETURNING id
        "#,
    )
    .bind(&save_row.0)
    .bind(next_version)
    .bind(logical_size)
    .bind(body.notes.as_deref())
    .bind(parent_version)
    .bind(body.files.len() as i64)
    .bind(body.device_name.as_deref())
    .fetch_one(&mut *tx)
    .await?;

    // Record the manifest in one round-trip via UNNEST. Borrowed, not copied:
    // on an 81,279-file push each copy was another 7 MB.
    let paths: Vec<&str> = body
        .files
        .iter()
        .map(|f| f.relative_path.as_str())
        .collect();
    let shas: Vec<&str> = body.files.iter().map(|f| f.sha256.as_str()).collect();
    let sizes: Vec<i64> = body.files.iter().map(|f| f.size_bytes.max(0)).collect();
    let mtimes: Vec<Option<i64>> = body.files.iter().map(|f| f.modified_at).collect();

    // The catalogue key has no size in it, so an entry keeps the first one it was
    // ever given. 1.3.1 on Windows declared the stale size of a file the game held
    // open: the commit refused it, the entry stayed, and every retry met the same
    // refusal, even from the 2.0 that declares it right (714 for one file in three
    // days, Dec 2026). Only while no finished version uses the entry: its size is
    // part of that version's digest and what a restore goes by.
    //
    // Not `ON CONFLICT DO UPDATE` below, which locks every row it meets, changed or
    // not: 81,279 row writes to upload one file.
    let resized = sqlx::query(
        r#"
        UPDATE file_entries e
           SET size_bytes = i.z
          FROM UNNEST($2::text[], $3::text[], $4::bigint[]) AS i(p, s, z)
         WHERE e.save_id = $1
           AND e.relative_path = i.p
           AND e.sha256 = decode(i.s, 'hex')
           AND e.size_bytes <> i.z
           AND NOT EXISTS (SELECT 1
                             FROM version_files vf
                             JOIN save_versions v ON v.id = vf.version_id
                            WHERE vf.entry_id = e.id AND v.sha256 <> '')
        "#,
    )
    .bind(&save_row.0)
    .bind(&paths)
    .bind(&shas)
    .bind(&sizes)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if resized > 0 {
        tracing::info!(
            save_id = %save_row.0,
            entries = resized,
            "cas_init: corrected sizes left by an upload that never finished"
        );
    }

    // The interned tables are the manifest (phase 3): the catalogue holds each
    // distinct (path, sha) once and the version keeps a reference per file, so
    // a version that changes one file stops copying the other thousand.
    //
    // One statement, because the entry ids have to exist before the references
    // can point at them. `ins` returns only the rows it actually inserted, and
    // the `file_entries` join sees the table as it was when the statement
    // began, so the COALESCE takes whichever side has the id: freshly inserted,
    // or already in the catalogue from an earlier version.
    sqlx::query(
        r#"
        WITH input AS (
            SELECT p, decode(s, 'hex') AS sha, z, m
              FROM UNNEST($2::text[], $3::text[], $4::bigint[], $5::bigint[]) AS t(p, s, z, m)
        ),
        ins AS (
            INSERT INTO file_entries (save_id, relative_path, sha256, size_bytes)
            SELECT $1, p, sha, z FROM input
            ON CONFLICT (save_id, relative_path, sha256) DO NOTHING
            RETURNING id, relative_path, sha256
        )
        INSERT INTO version_files (version_id, entry_id, modified_at)
        SELECT $6, COALESCE(ins.id, fe.id), i.m
          FROM input i
          LEFT JOIN ins ON ins.relative_path = i.p AND ins.sha256 = i.sha
          LEFT JOIN file_entries fe
                 ON fe.save_id = $1 AND fe.relative_path = i.p AND fe.sha256 = i.sha
         WHERE COALESCE(ins.id, fe.id) IS NOT NULL
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(&save_row.0)
    .bind(&paths)
    .bind(&shas)
    .bind(&sizes)
    .bind(&mtimes)
    .bind(version_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    // Now that the new manifest is durable, drop what the abandoned attempt
    // left behind. After the commit on purpose: an R2 delete inside a
    // transaction that later rolls back takes bytes the surviving rows still
    // need.
    if !stale_shas.is_empty() {
        collect_abandoned_blobs(&state, user.user_id, &stale_shas, &body.files).await;
    }
    // A conditional link won't write over anything, and that includes what the
    // attempt being replaced left at a key this one wants again. Those bytes
    // can be wrong: an older client that saw the file change mid-upload
    // aborted *after* its PUT and counted on the next attempt overwriting it,
    // which is the ordinary autosave rotation (`save` to `save.bak`) handing
    // the old sha to a file that was the new content. Cleared here, the retry
    // writes them fresh instead of being told they are already stored.
    if body.conditional_put {
        let again: Vec<String> = stale_shas
            .iter()
            .filter(|s| unique.contains_key(*s) && !existing.contains(*s))
            .cloned()
            .collect();
        clear_unowned_blobs(&state, user.user_id, &again).await;
    }

    let (patches, lepton_urls, v3_urls) = offer_variants(
        &state,
        user.user_id,
        &body.patch_from,
        &body.lepton_shas,
        &body.v3_shas,
        body.conditional_put,
        |sha| unique.contains_key(sha) && !existing.contains(sha),
    )
    .await?;
    let missing: Vec<(String, i64)> = missing_shas
        .into_iter()
        .map(|(sha, size)| (sha.clone(), *size))
        .collect();

    tracing::info!(
        save_id = %save_row.0,
        version_num = next_version,
        missing_blobs = missing.len(),
        new_bytes,
        "cas_init: accepted — presigned PUTs minted"
    );

    let out = CasInitOut {
        save_id: save_row.0,
        version_num: next_version,
        upload_id: version_id,
        missing: Vec::new(),
        quota: info,
    };
    init_answer(
        state,
        user.user_id,
        out,
        missing,
        patches,
        lepton_urls,
        v3_urls,
        body.conditional_put,
    )
    .await
}

/// Above this many missing blobs the answer to `cas_init` is streamed.
///
/// A presigned PUT is about a kilobyte, and building the whole list and then
/// its JSON holds both at once. On 2026-11-16 a first push of a Project Zomboid
/// save, 81,279 files and 247 MB (every map chunk is a file of its own), needed
/// some 150 MB for that on a 256 MB machine: the kernel killed the server nine
/// times in 80 minutes, once per retry of that one client, and every kill
/// dropped every request in flight for everybody else. Streamed, the links are
/// minted a chunk at a time and only the chunk is ever in memory. Below the
/// line nothing changes: the same JSON, with its length, in one piece.
const STREAM_MISSING_ABOVE: usize = 1_000;

/// Links minted per chunk of a streamed answer.
const MINT_CHUNK: usize = 256;

/// The answer to `cas_init`: `out`, whose `missing` comes in empty, with a
/// presigned PUT per blob in the order given and the patch offered for it, if
/// any.
#[allow(clippy::too_many_arguments)]
async fn init_answer(
    state: CloudState,
    user_id: Uuid,
    mut out: CasInitOut,
    missing: Vec<(String, i64)>,
    mut patches: HashMap<String, PatchUpload>,
    mut lepton_urls: HashMap<String, r2::PresignedUrl>,
    mut v3_urls: HashMap<String, r2::PresignedUrl>,
    conditional: bool,
) -> Result<Response, CloudError> {
    if missing.len() <= STREAM_MISSING_ABOVE {
        for (sha256, size_bytes) in missing {
            let patch = patches.remove(&sha256);
            let lepton_upload = lepton_urls.remove(&sha256);
            let v3_upload = v3_urls.remove(&sha256);
            out.missing.push(
                mint_missing(
                    &state,
                    user_id,
                    sha256,
                    size_bytes,
                    patch,
                    lepton_upload,
                    v3_upload,
                    conditional,
                )
                .await
                .map_err(CloudError::Internal)?,
            );
        }
        return Ok(Json(out).into_response());
    }

    // The envelope is serialized whole with an empty list and cut where the
    // list goes, so a field added to `CasInitOut` reaches both paths. The cut
    // can only land on the key: inside a JSON string every `"` is escaped, so
    // no value can contain `"missing":[]`.
    let envelope = serde_json::to_string(&out).map_err(|e| CloudError::Internal(e.into()))?;
    let Some((open, close)) = envelope.split_once(r#""missing":[]"#) else {
        return Err(CloudError::Internal(anyhow::anyhow!(
            "cas_init: no missing list in {envelope}"
        )));
    };
    let open = bytes::Bytes::from(format!(r#"{open}"missing":["#));
    let close = bytes::Bytes::from(format!("]{close}"));

    let mut rest = missing.into_iter();
    let chunks = std::iter::from_fn(move || {
        let chunk: Vec<_> = rest
            .by_ref()
            .take(MINT_CHUNK)
            .map(|(sha, size)| {
                let patch = patches.remove(&sha);
                let lepton = lepton_urls.remove(&sha);
                let v3 = v3_urls.remove(&sha);
                (sha, size, patch, lepton, v3)
            })
            .collect();
        (!chunk.is_empty()).then_some(chunk)
    });
    let items = futures::stream::iter(chunks.enumerate()).then(move |(n, chunk)| {
        let state = state.clone();
        async move {
            let mut buf = Vec::with_capacity(chunk.len() * 1024);
            for (i, (sha256, size_bytes, patch, lepton, v3)) in chunk.into_iter().enumerate() {
                let blob = mint_missing(
                    &state,
                    user_id,
                    sha256,
                    size_bytes,
                    patch,
                    lepton,
                    v3,
                    conditional,
                )
                .await?;
                if n > 0 || i > 0 {
                    buf.push(b',');
                }
                serde_json::to_writer(&mut buf, &blob)?;
            }
            Ok::<_, anyhow::Error>(bytes::Bytes::from(buf))
        }
    });
    // A failure past the first byte can't become an error status any more. The
    // body is cut short instead, the client fails to parse it and retries, as
    // it would a dropped connection.
    let items = items.inspect_err(move |e| {
        tracing::warn!(error = %e, %user_id, "cas_init: streamed answer cut short");
    });
    let body = futures::stream::once(async move { Ok::<_, anyhow::Error>(open) })
        .chain(items)
        .chain(futures::stream::once(async move { Ok(close) }));
    Ok((
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        axum::body::Body::from_stream(body),
    )
        .into_response())
}

#[allow(clippy::too_many_arguments)]
async fn mint_missing(
    state: &CloudState,
    user_id: Uuid,
    sha256: String,
    size_bytes: i64,
    patch: Option<PatchUpload>,
    lepton_upload: Option<r2::PresignedUrl>,
    v3_upload: Option<r2::PresignedUrl>,
    conditional: bool,
) -> anyhow::Result<CasMissingBlob> {
    let r2_key = r2::key_for_blob(user_id, &sha256);
    let upload = state
        .storage
        .presign_put(&r2_key, None, conditional)
        .await?;
    Ok(CasMissingBlob {
        sha256,
        size_bytes,
        r2_key,
        upload,
        patch,
        lepton_upload,
        v3_upload,
    })
}

/// Patch, lepton-jpeg, and hoard-v3 presigned PUT links for missing blobs when
/// every active device on the account supports the corresponding encoding.
#[allow(clippy::type_complexity)]
async fn offer_variants(
    state: &CloudState,
    user_id: Uuid,
    patch_from: &[PatchFrom],
    lepton_shas: &[String],
    v3_shas: &[String],
    conditional: bool,
    is_missing: impl Fn(&str) -> bool,
) -> Result<
    (
        HashMap<String, PatchUpload>,
        HashMap<String, r2::PresignedUrl>,
        HashMap<String, r2::PresignedUrl>,
    ),
    CloudError,
> {
    let mut patch_offers = HashMap::new();
    let mut lepton_offers = HashMap::new();
    let mut v3_offers = HashMap::new();
    let wanted_patches: HashMap<&str, &str> = patch_from
        .iter()
        .filter(|p| {
            r2::is_valid_sha256(&p.sha256)
                && r2::is_valid_sha256(&p.base)
                && p.base != p.sha256
                && is_missing(&p.sha256)
        })
        .take(MAX_PATCH_BASES)
        .map(|p| (p.sha256.as_str(), p.base.as_str()))
        .collect();
    let wanted_lepton: Vec<&str> = lepton_shas
        .iter()
        .map(String::as_str)
        .filter(|s| r2::is_valid_sha256(s) && is_missing(s))
        .take(MAX_PATCH_BASES)
        .collect();
    let wanted_v3: Vec<&str> = v3_shas
        .iter()
        .map(String::as_str)
        .filter(|s| r2::is_valid_sha256(s) && is_missing(s))
        .take(MAX_PATCH_BASES)
        .collect();
    if wanted_patches.is_empty() && wanted_lepton.is_empty() && wanted_v3.is_empty() {
        return Ok((patch_offers, lepton_offers, v3_offers));
    }

    let codecs = match crate::cloud::patches::account_codecs(state, user_id).await {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(error = %e, %user_id, "cas_init: codec check unavailable, uploading whole");
            return Ok((patch_offers, lepton_offers, v3_offers));
        }
    };

    if !wanted_patches.is_empty() && codecs.contains(crate::patch::ENCODING) {
        let mut bases: Vec<String> = wanted_patches.values().map(|b| b.to_string()).collect();
        bases.sort();
        bases.dedup();
        let allow_v2 = codecs.contains(crate::patch::INFLATED_V2);
        let allow_v3_patch = codecs.contains(crate::patch::V3_PATCH);
        let held = async {
            let mut conn = state.pool.acquire().await?;
            crate::cloud::patches::valid_bases(&mut conn, user_id, &bases, false, allow_v3_patch)
                .await
        }
        .await;
        let held: HashMap<String, Option<String>> = match held {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(error = %e, %user_id, "cas_init: patch bases unavailable, uploading whole");
                HashMap::new()
            }
        };
        for (sha, base) in wanted_patches {
            let Some(base_enc) = held.get(base) else {
                continue;
            };
            let base_is_encoded = base_enc.as_deref().is_some_and(|e| {
                e == crate::patch::V3_STANDALONE || e == crate::patch::LEPTON_JPEG
            });
            if base_is_encoded && !allow_v3_patch {
                continue;
            }
            let upload = state
                .storage
                .presign_put(
                    &r2::key_for_patch_tag(user_id, sha, base, r2::VariantTag::ZstdPatch),
                    None,
                    conditional,
                )
                .await
                .map_err(CloudError::Internal)?;
            let inflated_upload = state
                .storage
                .presign_put(
                    &r2::key_for_patch_tag(user_id, sha, base, r2::VariantTag::InflatedV1),
                    None,
                    conditional,
                )
                .await
                .map_err(CloudError::Internal)?;
            let inflated_v2_upload = if allow_v2 && !base_is_encoded {
                Some(
                    state
                        .storage
                        .presign_put(
                            &r2::key_for_patch_tag(user_id, sha, base, r2::VariantTag::InflatedV2),
                            None,
                            conditional,
                        )
                        .await
                        .map_err(CloudError::Internal)?,
                )
            } else {
                None
            };
            let v3_upload = if allow_v3_patch {
                Some(
                    state
                        .storage
                        .presign_put(
                            &r2::key_for_patch_tag(user_id, sha, base, r2::VariantTag::V3Patch),
                            None,
                            conditional,
                        )
                        .await
                        .map_err(CloudError::Internal)?,
                )
            } else {
                None
            };
            patch_offers.insert(
                sha.to_string(),
                PatchUpload {
                    base: base.to_string(),
                    upload,
                    inflated_upload,
                    inflated_v2_upload,
                    v3_upload,
                },
            );
        }
    }

    if !wanted_lepton.is_empty() && codecs.contains(crate::patch::LEPTON_JPEG) {
        for sha in wanted_lepton {
            if lepton_offers.contains_key(sha) {
                continue;
            }
            let url = state
                .storage
                .presign_put(&r2::key_for_lepton(user_id, sha), None, conditional)
                .await
                .map_err(CloudError::Internal)?;
            lepton_offers.insert(sha.to_string(), url);
        }
    }

    if !wanted_v3.is_empty() && codecs.contains(crate::patch::V3_STANDALONE) {
        for sha in wanted_v3 {
            if v3_offers.contains_key(sha) || lepton_offers.contains_key(sha) {
                continue;
            }
            let url = state
                .storage
                .presign_put(&r2::key_for_v3(user_id, sha), None, conditional)
                .await
                .map_err(CloudError::Internal)?;
            v3_offers.insert(sha.to_string(), url);
        }
    }

    Ok((patch_offers, lepton_offers, v3_offers))
}

/// `POST /v1/cloud/saves/{save_id}/versions/{version}/cas/commit`: finalize a
/// content-addressed upload. Verifies each new blob landed in R2, bumps blob
/// refcounts (storage is charged on a blob's first reference), stamps the
/// version's manifest digest and advances the save head. Idempotent and
/// race-safe: the commit is claimed with a guarded `sha256 = ''` update.
/// R2 round trips kept in flight while a commit verifies and cleans up its
/// blobs. Each one is a bodyless request, so the ceiling here is R2's appetite
/// for concurrent connections rather than this machine's 512 MB.
const BLOB_CONCURRENCY: usize = 32;

/// What one blob costs its owner, and what of it is worth recording.
///
/// Returns the bytes to charge and, for a compressed upload, the bytes actually
/// sitting in the bucket.
///
/// What gets charged is the *raw* size, always. That is deliberate and it
/// predates client-side compression: a user's quota is the size of their saves,
/// not a number that moves with how well a given game happens to compress. The
/// server's own sweep has never given quota back either.
///
/// For a raw upload the two sizes are the same thing, and they have to be
/// equal. The client sends exactly the bytes it declared (a `content-length`
/// it can't exceed, and the upload is checked against its sha), so any other
/// size is not this file. Charging R2's figure would keep the quota right on its
/// own, but the per-save cap is checked at init, against the declared sizes,
/// and only this makes them binding: declare a megabyte, store at most a megabyte.
///
/// A compressed upload can only be bounded, not matched: R2 reports the
/// compressed size, so the raw size has to come from the client's manifest. What
/// keeps that honest is that compression cannot inflate. An object *larger* than
/// the raw size it claims is lying or broken, and is refused. So the charge is
/// never smaller than what R2 actually holds.
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

/// Verifies whether `reader` holds a valid zstd stream whose decompressed
/// bytes equal `declared` in length and hash to `expected_sha`.
///
/// Only runs on ambiguous fresh non-patch blobs in `cas_commit` (when the
/// client's `zstd` list disagrees with R2's stored byte count, such as after a
/// 412 `If-None-Match` race). Reads at most `declared + 1` decompressed bytes.
async fn verify_zstd_stream<R: tokio::io::AsyncBufRead + Unpin>(
    mut reader: R,
    expected_sha: &str,
    declared: i64,
) -> Result<bool, std::io::Error> {
    if declared < 0 {
        return Ok(false);
    }
    let declared = declared as u64;
    let mut magic = [0u8; 4];
    let mut got = 0usize;
    while got < magic.len() {
        let n = tokio::io::AsyncReadExt::read(&mut reader, &mut magic[got..]).await?;
        if n == 0 {
            return Ok(false);
        }
        got += n;
    }
    if magic != ZSTD_MAGIC {
        return Ok(false);
    }
    let chained = tokio::io::AsyncReadExt::chain(std::io::Cursor::new(magic), reader);
    let mut dec =
        async_compression::tokio::bufread::ZstdDecoder::new(tokio::io::BufReader::new(chained));
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = match tokio::io::AsyncReadExt::read(&mut dec, &mut buf).await {
            Ok(0) => break,
            Ok(n) => n,
            Err(e)
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        total = total.saturating_add(n as u64);
        if total > declared {
            return Ok(false);
        }
        hasher.update(&buf[..n]);
    }
    if total != declared {
        return Ok(false);
    }
    Ok(hex::encode(hasher.finalize()) == expected_sha)
}

fn charge_for_blob(
    sha: &str,
    declared: i64,
    stored: i64,
    compressed: bool,
) -> Result<(i64, Option<i64>), CloudError> {
    if !compressed {
        if stored != declared {
            return Err(CloudError::BadRequest(format!(
                "blob {sha} was declared as {declared} bytes but {stored} were stored"
            )));
        }
        return Ok((stored, None));
    }
    if stored > declared {
        return Err(CloudError::BadRequest(format!(
            "blob {sha} was declared as {declared} raw bytes but stored {stored} compressed"
        )));
    }
    Ok((declared, Some(stored)))
}

/// Which of the blobs a commit reuses (`existing` when it was checked, before
/// the transaction) are no longer safe to reference. Locks their rows for the
/// rest of the caller's transaction, so from here the GC can't touch them.
///
/// Two ways to lose one, both from the GC running between the check and now:
/// the row is gone (the GC deletes the object first, so the bytes are gone
/// too), or the row is at 0 and its object isn't in the bucket. A row at 0 is
/// what a delete leaves for a day, and re-adding the same game revives it
/// without uploading a byte; the listing taken for this commit says whether
/// the bytes are still there, and only what it misses costs a HEAD.
async fn reused_blobs_gone(
    tx: &mut sqlx::PgConnection,
    state: &CloudState,
    user_id: Uuid,
    unique: &BTreeMap<String, i64>,
    existing: &std::collections::HashSet<String>,
    landed: &HashMap<String, i64>,
) -> Result<Vec<String>, CloudError> {
    let reused: Vec<String> = unique
        .keys()
        .filter(|sha| existing.contains(*sha))
        .cloned()
        .collect();
    if reused.is_empty() {
        return Ok(Vec::new());
    }
    let held: Vec<(String, i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT encode(sha256, 'hex'), refcount, encode(base_sha256, 'hex'), encoding
           FROM cloud_blobs
          WHERE user_id = $1
            AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))
          ORDER BY sha256
            FOR UPDATE",
    )
    .bind(user_id)
    .bind(&reused)
    .fetch_all(&mut *tx)
    .await?;
    let held: HashMap<String, (i64, String)> = held
        .into_iter()
        .map(|(sha, refs, base, enc)| {
            let key = r2::key_for_row(user_id, &sha, base.as_deref(), enc.as_deref());
            (sha, (refs, key))
        })
        .collect();

    // The listing only holds whole copies under their plain keys: a patch row
    // is always asked at its own.
    let mut gone = Vec::new();
    let mut ask = Vec::new();
    for sha in reused {
        match held.get(&sha) {
            None => gone.push(sha),
            Some((0, key))
                if !landed.contains_key(&sha) || *key != r2::key_for_blob(user_id, &sha) =>
            {
                ask.push((sha, key.clone()))
            }
            Some(_) => {}
        }
    }
    let asked: Vec<(String, Option<i64>)> =
        futures::stream::iter(ask.into_iter().map(|(sha, key)| {
            let storage = state.storage.clone();
            async move {
                let size = storage.head(&key).await?;
                Ok::<_, anyhow::Error>((sha, size))
            }
        }))
        .buffer_unordered(BLOB_CONCURRENCY)
        .try_collect()
        .await
        .map_err(CloudError::Internal)?;
    gone.extend(
        asked
            .into_iter()
            .filter(|(_, size)| size.is_none())
            .map(|(sha, _)| sha),
    );
    gone.sort();
    Ok(gone)
}

/// Optional body for `cas_commit`.
///
/// The client decides what to compress only *after* init tells it which blobs
/// are missing, because compressing something the server already has is wasted
/// work. So the declaration cannot ride along on init and arrives here instead.
///
/// A client that compresses nothing sends no body at all, which is what every
/// client built before this does, hence `Option<Json<_>>` at the extractor.
#[derive(Debug, Default, Deserialize)]
pub struct CasCommitIn {
    /// The shas this upload stored as zstd. Their `sha256` is still the digest
    /// of the raw content: only the bytes in the bucket are compressed.
    #[serde(default)]
    pub zstd: Vec<String>,
    /// Blobs the client tried and kept raw. Filed as `encoding = 'raw'` so the
    /// sweep doesn't redo it: 38,601 blobs / 31.9 GB in 27 days of oct-2026.
    #[serde(default)]
    pub raw: Vec<String>,
    /// New blobs stored as patches against `base`, a blob the account already
    /// holds whole (see `cloud::patches`).
    #[serde(default)]
    pub patches: Vec<PatchIn>,
    /// New JPEG blobs stored transcoded as `lepton-jpeg` at `.lep` keys.
    #[serde(default)]
    pub lepton: Vec<String>,
    /// New standalone blobs stored encoded as `hoard-v3` at `.v3` keys.
    #[serde(default)]
    pub v3: Vec<String>,
    /// The `upload_id` its `cas_init` answered. Apps before 2.0 send none.
    #[serde(default)]
    pub upload_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PatchIn {
    pub sha256: String,
    pub base: String,
    /// `zstd-patch` when absent.
    #[serde(default)]
    pub encoding: Option<String>,
}

/// 409 when a patch's base went away between `cas_init` and the commit. The
/// client drops that base and uploads the file whole on its retry.
#[derive(Debug, Serialize)]
struct PatchBaseGoneResponse {
    error: &'static str,
    code: &'static str,
    base: String,
}

impl IntoResponse for PatchBaseGoneResponse {
    fn into_response(self) -> Response {
        (StatusCode::CONFLICT, Json(self)).into_response()
    }
}

/// The answer when the version a commit came to close is another upload's now.
///
/// Until 25-12-2026 the commit went by `(save_id, version_num)` alone, so it
/// closed whatever upload held the number: three versions in production ended
/// up with one device's files and the other's blob references, and a device
/// could be told its save was stored when what landed was its sibling's.
///
/// If the other upload is already committed this device is simply behind, and
/// the usual non-fast-forward tells it what to reconcile with. While it is
/// still pending there is nothing to reconcile, and a client that got the
/// non-fast-forward would go straight back to `cas_init` and knock it out in
/// turn; the plain 409 goes through the client's backoff instead.
async fn upload_replaced(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    version: i64,
) -> Result<Response, CloudError> {
    let head: Option<i64> =
        sqlx::query_scalar("SELECT latest_version_num FROM saves WHERE id = $1")
            .bind(save_id)
            .fetch_optional(conn)
            .await?;
    let Some(head) = head else {
        return Err(CloudError::NotFound("save not found"));
    };
    tracing::warn!(
        save_id,
        version,
        head_version = head,
        "cas_commit: another upload took this version"
    );
    if head >= version {
        return Ok(NonFastForwardResponse {
            error: "non-fast-forward: another device advanced this save since your base version",
            code: "non_fast_forward",
            head_version: head,
            base_version: version - 1,
            save_id: save_id.to_string(),
        }
        .into_response());
    }
    Ok((
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "another upload of this save started after this one",
            "code": "upload_replaced",
        })),
    )
        .into_response())
}

/// Up to this many new blobs, a commit HEADs each one (Class B) instead of
/// listing the account's whole prefix (Class A per 1,000 keys): ~219k LISTs a
/// month in oct-2026, with 88% of commits bringing 5 new blobs or fewer.
const HEAD_NEW_BLOBS_UP_TO: usize = 100;

/// Patch candidates looked at per `cas_init`; a client offers one per big file.
const MAX_PATCH_BASES: usize = 2_000;

pub async fn cas_commit(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
    body: Option<Json<CasCommitIn>>,
) -> Result<Response, CloudError> {
    let (zstd_shas, raw_shas, patch_in, lepton_in, v3_in, upload_id): (
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
        Vec<PatchIn>,
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
        Option<i64>,
    ) = body
        .map(|Json(b)| {
            (
                b.zstd.into_iter().collect(),
                b.raw.into_iter().collect(),
                b.patches,
                b.lepton.into_iter().collect(),
                b.v3.into_iter().collect(),
                b.upload_id,
            )
        })
        .unwrap_or_default();
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM saves WHERE id = $1")
        .bind(&save_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some(owner) = owner else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }
    crate::cloud::archive::ensure_not_archived(&state, user.user_id, &save_id).await?;

    // The version must exist and be a content-addressed row.
    let vrow: Option<(i64, String, bool)> = sqlx::query_as(
        "SELECT id, sha256, content_addressed FROM save_versions
            WHERE save_id = $1 AND version_num = $2",
    )
    .bind(&save_id)
    .bind(version)
    .fetch_optional(&state.pool)
    .await?;
    let Some((version_id, cur_sha, content_addressed)) = vrow else {
        tracing::warn!(
            save_id = %save_id,
            version,
            "cas_commit: version not found (often a cross-device save id mismatch — init landed under a different cloud save)"
        );
        return Err(CloudError::NotFound("version not found"));
    };
    if !content_addressed {
        tracing::warn!(save_id = %save_id, version, "cas_commit: version is not content-addressed");
        return Err(CloudError::BadRequest(
            "version is not content-addressed".into(),
        ));
    }
    if upload_id.is_some_and(|id| id != version_id) {
        let mut conn = state.pool.acquire().await?;
        return upload_replaced(&mut conn, &save_id, version).await;
    }
    if !cur_sha.is_empty() {
        // Already committed: idempotent success.
        return Ok(Json(UploadCommitOut {
            save_id,
            version_num: version,
            committed: true,
        })
        .into_response());
    }

    // Full manifest, ordered, for the digest; distinct shas for refcounting.
    let manifest: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT e.relative_path, encode(e.sha256, 'hex'), e.size_bytes
           FROM version_files vf
           JOIN file_entries e ON e.id = vf.entry_id
          WHERE vf.version_id = $1
         ORDER BY e.relative_path COLLATE \"C\"",
    )
    .bind(version_id)
    .fetch_all(&state.pool)
    .await?;
    if manifest.is_empty() {
        // `cas_init` refuses an empty list, so the row went since it was read.
        let mut conn = state.pool.acquire().await?;
        return upload_replaced(&mut conn, &save_id, version).await;
    }

    // Manifest digest: a stable content identity for the whole version, used
    // wherever the archive's whole-blob sha256 was (list/sync/integrity). The
    // agent works out the same one to tell its folder is already up here, so the
    // order has to be its own, by bytes. The database's collation sorts `Save` and
    // `_meta` another way, and one active save in four never matched.
    let mut hasher = Sha256::new();
    for (path, sha, size) in &manifest {
        hasher.update(path.as_bytes());
        hasher.update([0u8]);
        hasher.update(sha.as_bytes());
        hasher.update([0u8]);
        hasher.update(size.to_le_bytes());
        hasher.update([0u8]);
    }
    let digest = hex::encode(hasher.finalize());

    // Distinct (sha -> size).
    let mut unique: BTreeMap<String, i64> = BTreeMap::new();
    for (_, sha, size) in &manifest {
        unique.entry(sha.clone()).or_insert(*size);
    }
    let all_shas: Vec<String> = unique.keys().cloned().collect();
    let existing: Vec<(String,)> = sqlx::query_as(
        "SELECT encode(sha256, 'hex') FROM cloud_blobs
              WHERE user_id = $1
                AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user.user_id)
    .bind(&all_shas)
    .fetch_all(&state.pool)
    .await?;
    let existing: std::collections::HashSet<String> = existing.into_iter().map(|(s,)| s).collect();

    // Patches only count for blobs this commit stores fresh. An encoding we
    // can't rebuild is refused rather than stored: nothing could restore it.
    if let Some(p) = patch_in.iter().find(|p| {
        p.encoding
            .as_deref()
            .is_some_and(|e| !crate::patch::is_patch(e))
    }) {
        return Err(CloudError::BadRequest(format!(
            "unknown patch encoding for {}",
            p.sha256
        )));
    }
    let patch_of: HashMap<String, (String, String)> = patch_in
        .into_iter()
        .filter(|p| {
            unique.contains_key(&p.sha256)
                && !existing.contains(&p.sha256)
                && r2::is_valid_sha256(&p.base)
                && p.base != p.sha256
        })
        .map(|p| {
            let encoding = p
                .encoding
                .unwrap_or_else(|| crate::cloud::patches::ENCODING.to_string());
            (p.sha256, (p.base, encoding))
        })
        .collect();
    let lepton_shas: std::collections::HashSet<String> = lepton_in
        .into_iter()
        .filter(|s| unique.contains_key(s) && !existing.contains(s) && !patch_of.contains_key(s))
        .collect();
    let v3_shas: std::collections::HashSet<String> = v3_in
        .into_iter()
        .filter(|s| {
            unique.contains_key(s)
                && !existing.contains(s)
                && !patch_of.contains_key(s)
                && !lepton_shas.contains(s)
        })
        .collect();
    if (!patch_of.is_empty() || !lepton_shas.is_empty() || !v3_shas.is_empty())
        && !crate::cloud::patches::enabled(&state)
    {
        return Err(CloudError::BadRequest(
            "patches are not enabled on this server".into(),
        ));
    }

    // Verify every new blob actually landed in R2 and trust R2's reported
    // size, never the client's declared manifest size, for accounting.
    // A malicious client can understate `size_bytes` at init to slip past the
    // quota check, then PUT arbitrarily large objects to the presigned URLs
    // (which carry no content-length limit). The real footprint is whatever
    // bytes actually landed, so that's what we charge and re-check below.
    //
    // Big commits ask with one listing of the user's prefix, not one HEAD per
    // blob: `cas_commit` has to answer inside the client's fixed 60 s timeout,
    // and the version that found this carried 35,143 files over 24,784 distinct
    // blobs because the game writes one file per map chunk. Per-blob that is
    // tens of seconds even fanned out, and every timeout sent the client back to
    // re-upload the same 398 MB, hourly. A listing answers all of them in ~26.
    // Small commits, nearly all of them, HEAD their few new blobs instead.
    let mut new_bytes: u64 = 0;
    let mut actual_size: BTreeMap<String, i64> = BTreeMap::new();
    let fresh = unique
        .keys()
        .filter(|sha| {
            !existing.contains(*sha)
                && !patch_of.contains_key(*sha)
                && !lepton_shas.contains(*sha)
                && !v3_shas.contains(*sha)
        })
        .count();
    let mut landed = if fresh > HEAD_NEW_BLOBS_UP_TO {
        state
            .storage
            .blob_sizes(user.user_id)
            .await
            .map_err(CloudError::Internal)?
    } else {
        HashMap::new()
    };

    // Patches, lepton, and v3 blobs live at their own keys, never under the plain key.
    landed.retain(|sha, _| {
        !patch_of.contains_key(sha) && !lepton_shas.contains(sha) && !v3_shas.contains(sha)
    });
    let mut probes = Vec::new();
    for sha in unique
        .keys()
        .filter(|sha| !existing.contains(*sha) && !landed.contains_key(*sha))
        .cloned()
    {
        let storage = state.storage.clone();
        let key = match patch_of.get(&sha) {
            Some((base, enc)) => r2::key_for_row(user.user_id, &sha, Some(base), Some(enc)),
            None if lepton_shas.contains(&sha) => r2::key_for_lepton(user.user_id, &sha),
            None if v3_shas.contains(&sha) => r2::key_for_v3(user.user_id, &sha),
            None => r2::key_for_blob(user.user_id, &sha),
        };
        probes.push(async move {
            let size = storage.head(&key).await?;
            Ok::<_, anyhow::Error>((sha, size))
        });
    }
    if !probes.is_empty() {
        let probed: Vec<(String, Option<i64>)> = futures::stream::iter(probes)
            .buffer_unordered(BLOB_CONCURRENCY)
            .try_collect()
            .await
            .map_err(CloudError::Internal)?;
        for (sha, size) in probed {
            if let Some(size) = size {
                landed.insert(sha, size);
            }
        }
    }

    // Walked in manifest order, not in completion order: a half-finished upload
    // has to name the same missing blob on every attempt, or the same failure
    // reads as a different one each time it is retried.
    let mut stored_size: BTreeMap<String, i64> = BTreeMap::new();
    for (sha, declared) in unique.iter() {
        if existing.contains(sha) {
            continue;
        }
        let stored = *landed
            .get(sha)
            .ok_or_else(|| CloudError::BadRequest(format!("blob {sha} was not uploaded")))?;

        let is_patch = patch_of.contains_key(sha);
        let is_lepton = lepton_shas.contains(sha);
        let is_v3 = v3_shas.contains(sha);
        let claimed_zstd = zstd_shas.contains(sha);
        let packed = if is_patch || is_lepton || is_v3 {
            true
        } else if (claimed_zstd && stored == *declared) || (!claimed_zstd && stored < *declared) {
            // Ambiguous encoding: either an older client got 412 against a
            // pre-existing raw blob and still tagged it zstd, or a client got
            // 412 against an orphan zstd blob and omitted it from `zstd_shas`.
            // Inspect the bytes in R2 so the DB row matches what is actually
            // stored instead of corrupting future downloads or rejecting a
            // valid orphan zstd object.
            let key = r2::key_for_blob(user.user_id, sha);
            let reader = state
                .storage
                .get_reader(&key)
                .await
                .map_err(CloudError::Internal)?;
            verify_zstd_stream(reader, sha, *declared)
                .await
                .map_err(|e| CloudError::Internal(anyhow::anyhow!(e)))?
        } else {
            claimed_zstd
        };
        let (charged, stored_bytes) = charge_for_blob(sha, *declared, stored, packed)?;
        if let Some(stored_bytes) = stored_bytes {
            stored_size.insert(sha.clone(), stored_bytes);
        }
        new_bytes = new_bytes
            .checked_add(charged.max(0) as u64)
            .ok_or_else(|| CloudError::BadRequest("blob sizes overflow".into()))?;
        actual_size.insert(sha.clone(), charged);
    }

    // Re-enforce the storage quota against the REAL uploaded bytes. `cas_init`
    // only saw client-declared sizes; this is the authoritative gate before we
    // reference (and charge) the blobs. On reject, best-effort delete the
    // orphaned blobs so a refused commit can't squat un-accounted R2 storage.
    // No slug here: `cas_commit` is addressed by the row's own id, which is
    // what the notice resolves the name from.
    if let Err(resp) = quota::check_storage(&state, user.user_id, "", &save_id, new_bytes).await {
        discard_refused_blobs(
            &state,
            user.user_id,
            &actual_size,
            &patch_of,
            &lepton_shas,
            &v3_shas,
        )
        .await;
        return Ok(paced_quota_reject(&state, user.user_id, &save_id, None, new_bytes, resp).await);
    }

    // Claim + finalize atomically. The guarded update fences concurrent commits
    // and makes a double-commit a no-op (0 rows → someone else won the race).
    //
    // The save row first, as `cas_init` and the deletes take it: an init of the
    // same save either ran before this line, and then the version is no longer
    // ours, or waits and reads the head this commit leaves. By `id`, because
    // everything checked above was that row's and its number can change hands.
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT 1 FROM saves WHERE id = $1 FOR NO KEY UPDATE")
        .bind(&save_id)
        .execute(&mut *tx)
        .await?;
    let claimed = sqlx::query("UPDATE save_versions SET sha256 = $1 WHERE id = $2 AND sha256 = ''")
        .bind(&digest)
        .bind(version_id)
        .execute(&mut *tx)
        .await?;
    if claimed.rows_affected() == 0 {
        let ours: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM save_versions WHERE id = $1)")
                .bind(version_id)
                .fetch_one(&mut *tx)
                .await?;
        if !ours {
            let resp = upload_replaced(&mut tx, &save_id, version).await;
            tx.rollback().await.ok();
            return resp;
        }
        // Lost the race: another commit finalized it. Treat as success.
        tx.rollback().await.ok();
        return Ok(Json(UploadCommitOut {
            save_id,
            version_num: version,
            committed: true,
        })
        .into_response());
    }

    // The blobs this version reuses instead of uploading were checked before
    // the transaction, and the GC may have come for them since. Lock them first,
    // in the same sha order as the upsert, and see what is really there.
    let gone =
        reused_blobs_gone(&mut tx, &state, user.user_id, &unique, &existing, &landed).await?;
    if !gone.is_empty() {
        tx.rollback().await.ok();
        // A row at 0 whose object is gone would tell the retry's init "already
        // have it" forever. Without it, the retry uploads the bytes.
        let _ = sqlx::query(
            "DELETE FROM cloud_blobs
              WHERE user_id = $1 AND refcount = 0
                AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
        )
        .bind(user.user_id)
        .bind(&gone)
        .execute(&state.pool)
        .await;
        tracing::warn!(save_id = %save_id, version, blobs = gone.len(), "cas_commit: reused blobs were collected meanwhile");
        return Err(CloudError::BadRequest(format!(
            "blob {} was not uploaded",
            gone[0]
        )));
    }

    // Locked like the reused ones: from here the GC can't take a base.
    if !patch_of.is_empty() {
        let has_v3_patch = patch_of
            .values()
            .any(|(_, enc)| enc == crate::patch::V3_PATCH);
        let mut bases: Vec<String> = patch_of.values().map(|(b, _)| b.clone()).collect();
        bases.sort();
        bases.dedup();
        let held =
            crate::cloud::patches::valid_bases(&mut tx, user.user_id, &bases, true, has_v3_patch)
                .await?;
        if let Some(base) = patch_of.values().find_map(|(b, enc)| match held.get(b) {
            None => Some(b.clone()),
            Some(base_enc)
                if base_enc.as_deref().is_some_and(|e| {
                    e == crate::patch::V3_STANDALONE || e == crate::patch::LEPTON_JPEG
                }) && enc != crate::patch::V3_PATCH =>
            {
                Some(b.clone())
            }
            _ => None,
        }) {
            tx.rollback().await.ok();
            tracing::warn!(save_id = %save_id, version, base, "cas_commit: patch base is gone");
            return Ok(PatchBaseGoneResponse {
                error: "a patch's base is no longer stored whole; upload the file whole",
                code: "patch_base_gone",
                base,
            }
            .into_response());
        }
    }

    // Bump refcounts: +1 per distinct blob this version references. New blobs
    // are inserted at refcount 1 (their first reference charges storage via the
    // cloud_blobs trigger) with the size R2 actually reported, never the
    // client's declared size; existing ones just increment (the bound size is
    // ignored by the ON CONFLICT path, so their already-charged size stands).
    // `purge_after = NULL` un-trashes a blob that archiving had frozen: if the
    // user re-uploads a file whose blob is sitting in the 7-day archive grace
    // window, this revives it and the expiry cron must no longer sweep it.
    //
    // One statement, not one per blob. Row by row this held a write transaction
    // open for a round trip per blob against the pooler, which on a 24,784-blob
    // version is the second half of the same stall. `unique` is keyed by sha, so
    // no key repeats within the arrays, because `ON CONFLICT DO UPDATE` would reject
    // the whole statement if one did, since it cannot touch a row twice.
    let blob_shas: Vec<String> = unique.keys().cloned().collect();
    let blob_sizes: Vec<i64> = unique
        .iter()
        .map(|(sha, declared)| actual_size.get(sha).copied().unwrap_or(*declared))
        .collect();
    // `encoding` and `stored_bytes` are what the compression sweep would have
    // written had it got there first; the client having done the work just means
    // they are known already. A raw upload the client didn't vouch for stays
    // NULL, which the sweep treats as still eligible.
    let blob_encodings: Vec<Option<String>> = blob_shas
        .iter()
        .map(|sha| {
            if let Some((_, encoding)) = patch_of.get(sha) {
                Some(encoding.clone())
            } else if lepton_shas.contains(sha) {
                Some(crate::patch::LEPTON_JPEG.to_string())
            } else if v3_shas.contains(sha) {
                Some(crate::patch::V3_STANDALONE.to_string())
            } else if stored_size.contains_key(sha) {
                Some("zstd".to_string())
            } else if raw_shas.contains(sha) {
                Some("raw".to_string())
            } else {
                None
            }
        })
        .collect();
    let blob_stored: Vec<Option<i64>> = blob_shas
        .iter()
        .map(|sha| stored_size.get(sha).copied())
        .collect();
    let blob_bases: Vec<Option<String>> = blob_shas
        .iter()
        .map(|sha| patch_of.get(sha).map(|(b, _)| b.clone()))
        .collect();
    sqlx::query(
        r#"
        INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount, encoding, stored_bytes, base_sha256)
        SELECT $1, decode(s, 'hex'), z, 1, e, sb, decode(b, 'hex')
          FROM UNNEST($2::text[], $3::bigint[], $4::text[], $5::bigint[], $6::text[]) AS t(s, z, e, sb, b)
        ON CONFLICT (user_id, sha256)
        DO UPDATE SET refcount = cloud_blobs.refcount + 1, purge_after = NULL
        "#,
    )
    .bind(user.user_id)
    .bind(&blob_shas)
    .bind(&blob_sizes)
    .bind(&blob_encodings)
    .bind(&blob_stored)
    .bind(&blob_bases)
    .execute(&mut *tx)
    .await?;

    // The check above read `storage_bytes` outside this transaction, so two
    // commits of one account in flight together both passed it against the same
    // figure. On 15-11-2026 three saves committed in the same second that way
    // and took an account with 3 GB from 1.84 to 4.18 GiB. The upsert's trigger
    // has now charged this version and holds the profile row until commit: the
    // account's next commit waits on it and reads a figure that includes this
    // one. Checked after charging rather than by locking the profile first,
    // because deletes take the blob rows and then the profile, and the opposite
    // order here could deadlock against them.
    let charged = quota::load(&mut *tx, user.user_id).await?;
    if let Some((_, info)) = charged.filter(|(_, i)| i.used_bytes > i.limit_bytes) {
        tx.rollback().await.ok();
        discard_refused_blobs(
            &state,
            user.user_id,
            &actual_size,
            &patch_of,
            &lepton_shas,
            &v3_shas,
        )
        .await;
        tracing::warn!(
            save_id = %save_id,
            version,
            new_bytes,
            used = info.used_bytes,
            limit = info.limit_bytes,
            "cas_commit: over quota once charged, another commit got there first"
        );
        // What the account holds without this version, which is what the 402
        // and the email are about.
        let before = quota::QuotaInfo {
            used_bytes: info.used_bytes.saturating_sub(new_bytes),
            ..info
        };
        let resp = quota::reject_storage(&state, user.user_id, "", &save_id, new_bytes, &before);
        return Ok(paced_quota_reject(&state, user.user_id, &save_id, None, new_bytes, resp).await);
    }

    sqlx::query(
        "UPDATE saves SET latest_version_num = $1, updated_at = now()
            WHERE id = $2 AND latest_version_num < $1",
    )
    .bind(version)
    .bind(&save_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO sync_log (user_id, save_id, version_num, kind, bytes)
             VALUES ($1, $2, $3, 'upload', $4)",
    )
    .bind(user.user_id)
    .bind(&save_id)
    .bind(version)
    .bind(new_bytes as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    crate::cloud::routes::events::publish(&state, user.user_id, &save_id, version);

    // Credit bandwidth with the bytes actually transferred (the new blobs).
    if let Err(e) = bandwidth::record(&state.pool, user.user_id, new_bytes).await {
        tracing::warn!(error = %e, user_id = %user.user_id, "bandwidth: record failed on cas commit");
    }

    tracing::info!(
        save_id = %save_id,
        version,
        blobs = unique.len(),
        new_bytes,
        "cas_commit: committed"
    );

    // What the history row will say about this version. Off the critical path
    // and never fatal: the version is committed, and a row that fails to get a
    // label is a cosmetic loss.
    if let Err(e) = crate::insight::record_cloud(&state.pool, &save_id, version).await {
        tracing::warn!(error = ?e, save_id = %save_id, version, "insight: not recorded");
    }

    // Reclaim space if this commit pushed the user over their plan threshold.
    // Off the response path: a slow R2 delete sweep mustn't delay the client.
    // Then enforce the user's own max-versions cap on the fresh history.
    let st = state.clone();
    let uid = user.user_id;
    let sid = save_id.clone();
    tokio::spawn(async move {
        // What the history row will say about this version. Off the response
        // path and never fatal: the version is committed, and a row that fails
        // to get a label is a cosmetic loss, not two more queries on the
        // client's 60 s commit budget.
        if let Err(e) = crate::insight::record_cloud(&st.pool, &sid, version).await {
            tracing::warn!(error = ?e, save_id = %sid, version, "insight: not recorded");
        }
        // Before the purge, so a threshold crossed by this very version is
        // recorded even when the purge brings the account back under it.
        crate::cloud::product_events::after_upload(&st, uid).await;
        if let Err(e) = crate::cloud::purge::maybe_purge(&st, uid).await {
            tracing::warn!(error = ?e, user_id = %uid, "quota purge after commit failed");
        }
        if let Err(e) = crate::cloud::purge::prune_version_caps(&st, uid, Some(&sid)).await {
            tracing::warn!(error = ?e, user_id = %uid, "version-cap prune after commit failed");
        }
    });

    Ok(Json(UploadCommitOut {
        save_id,
        version_num: version,
        committed: true,
    })
    .into_response())
}

/// One file in a version manifest response. `download` is populated only when
/// the request asked to presign (the restore path); the History detail view
/// omits it and pays no bandwidth.
#[derive(Debug, Serialize)]
pub struct ManifestFile {
    pub relative_path: String,
    pub sha256: String,
    /// Size of the file's *raw* content, always. Never the stored size: this is
    /// what gets written to disk, what the sha is taken over, and what the
    /// bomb guard on the client caps decompression at.
    pub size_bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download: Option<r2::PresignedUrl>,
    /// How the bytes behind `download` are encoded. `None` means raw, which is
    /// also what a client that never asked for `zstd=1` always sees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// For a patch: the blob it was made against, a link to it for a client
    /// that doesn't hold it locally, and that link's encoding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_download: Option<r2::PresignedUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_encoding: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VersionManifestOut {
    /// False for legacy archive versions, and the client then falls back to the
    /// whole-archive `download` endpoint.
    pub content_addressed: bool,
    pub files: Vec<ManifestFile>,
}

#[derive(Debug, Deserialize)]
pub struct ManifestQuery {
    /// When true, mint a presigned GET per (unique) blob and charge bandwidth.
    /// When false (the default) just list the files: cheap, no bandwidth.
    #[serde(default)]
    pub presign: bool,
    /// The client can decode zstd blobs itself, so compressed ones may be
    /// handed over as a direct presigned GET with `encoding` set instead of
    /// through the decompressing proxy.
    ///
    /// Defaults to false, which is what every client built before this existed
    /// sends by omission: they keep the proxy and never see a compressed byte.
    /// That default is the entire compatibility story, so it must not change.
    #[serde(default)]
    pub zstd: bool,
    /// The client can apply patch blobs. Without it a version holding one is
    /// refused with 426: nothing here can rebuild it for them.
    #[serde(default)]
    pub patch: bool,
    /// Comma-separated list of encodings the requesting client can decode
    /// (e.g. `zstd,zstd-patch,zstd-patch-inflated,zstd-patch-inflated-v2,lepton-jpeg`).
    #[serde(default)]
    pub encodings: Option<String>,
}

/// `GET /v1/cloud/saves/{save_id}/versions/{version}/manifest`: the per-file
/// manifest of a content-addressed version. With `?presign=true` it also mints
/// a download URL per blob (restore); without it, just the listing (History).
pub async fn version_manifest(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ManifestQuery>,
) -> Result<Response, CloudError> {
    manifest_response(state, user, save_id, version, headers, q, None).await
}

#[derive(Debug, Deserialize)]
pub struct ManifestPickIn {
    /// The contents the client doesn't have, by sha256.
    pub want: Vec<String>,
}

/// `POST` on the same path: links for the files named in `want`, and bandwidth
/// charged for those alone. A client that already holds most of a version asks
/// here; the `GET` can only charge all of it, and a 1.6 GB save that rotates one
/// file a minute emptied the window without downloading a tenth of it.
pub async fn pick_from_manifest(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(mut q): axum::extract::Query<ManifestQuery>,
    Json(body): Json<ManifestPickIn>,
) -> Result<Response, CloudError> {
    q.presign = true;
    let want = body.want.into_iter().collect();
    manifest_response(state, user, save_id, version, headers, q, Some(want)).await
}

async fn manifest_response(
    state: CloudState,
    user: CloudUser,
    save_id: String,
    version: i64,
    headers: axum::http::HeaderMap,
    q: ManifestQuery,
    want: Option<std::collections::HashSet<String>>,
) -> Result<Response, CloudError> {
    let vrow: Option<(Uuid, String, bool)> = sqlx::query_as(
        r#"
        SELECT s.user_id, s.game_slug, sv.content_addressed
          FROM save_versions sv
          JOIN saves s ON s.id = sv.save_id
         WHERE sv.save_id = $1 AND sv.version_num = $2
           AND sv.sha256 <> ''
        "#,
    )
    .bind(&save_id)
    .bind(version)
    .fetch_optional(&state.pool)
    .await?;
    let Some((owner, game_slug, content_addressed)) = vrow else {
        return Err(CloudError::NotFound("version not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("not your save"));
    }
    if !content_addressed {
        return Ok(Json(VersionManifestOut {
            content_addressed: false,
            files: Vec::new(),
        })
        .into_response());
    }

    let mut rows: Vec<(String, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT relative_path, encode(sha256, 'hex'), size_bytes, modified_at FROM manifest_files
            WHERE save_id = $1 AND version_num = $2
         ORDER BY relative_path",
    )
    .bind(&save_id)
    .bind(version)
    .fetch_all(&state.pool)
    .await?;
    // Before anything is counted, so what is charged is exactly what is handed
    // over: naming fewer files gets fewer links, not cheaper ones.
    if let Some(want) = &want {
        rows.retain(|(_, sha, _, _)| want.contains(sha));
    }

    if !q.presign {
        let files = rows
            .into_iter()
            .map(
                |(relative_path, sha256, size_bytes, modified_at)| ManifestFile {
                    relative_path,
                    sha256,
                    size_bytes,
                    modified_at,
                    // No URL, so nothing to describe the encoding of.
                    download: None,
                    encoding: None,
                    base_sha256: None,
                    base_download: None,
                    base_encoding: None,
                },
            )
            .collect();
        return Ok(Json(VersionManifestOut {
            content_addressed: true,
            files,
        })
        .into_response());
    }

    // Before anything expensive: is this the same version, again, for the
    // umpteenth time today? The brake goes here rather than next to the
    // `sync_log` insert below so a paced client costs one SELECT instead of a
    // bandwidth debit, a blob lookup and one presigned URL per file.
    if let Some(pace) = loopguard::download_brake(&state, user.user_id, &save_id, version).await {
        tracing::warn!(
            user_id = %user.user_id,
            %save_id,
            %game_slug,
            version_num = version,
            downloads_24h = pace.seen,
            retry_after_secs = pace.retry_after_secs,
            "cloud: pacing repeated downloads of the same save version (cas manifest)"
        );
        log_sync_block(
            &state,
            user.user_id,
            "restore_paced",
            &save_id,
            Some(&game_slug),
            0,
        )
        .await;
        return Ok(loopguard::restore_loop_response(pace));
    }

    // Presign path: charge bandwidth for the unique bytes downloaded, then mint
    // one GET per distinct blob and map it back onto every file that uses it.
    let mut unique_size: BTreeMap<String, i64> = BTreeMap::new();
    for (_, sha, size, _) in &rows {
        unique_size.entry(sha.clone()).or_insert(*size);
    }
    let shas: Vec<String> = unique_size.keys().cloned().collect();
    let blobs: Vec<(String, i64, Option<String>)> = sqlx::query_as(
        "SELECT encode(sha256, 'hex'), size_bytes, encoding
           FROM cloud_blobs
          WHERE user_id = $1
            AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user.user_id)
    .bind(&shas)
    .fetch_all(&state.pool)
    .await?;
    let stored_size: HashMap<&str, i64> = blobs.iter().map(|(s, z, _)| (s.as_str(), *z)).collect();
    let download_bytes: u64 = unique_size.iter().fold(0u64, |sum, (sha, declared)| {
        let size = stored_size.get(sha.as_str()).copied().unwrap_or(*declared);
        sum.saturating_add(size.max(0) as u64)
    });

    let plan = plan_for_user(&state, user.user_id)
        .await?
        .unwrap_or(Plan::Free);
    let limits = plan.limits();
    if let Err(resp) = bandwidth::check(&state, user.user_id, download_bytes, &limits).await {
        return Ok(resp);
    }

    let mut client_codecs: std::collections::HashSet<String> = q
        .encodings
        .as_deref()
        .map(crate::cloud::patches::parse_codecs_list)
        .unwrap_or_default()
        .into_iter()
        .collect();
    if q.zstd {
        client_codecs.insert("zstd".to_string());
    }
    if q.patch {
        client_codecs.insert(crate::patch::ENCODING.to_string());
        client_codecs.insert(crate::patch::INFLATED.to_string());
    }

    let mut compressed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut lepton_blobs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut v3_blobs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (sha, _, enc) in blobs {
        match enc.as_deref() {
            Some("zstd") => {
                compressed.insert(sha);
            }
            Some(e) if e == crate::patch::LEPTON_JPEG => {
                lepton_blobs.insert(sha);
            }
            Some(e) if e == crate::patch::V3_STANDALONE => {
                v3_blobs.insert(sha);
            }
            _ => {}
        }
    }

    let patched_rows: Vec<(String, String, Option<String>, Option<i64>, String)> = sqlx::query_as(
        "SELECT encode(p.sha256, 'hex'), encode(p.base_sha256, 'hex'),
                b.encoding, b.stored_bytes, p.encoding
           FROM cloud_blobs p
           JOIN cloud_blobs b ON b.user_id = p.user_id AND b.sha256 = p.base_sha256
          WHERE p.user_id = $1
            AND p.sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))
            AND p.base_sha256 IS NOT NULL",
    )
    .bind(user.user_id)
    .bind(&shas)
    .fetch_all(&state.pool)
    .await?;
    let patched: Vec<(String, String, Option<String>, String)> = patched_rows
        .into_iter()
        .map(|(sha, base, b_enc, b_stored, enc)| {
            let eff_base_enc = match b_enc.as_deref() {
                Some("zstd") if b_stored.is_some() => Some("zstd".to_string()),
                Some(e) if e == crate::patch::LEPTON_JPEG || e == crate::patch::V3_STANDALONE => {
                    Some(e.to_string())
                }
                _ => None,
            };
            (sha, base, eff_base_enc, enc)
        })
        .collect();

    let needs_upgrade = patched.iter().any(|(_, _, base_enc, enc)| {
        !client_codecs.contains(enc)
            || base_enc
                .as_deref()
                .filter(|e| *e != "zstd")
                .is_some_and(|e| !client_codecs.contains(e))
    }) || (!lepton_blobs.is_empty()
        && !client_codecs.contains(crate::patch::LEPTON_JPEG))
        || (!v3_blobs.is_empty() && !client_codecs.contains(crate::patch::V3_STANDALONE));
    if needs_upgrade {
        return Ok((
            StatusCode::UPGRADE_REQUIRED,
            Json(serde_json::json!({
                "error": "this version needs a newer Hoard to restore",
                "code": "update_required",
            })),
        )
            .into_response());
    }

    let ttl_secs = state
        .config
        .cloud
        .as_ref()
        .map(|c| c.r2.presign_ttl_secs)
        .unwrap_or(3600);
    let public_base = state.config.server.public_url.trim_end_matches('/');

    let patch_key: HashMap<&str, String> = patched
        .iter()
        .map(|(sha, base, _, enc)| {
            let key = r2::key_for_row(user.user_id, sha, Some(base), Some(enc));
            (sha.as_str(), key)
        })
        .collect();
    let mut url_for: BTreeMap<String, r2::PresignedUrl> = BTreeMap::new();
    let mut encoding_for: BTreeMap<String, String> = BTreeMap::new();
    for sha in unique_size.keys() {
        let is_zstd = compressed.contains(sha);
        let is_lepton = lepton_blobs.contains(sha);
        let is_v3 = v3_blobs.contains(sha);
        let presigned = if let Some(key) = patch_key.get(sha.as_str()) {
            state
                .storage
                .presign_get(key, None)
                .await
                .map_err(CloudError::Internal)?
        } else if is_lepton {
            encoding_for.insert(sha.clone(), crate::patch::LEPTON_JPEG.to_string());
            let key = r2::key_for_lepton(user.user_id, sha);
            state
                .storage
                .presign_get(&key, None)
                .await
                .map_err(CloudError::Internal)?
        } else if is_v3 {
            encoding_for.insert(sha.clone(), crate::patch::V3_STANDALONE.to_string());
            let key = r2::key_for_v3(user.user_id, sha);
            state
                .storage
                .presign_get(&key, None)
                .await
                .map_err(CloudError::Internal)?
        } else if is_zstd && !client_codecs.contains("zstd") {
            let token = super::blob_proxy::mint_token(&state, user.user_id, sha, ttl_secs);
            r2::PresignedUrl {
                method: "GET".to_string(),
                url: format!("{public_base}/v1/cloud/blob/{token}"),
                expires_in_secs: ttl_secs,
                headers: Default::default(),
            }
        } else {
            if is_zstd {
                encoding_for.insert(sha.clone(), "zstd".to_string());
            }
            let key = r2::key_for_blob(user.user_id, sha);
            state
                .storage
                .presign_get(&key, None)
                .await
                .map_err(CloudError::Internal)?
        };
        url_for.insert(sha.clone(), presigned);
    }

    // Stamp the download so the sweep won't overwrite an object while a
    // just-minted direct URL might still be in flight. Only blobs the sweep
    // can still pick: the rest never get rewritten.
    let mut stamped = shas.clone();
    stamped.extend(patched.iter().map(|(_, base, _, _)| base.clone()));
    sqlx::query(
        "UPDATE cloud_blobs SET last_presigned_at = now()
            WHERE user_id = $1
              AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))
              AND (encoding IS NULL OR (encoding = 'zstd' AND stored_bytes IS NULL))",
    )
    .bind(user.user_id)
    .bind(&stamped)
    .execute(&state.pool)
    .await?;

    sqlx::query(
        "INSERT INTO sync_log (user_id, save_id, version_num, kind, bytes)
             VALUES ($1, $2, $3, 'download', $4)",
    )
    .bind(user.user_id)
    .bind(&save_id)
    .bind(version)
    .bind(download_bytes as i64)
    .execute(&state.pool)
    .await?;
    warn_on_repeat_download(&state, user.user_id, &save_id, &game_slug, version).await;
    crate::cloud::product_events::after_download(
        &state,
        user.user_id,
        device_fingerprint(&headers),
        save_id.clone(),
        version,
    );
    if let Err(e) = bandwidth::record(&state.pool, user.user_id, download_bytes).await {
        tracing::warn!(error = %e, user_id = %user.user_id, "bandwidth: record failed on cas manifest");
    }

    let mut base_for: BTreeMap<String, (String, r2::PresignedUrl, Option<String>)> =
        BTreeMap::new();
    for (sha, base, base_enc, encoding) in &patched {
        let base_key = r2::key_for_row(user.user_id, base, None, base_enc.as_deref());
        let url = state
            .storage
            .presign_get(&base_key, None)
            .await
            .map_err(CloudError::Internal)?;
        encoding_for.insert(sha.clone(), encoding.clone());
        base_for.insert(sha.clone(), (base.clone(), url, base_enc.clone()));
    }

    let files = rows
        .into_iter()
        .map(|(relative_path, sha256, size_bytes, modified_at)| {
            let base = base_for.get(&sha256);
            ManifestFile {
                download: url_for.get(&sha256).cloned(),
                encoding: encoding_for.get(&sha256).cloned(),
                base_sha256: base.map(|b| b.0.clone()),
                base_download: base.map(|b| b.1.clone()),
                base_encoding: base.and_then(|b| b.2.clone()),
                relative_path,
                sha256,
                size_bytes,
                modified_at,
            }
        })
        .collect();
    Ok(Json(VersionManifestOut {
        content_addressed: true,
        files,
    })
    .into_response())
}

#[derive(Debug, Serialize)]
pub struct DownloadOut {
    pub save_id: String,
    pub version_num: i64,
    pub sha256: String,
    pub size_bytes: i64,
    pub download: r2::PresignedUrl,
}

pub async fn download(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
    headers: axum::http::HeaderMap,
) -> Result<Response, CloudError> {
    let row: Option<(Uuid, String, String, String, i64, bool)> = sqlx::query_as(
        r#"
        SELECT s.user_id, s.game_slug, sv.r2_key, sv.sha256, sv.size_bytes, sv.content_addressed
          FROM save_versions sv
          JOIN saves s ON s.id = sv.save_id
         WHERE sv.save_id = $1 AND sv.version_num = $2
           AND sv.deleted_at IS NULL AND sv.sha256 <> ''
        "#,
    )
    .bind(&save_id)
    .bind(version)
    .fetch_optional(&state.pool)
    .await?;
    let Some((owner, game_slug, r2_key, sha256, size, content_addressed)) = row else {
        return Err(CloudError::NotFound("version not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("not your save"));
    }
    if content_addressed {
        // Content-addressed versions have no single archive blob. The client
        // must pull them through the per-file manifest endpoint instead.
        return Err(CloudError::BadRequest(
            "version is content-addressed — use the manifest endpoint".into(),
        ));
    }

    // Same brake as the manifest path: a legacy archive pulled in a loop is
    // the more expensive of the two, since every retry is the whole save
    // rather than the blobs that changed.
    if let Some(pace) = loopguard::download_brake(&state, user.user_id, &save_id, version).await {
        tracing::warn!(
            user_id = %user.user_id,
            %save_id,
            %game_slug,
            version_num = version,
            downloads_24h = pace.seen,
            retry_after_secs = pace.retry_after_secs,
            "cloud: pacing repeated downloads of the same save version (archive)"
        );
        log_sync_block(
            &state,
            user.user_id,
            "restore_paced",
            &save_id,
            Some(&game_slug),
            0,
        )
        .await;
        return Ok(loopguard::restore_loop_response(pace));
    }

    // Bandwidth gate. Downloads count against the same window as uploads
    // (one quota, one counter). We credit optimistically below since the
    // presigned URL almost always gets used; if the client never fetches
    // it the overcount falls off in 15 min.
    let plan = plan_for_user(&state, user.user_id)
        .await?
        .unwrap_or(Plan::Free);
    let limits = plan.limits();
    if let Err(resp) = bandwidth::check(&state, user.user_id, size.max(0) as u64, &limits).await {
        return Ok(resp);
    }

    let presigned = state
        .storage
        .presign_get(&r2_key, None)
        .await
        .map_err(CloudError::Internal)?;

    sqlx::query(
        "INSERT INTO sync_log (user_id, save_id, version_num, kind, bytes)
             VALUES ($1, $2, $3, 'download', $4)",
    )
    .bind(user.user_id)
    .bind(&save_id)
    .bind(version)
    .bind(size)
    .execute(&state.pool)
    .await?;
    warn_on_repeat_download(&state, user.user_id, &save_id, &game_slug, version).await;
    crate::cloud::product_events::after_download(
        &state,
        user.user_id,
        device_fingerprint(&headers),
        save_id.clone(),
        version,
    );

    if let Err(e) = bandwidth::record(&state.pool, user.user_id, size.max(0) as u64).await {
        tracing::warn!(error = %e, user_id = %user.user_id, "bandwidth: record failed on download");
    }

    Ok(Json(DownloadOut {
        save_id,
        version_num: version,
        sha256,
        size_bytes: size,
        download: presigned,
    })
    .into_response())
}

/// One row in the cloud version history. Mirrors the self-hosted
/// `SnapshotSummary` wire shape (and the agent's `Snapshot`) so the desktop's
/// History view renders cloud and self-hosted snapshots through one type.
#[derive(Debug, Serialize)]
pub struct VersionEntry {
    /// String id for parity with self-hosted (which keys on a UUID). The
    /// version number is unique within a save and all the client needs.
    pub id: String,
    pub save_id: String,
    pub version_num: i64,
    pub parent_version: Option<i64>,
    pub file_count: i64,
    pub total_size_bytes: i64,
    pub is_pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The machine this version came from. `None` on everything uploaded before it
    /// was stored, and by older clients: the history stays quiet rather than
    /// inventarse un equipo.
    pub device_name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub deleted_at: Option<time::OffsetDateTime>,
    /// Kept as a backup past the cap on automatic versions
    /// (`purge::KEEPER_EVERY`). Said only while a cap applies.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keeper: bool,
    /// What the row says about this version: which save it is about, what changed
    /// since the previous one. Absent on everything uploaded before the server
    /// derived it, and the client draws it as it always did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insight: Option<hoard_core::kernel::insight::VersionInsight>,
}

#[derive(Debug, Serialize)]
pub struct VersionCounts {
    pub counts: HashMap<String, i64>,
}

/// `GET /v1/cloud/version-counts`: how many versions each of the user's saves
/// keeps, counted the way [`list_versions`] lists them. The Panel shows one per
/// game and their total, and asking `list_versions` once per save was 1000
/// requests for a 1000-game library, each of them also starting an insight
/// backfill.
pub async fn version_counts(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
) -> Result<Json<VersionCounts>, CloudError> {
    let counts = version_counts_for(&state.pool, user.user_id).await?;
    Ok(Json(VersionCounts { counts }))
}

/// Every save of `user`, with no versions too: a save the server has but with
/// nothing committed yet is a 0, the same as its empty listing.
pub async fn version_counts_for(
    pool: &sqlx::PgPool,
    user: Uuid,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        r#"
        SELECT s.id, COUNT(v.version_num)
          FROM saves s
          LEFT JOIN save_versions v
            ON v.save_id = s.id
           AND v.sha256 <> ''
           AND v.deleted_at IS NULL
         WHERE s.user_id = $1
      GROUP BY s.id
        "#,
    )
    .bind(user)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

#[derive(Debug, Deserialize)]
pub struct ListVersionsQuery {
    #[serde(default)]
    pub include_deleted: bool,
}

/// `GET /v1/cloud/saves/{save_id}/versions`: the full committed version history
/// for a save. The sync manifest only carries the latest version; this
/// surfaces every committed one so History can list and restore any of them.
/// The R2 blobs and `save_versions` rows already persist per version; this
/// just exposes them. Pending (uncommitted, `sha256 = ''`) rows are excluded.
pub async fn list_versions(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(save_id): Path<String>,
    axum::extract::Query(q): axum::extract::Query<ListVersionsQuery>,
) -> Result<Json<Vec<VersionEntry>>, CloudError> {
    let owner: Option<(Uuid, Option<i32>)> = sqlx::query_as(
        "SELECT s.user_id, LEAST(s.max_versions, p.max_versions)
           FROM saves s LEFT JOIN profiles p ON p.user_id = s.user_id
          WHERE s.id = $1",
    )
    .bind(&save_id)
    .fetch_optional(&state.pool)
    .await?;
    let Some((owner, auto_cap)) = owner else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }

    type Row = (
        i64,
        i64,
        Option<i64>,
        i64,
        bool,
        Option<String>,
        time::OffsetDateTime,
        Option<time::OffsetDateTime>,
        Option<sqlx::types::JsonValue>,
        bool,
        Option<i32>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        r#"
        SELECT version_num, size_bytes, parent_version, file_count, is_pinned, device_name, created_at, deleted_at, insight,
               COALESCE(notes, '') IN ('manual', 'pre-restore'),
               pin_order, name
          FROM save_versions
         WHERE save_id = $1
           AND sha256 <> ''
           AND ($2 OR deleted_at IS NULL)
      ORDER BY version_num DESC
        "#,
    )
    .bind(&save_id)
    .bind(q.include_deleted)
    .fetch_all(&state.pool)
    .await?;

    let out = rows
        .into_iter()
        .map(
            |(
                version_num,
                size,
                parent,
                file_count,
                is_pinned,
                device_name,
                created,
                deleted,
                insight,
                deliberate,
                pin_order,
                name,
            )| {
                VersionEntry {
                    id: version_num.to_string(),
                    save_id: save_id.clone(),
                    version_num,
                    parent_version: parent,
                    file_count,
                    total_size_bytes: size,
                    is_pinned,
                    pin_order,
                    name,
                    device_name,
                    created_at: created,
                    deleted_at: deleted,
                    keeper: auto_cap.is_some()
                        && !deliberate
                        && version_num % crate::cloud::purge::KEEPER_EVERY == 0,
                    // Stored state, so a value this binary can't read is a row
                    // without a label, never a failed listing.
                    insight: insight.and_then(|v| serde_json::from_value(v).ok()),
                }
            },
        )
        .collect::<Vec<VersionEntry>>();

    // Label whatever this listing found unlabelled. Everything uploaded before
    // the server derived any of this has no insight, and the history page is
    // exactly where someone notices; computing it here means the next load
    // shows it, without a migration that walks every version of every user.
    let pending: Vec<i64> = out
        .iter()
        .filter(|v: &&VersionEntry| crate::insight::needs_refresh(v.insight.as_ref()))
        .map(|v| v.version_num)
        .take(crate::insight::BACKFILL_PER_LISTING)
        .collect();
    if !pending.is_empty() {
        let pool = state.pool.clone();
        let sid = save_id.clone();
        tokio::spawn(async move {
            for version in pending {
                if let Err(e) = crate::insight::record_cloud(&pool, &sid, version).await {
                    tracing::debug!(error = ?e, save_id = %sid, version, "insight: backfill failed");
                }
            }
        });
    }

    Ok(Json(out))
}

/// `PATCH /v1/cloud/saves/{save_id}/versions/{version}`: secure a version against
/// every automatic cleanup, give it a place at the top of the history, name it.
pub async fn mark_version(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
    Json(marks): Json<VersionMarks>,
) -> Result<axum::http::StatusCode, CloudError> {
    let mut tx = state.pool.begin().await?;
    // The save row is the lock, as in `delete_version`: two devices moving
    // versions at once would each write an order the other never saw.
    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM saves WHERE id = $1 FOR UPDATE")
            .bind(&save_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(owner) = owner else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }

    let found = sqlx::query(
        "UPDATE save_versions
            SET is_pinned = COALESCE($3, is_pinned),
                name = CASE WHEN $4 THEN $5 ELSE name END
          WHERE save_id = $1 AND version_num = $2
            AND sha256 <> '' AND deleted_at IS NULL",
    )
    .bind(&save_id)
    .bind(version)
    .bind(marks.is_pinned)
    .bind(marks.name.is_some())
    .bind(marks.name.as_deref().and_then(clean_version_name))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if found == 0 {
        return Err(CloudError::NotFound("version not found"));
    }

    if let Some(place) = marks.pin_order {
        let top: Vec<i64> = sqlx::query_scalar(
            "SELECT version_num FROM save_versions
              WHERE save_id = $1 AND pin_order IS NOT NULL
                AND sha256 <> '' AND deleted_at IS NULL
              ORDER BY pin_order, version_num DESC",
        )
        .bind(&save_id)
        .fetch_all(&mut *tx)
        .await?;
        let order = reorder_top(&top, version, place);
        sqlx::query(
            "UPDATE save_versions v
                SET pin_order = array_position($2::bigint[], v.version_num::bigint)
              WHERE v.save_id = $1
                AND (v.pin_order IS NOT NULL OR v.version_num = ANY($2::bigint[]))",
        )
        .bind(&save_id)
        .bind(&order)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// How long a blob released by a delete keeps its object before the GC takes
/// it. The quota drops at once either way. The wait is for the user who deletes
/// a game and adds it straight back: the upload finds the rows still there,
/// takes them back without sending a byte, and never races the GC. Two hours
/// and not one, so it outlives a presigned download (`presign_ttl_secs`, 1 h)
/// handed out just before the delete. A whole day, with the GC passing once a
/// day on top, kept 21 GB in R2 that no version used (13-12-2026).
pub(crate) const RELEASE_GRACE_SECS: i64 = 2 * 60 * 60;

/// Run a delete to its end even if the client hangs up. Hyper drops the
/// handler when the connection closes, and a dropped transaction rolls back:
/// the save would survive, and the client's retry would start from scratch
/// and be cut the same way. The largest save in production names 24,791 blobs,
/// and handing that many back holds the transaction for about a minute, because
/// the storage trigger updates `profiles` once per row. Spawned, it commits
/// whether anyone is still waiting or not.
async fn detached<F>(work: F) -> Result<Response, CloudError>
where
    F: std::future::Future<Output = Result<Response, CloudError>> + Send + 'static,
{
    tokio::spawn(work)
        .await
        .map_err(|e| CloudError::Internal(anyhow::anyhow!("delete task: {e}")))?
}

/// `DELETE /v1/cloud/saves/{save_id}/versions/{version}`: drop a single
/// committed version. If it was the save's head, `latest_version_num` is
/// repointed at the highest remaining committed version, and its number is kept
/// in `highest_version_num` so no other version gets it; if none remain the
/// whole save row goes so it stops showing up empty in the manifest.
///
/// Everything happens in one transaction: the version goes, its blob
/// references go with it (see [`blob_refs`]) and the quota drops on commit.
/// The bucket is left to the GC.
pub async fn delete_version(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path((save_id, version)): Path<(String, i64)>,
) -> Result<Response, CloudError> {
    detached(delete_version_now(state, user, save_id, version)).await
}

async fn delete_version_now(
    state: CloudState,
    user: CloudUser,
    save_id: String,
    version: i64,
) -> Result<Response, CloudError> {
    let mut tx = state.pool.begin().await?;
    // Locking the save row serialises this with another delete of the same
    // save, so two of them can't both release the same references.
    let save: Option<(Uuid, Option<time::OffsetDateTime>)> =
        sqlx::query_as("SELECT user_id, archived_at FROM saves WHERE id = $1 FOR UPDATE")
            .bind(&save_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((owner, archived_at)) = save else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }

    let row: Option<(String, bool, bool)> = sqlx::query_as(
        "SELECT r2_key, content_addressed, sha256 <> '' FROM save_versions
          WHERE save_id = $1 AND version_num = $2",
    )
    .bind(&save_id)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((r2_key, content_addressed, committed)) = row else {
        return Err(CloudError::NotFound("version not found"));
    };

    // Only a committed version took references, and an archived save already
    // handed its back.
    let refs = if content_addressed && committed && archived_at.is_none() {
        blob_refs::committed_refs(&mut tx, &save_id, Some(version)).await?
    } else {
        Vec::new()
    };
    sqlx::query("DELETE FROM save_versions WHERE save_id = $1 AND version_num = $2")
        .bind(&save_id)
        .bind(version)
        .execute(&mut *tx)
        .await?;
    blob_refs::release(&mut tx, user.user_id, &refs, RELEASE_GRACE_SECS).await?;

    // Repoint head / drop the save if it's now empty. `MAX` over no rows is one
    // NULL row, not zero rows: decoded as a bare `i64` it failed, and deleting
    // a save's last version answered 500 after the version was already gone.
    let new_head: Option<i64> = sqlx::query_scalar(
        "SELECT MAX(version_num) FROM save_versions WHERE save_id = $1 AND sha256 <> ''",
    )
    .bind(&save_id)
    .fetch_one(&mut *tx)
    .await?;
    match new_head.filter(|v| *v > 0) {
        Some(head) => {
            sqlx::query(
                "UPDATE saves
                    SET highest_version_num = GREATEST(highest_version_num, latest_version_num),
                        latest_version_num = $1, updated_at = now()
                  WHERE id = $2",
            )
            .bind(head)
            .bind(&save_id)
            .execute(&mut *tx)
            .await?;
        }
        None => {
            // Only pending versions can be left, and they hold no references.
            sqlx::query("DELETE FROM saves WHERE id = $1 AND user_id = $2")
                .bind(&save_id)
                .bind(user.user_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;

    if !content_addressed && !r2_key.is_empty() {
        if let Err(e) = state.storage.delete_object(&r2_key).await {
            tracing::warn!(error = %e, r2_key = %r2_key, "cloud delete version: R2 object delete failed");
        }
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `DELETE /v1/cloud/saves/{save_id}`: wipe a cloud save and every version it
/// holds so the user can reclaim storage.
///
/// One transaction: the save's committed versions hand back their blob
/// references, the rows cascade away, and the quota drops on commit. Before,
/// the references were released after the save was already gone, one blob per
/// round trip, tied to the request. A save of 8,900 files took minutes, the
/// client gave up at 60 s, and whatever was left stayed charged with nothing to
/// delete it from: ten Free accounts, up to 976 MB each, found 2026-09-27.
pub async fn delete_save(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(save_id): Path<String>,
) -> Result<Response, CloudError> {
    detached(delete_save_now(state, user, save_id)).await
}

async fn delete_save_now(
    state: CloudState,
    user: CloudUser,
    save_id: String,
) -> Result<Response, CloudError> {
    let mut tx = state.pool.begin().await?;
    let save: Option<(Uuid, Option<time::OffsetDateTime>)> =
        sqlx::query_as("SELECT user_id, archived_at FROM saves WHERE id = $1 FOR UPDATE")
            .bind(&save_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((owner, archived_at)) = save else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }

    // Legacy archive versions: one opaque R2 object each, dropped after the
    // commit so a rollback can't leave rows pointing at deleted bytes.
    let keys: Vec<(String,)> = sqlx::query_as(
        "SELECT r2_key FROM save_versions
            WHERE save_id = $1 AND content_addressed = FALSE AND r2_key <> ''",
    )
    .bind(&save_id)
    .fetch_all(&mut *tx)
    .await?;

    // An archived save handed its references back when it was archived; taking
    // them again would take other saves' references to shared files.
    let refs = if archived_at.is_none() {
        blob_refs::committed_refs(&mut tx, &save_id, None).await?
    } else {
        Vec::new()
    };

    // Cascade: deleting the save removes its save_versions, and with them the
    // `version_files` references and the save's `file_entries` catalogue (FK ON
    // DELETE CASCADE). The two roads meet at `version_files`, and which one
    // Postgres runs first is an accident of trigger OIDs; the reference FK is
    // deferred to commit so it doesn't matter (0058). Every save delete in
    // production failed until it was.
    sqlx::query("DELETE FROM saves WHERE id = $1 AND user_id = $2")
        .bind(&save_id)
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    blob_refs::release(&mut tx, user.user_id, &refs, RELEASE_GRACE_SECS).await?;
    tx.commit().await?;

    // Per-save notices key on the save id and have no foreign key to ride, so
    // a game re-added under the same id would inherit warnings about a folder
    // that no longer exists.
    let _ = crate::cloud::notices::clear_scope(&state.pool, &save_id).await;

    for (key,) in &keys {
        if let Err(e) = state.storage.delete_object(key).await {
            tracing::warn!(error = %e, r2_key = %key, "cloud delete: R2 object delete failed");
        }
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Body for `PATCH /v1/cloud/saves/{save_id}` ??? just the new label.
#[derive(Debug, Deserialize)]
pub struct RenameSaveRequest {
    pub label: String,
}

/// Wire shape mirroring the agent's `Save` struct so the client can
/// deserialize the rename response into the same type self-hosted uses.
/// Omits the optional fields (`user_id`, `snapshot_count`,
/// `total_size_bytes`) ??? the agent struct defaults them on absence.
#[derive(Debug, Serialize)]
pub struct SaveSummary {
    pub id: String,
    pub game_slug: String,
    pub label: String,
    pub latest_version_num: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

/// `PATCH /v1/cloud/saves/{save_id}` ??? rename a cloud save's label. The cloud
/// analogue of the self-hosted `PATCH /v1/saves/{id}`. Enforces
/// The saves row an upload belongs to: `(id, head_version)`, creating it when
/// this really is a new save.
///
/// Two ways a client can be out of step with the row, and the upsert this
/// replaces could only survive one of them at a time:
///
/// * **The label is stale.** Another machine renamed the save; this one still
///   uploads under the name it last saw. Conflicting on
///   `(user_id, game_slug, label)` matched nothing, so Postgres tried a real
///   insert of an `id` that already existed and raised a unique violation on the
///   primary key, surfacing as `cloud cas init: server error (500)` on a save
///   whose only sin was being renamed elsewhere.
/// * **The id is stale.** The client minted its own `save_id` and the row in the
///   cloud has a different one (a re-install, a state wipe, a self-hosted server
///   rebuilt). Conflicting on `id` alone would insert a second row for a
///   `(user, game, label)` that is already taken, and die on *that* constraint
///   instead. One real account had both at once: the desktop's `main` row for a
///   game carried an id the cloud had never heard of, and had been quietly
///   riding the label conflict for months.
///
/// So neither key alone is enough and Postgres takes one conflict target per
/// statement. Resolve first, in the order identity actually runs: the `id` names
/// the row, the label only names a slot within a game.
///
/// The row's label wins over the client's on purpose: adopting the incoming one
/// would silently undo the rename made on the other machine.
pub async fn resolve_save_row(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    user_id: uuid::Uuid,
    game_slug: &str,
    label: &Option<String>,
    backup_only: bool,
    default_cap: Option<i32>,
) -> Result<(String, i64), CloudError> {
    let by_id: Option<(String, i64)> = sqlx::query_as(
        "UPDATE saves SET updated_at = now(), backup_only = $3
         WHERE id = $1 AND user_id = $2
         RETURNING id, latest_version_num",
    )
    .bind(save_id)
    .bind(user_id)
    .bind(backup_only)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(row) = by_id {
        return Ok(row);
    }

    let label = label.clone().unwrap_or_else(|| "default".to_string());
    let by_label: Option<(String, i64)> = sqlx::query_as(
        "UPDATE saves SET updated_at = now(), backup_only = $4
         WHERE user_id = $1 AND game_slug = $2 AND label = $3
         RETURNING id, latest_version_num",
    )
    .bind(user_id)
    .bind(game_slug)
    .bind(&label)
    .bind(backup_only)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(row) = by_label {
        return Ok(row);
    }

    // Genuinely new. The conflict target still matters: two devices can race the
    // first upload of the same save, and the loser has to find the winner's row
    // rather than fail. The cap is only ever written here, never by the
    // conflict branch, so a row that already exists keeps what it has.
    Ok(sqlx::query_as(
        r#"
        INSERT INTO saves (id, user_id, game_slug, label, latest_version_num, backup_only, max_versions)
        VALUES ($1, $2, $3, $4, 0, $5, $6)
        ON CONFLICT (user_id, game_slug, label)
        DO UPDATE SET updated_at = now(), backup_only = EXCLUDED.backup_only
        RETURNING id, latest_version_num
        "#,
    )
    .bind(save_id)
    .bind(user_id)
    .bind(game_slug)
    .bind(&label)
    .bind(backup_only)
    .bind(default_cap)
    .fetch_one(&mut *conn)
    .await?)
}

/// Is this row empty of history? Only asked when a push's base doesn't match the
/// head, and only when that head is 0.
///
/// A head of 0 on a row with no versions at all is not a divergence: there is no
/// version for another device to have advanced past, and nothing a fast-forward
/// could bury. What it actually means is that the client is carrying the cursor
/// of a previous life: the row it used to push to was deleted (a game
/// un-archived and dropped, a purge, an account rebuilt) and the one it is
/// talking to now is the empty row `resolve_save_row` just minted for it.
///
/// Rejecting that as a non-fast-forward is a trap with no exit. The client's
/// base only moves when an upload lands or a reconcile pulls a head, and here
/// neither can ever happen: the upload is refused, and the reconcile finds no
/// remote history to pull. It retries, gets the same 409, and gives up for good
/// after its conflict budget, with the rejection blaming "another device" that
/// does not exist. Worse, the row minted to answer it is rolled back with the
/// refusal, so the next attempt starts from exactly the same nothing.
///
/// Accepting is the safe half of the choice, not the risky one: an empty row has
/// no content to lose, and the push becomes version 1 of a save whose history is
/// genuinely gone.
///
/// Only committed versions count. A pending one is an attempt that never landed,
/// and counting it closed the same trap one step later: in oct-2026 a Deck user
/// deleted every version of `alabaster-dawn`, the next push came through here,
/// died mid-upload on a cache file the running game kept rewriting, and its
/// pending v1 turned every later push into a 409 naming "another device".
pub async fn save_has_no_history(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    head: i64,
) -> Result<bool, CloudError> {
    if head != 0 {
        return Ok(false);
    }
    // `latest_version_num` is the fast answer, but it is bookkeeping; the
    // versions are the fact. Only reached on a mismatch against head 0, so this
    // costs nothing on the hot path.
    let existing: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM save_versions WHERE save_id = $1 AND sha256 <> ''",
    )
    .bind(save_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(existing == 0)
}

/// The number the next version takes: one more than any this save ever gave, not
/// one more than the head, which goes back when the newest version is deleted.
///
/// A save whose every version was deleted lost the row that remembered. Its
/// pusher still knows how far it got, and the other devices got about as far, so
/// the count goes on from there: starting over at 1 left them all "ahead" of
/// every version it would have for a long while.
pub async fn next_version_num(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    head: i64,
    orphaned_cursor: bool,
    base: i64,
) -> Result<i64, CloudError> {
    if orphaned_cursor {
        // The client's word, so within reason.
        return Ok(base.clamp(0, i64::from(i32::MAX)) + 1);
    }
    let highest: i64 = sqlx::query_scalar("SELECT highest_version_num FROM saves WHERE id = $1")
        .bind(save_id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(head.max(highest) + 1)
}

/// The row of the save's head when it holds exactly these files, or `None`.
///
/// The counts come first: the list of a big save is 80,000 rows, and nearly every
/// upload differs from the head by at least a byte.
pub async fn version_holding(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    head: i64,
    logical_size: i64,
    files: &[CasFileEntry],
) -> Result<Option<i64>, CloudError> {
    let version_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM save_versions
          WHERE save_id = $1 AND version_num = $2 AND content_addressed AND sha256 <> ''
            AND file_count = $3 AND size_bytes = $4",
    )
    .bind(save_id)
    .bind(head)
    .bind(files.len() as i64)
    .bind(logical_size)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(version_id) = version_id else {
        return Ok(None);
    };
    let held: std::collections::HashSet<(String, String)> = sqlx::query_as(
        "SELECT relative_path, encode(sha256, 'hex') FROM manifest_files
          WHERE save_id = $1 AND version_num = $2",
    )
    .bind(save_id)
    .bind(head)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let same = held.len() == files.len()
        && files
            .iter()
            .all(|f| held.contains(&(f.relative_path.clone(), f.sha256.clone())));
    Ok(same.then_some(version_id))
}

/// Does this push already carry everything the head has?
///
/// The second question asked of a mismatched base, after `save_has_no_history`,
/// and the one that covers a head with real content. A non-fast-forward is
/// refused to stop a push from burying a version it never saw, but a manifest
/// that lists every (path, sha) the head lists cannot bury it: the content is
/// all still there, in the version about to be written, byte for byte. What the
/// client is doing then is not overwriting the head, it is descending from it
/// with extra files or none.
///
/// This is the same judgement the agent makes for itself when a reconcile tells
/// it "your folder already holds the head" and it rebases onto that head, but
/// made here, from the manifest already in the request, so it also works for
/// clients too old to make it. Those clients could not: reading the head out of
/// a 409 body only landed in ago-2026, and before it a rejection left them
/// knowing they diverged but not from what. One save spent ten days retrying
/// every ten minutes against a head of 2 it already contained.
///
/// A *strict* superset: the push must carry the whole head **and** something of
/// its own. Both halves earn their place. Dropping a file the head has is
/// exactly the burial the 409 exists for, and still gets one. Carrying the head
/// and nothing else is a client that has no new content to write: the agent
/// settles on the head rather than re-uploading it, and minting an identical
/// version here would pad the history for a device that only lost its place.
pub async fn manifest_covers_head(
    conn: &mut sqlx::PgConnection,
    save_id: &str,
    head: i64,
    files: &[CasFileEntry],
) -> Result<bool, CloudError> {
    if head <= 0 {
        return Ok(false);
    }
    let head_files: Vec<(String, String)> = sqlx::query_as(
        "SELECT relative_path, encode(sha256, 'hex') FROM manifest_files
          WHERE save_id = $1 AND version_num = $2",
    )
    .bind(save_id)
    .bind(head)
    .fetch_all(&mut *conn)
    .await?;
    // A head with no manifest rows is not something to reason about: it is a
    // pending version, or one from before content addressing. Say no and let
    // the ordinary rejection stand.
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

#[derive(Debug, Deserialize)]
pub struct SaveMaxVersionsBody {
    /// `null` lifts the save's own cap.
    pub max_versions: Option<i64>,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Serialize)]
pub struct SaveMaxVersionsOut {
    /// The save's own cap on automatic versions. `None` is none.
    pub max_versions: Option<i64>,
    /// The user set it. A save that started with the default and was never
    /// touched says false, and so does one from before caps per save existed.
    pub chosen: bool,
    /// The account's cap on automatic versions. The stricter of the two applies.
    pub account_max_versions: Option<i64>,
    /// Versions deleted by this change, or on `dry_run` how many would be.
    pub pruned: usize,
}

async fn save_cap_row(
    state: &CloudState,
    user_id: Uuid,
    save_id: &str,
) -> Result<(Option<i32>, bool, Option<i32>), CloudError> {
    sqlx::query_as(
        "SELECT s.max_versions, s.max_versions_set_at IS NOT NULL, p.max_versions
           FROM saves s JOIN profiles p ON p.user_id = s.user_id
          WHERE s.id = $1 AND s.user_id = $2",
    )
    .bind(save_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(CloudError::NotFound("save not found"))
}

/// `GET /v1/cloud/saves/{save_id}/max-versions`.
pub async fn get_save_max_versions(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(save_id): Path<String>,
) -> Result<Json<SaveMaxVersionsOut>, CloudError> {
    let (cap, chosen, account) = save_cap_row(&state, user.user_id, &save_id).await?;
    Ok(Json(SaveMaxVersionsOut {
        max_versions: cap.map(i64::from),
        chosen,
        account_max_versions: account.map(i64::from),
        pruned: 0,
    }))
}

/// `PUT /v1/cloud/saves/{save_id}/max-versions`: set, or lift with `null`, one
/// save's cap on automatic versions, and prune it at once. With `dry_run`
/// nothing is written and `pruned` is the count the confirmation shows.
/// Lifting or raising it never deletes anything: the account's cap, if any,
/// already applied.
pub async fn set_save_max_versions(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(save_id): Path<String>,
    Json(body): Json<SaveMaxVersionsBody>,
) -> Result<Json<SaveMaxVersionsOut>, CloudError> {
    if let Some(n) = body.max_versions {
        if !(1..=10_000).contains(&n) {
            return Err(CloudError::BadRequest(
                "max_versions must be between 1 and 10000".into(),
            ));
        }
    }
    let (cap, chosen, account) = save_cap_row(&state, user.user_id, &save_id).await?;

    if body.dry_run {
        let pruned = crate::cloud::purge::count_version_cap_change(
            &state,
            user.user_id,
            Some(&save_id),
            crate::cloud::purge::CapChange::Save {
                cap: body.max_versions,
            },
        )
        .await?;
        return Ok(Json(SaveMaxVersionsOut {
            max_versions: cap.map(i64::from),
            chosen,
            account_max_versions: account.map(i64::from),
            pruned: pruned.max(0) as usize,
        }));
    }

    sqlx::query(
        "UPDATE saves SET max_versions = $1, max_versions_set_at = now()
          WHERE id = $2 AND user_id = $3",
    )
    .bind(body.max_versions.map(|n| n as i32))
    .bind(&save_id)
    .bind(user.user_id)
    .execute(&state.pool)
    .await?;

    let pruned =
        crate::cloud::purge::prune_version_caps(&state, user.user_id, Some(&save_id)).await?;
    Ok(Json(SaveMaxVersionsOut {
        max_versions: body.max_versions,
        chosen: true,
        account_max_versions: account.map(i64::from),
        pruned,
    }))
}

/// `UNIQUE(user_id, game_slug, label)` -> 409 on collision. R2 keys are keyed
/// by `save_id` + version (not by label), so no blob rename is needed ??? just
/// the DB row.
pub async fn rename_save(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(save_id): Path<String>,
    Json(body): Json<RenameSaveRequest>,
) -> Result<Json<SaveSummary>, CloudError> {
    let new_label = body.label.trim();
    if new_label.is_empty() {
        return Err(CloudError::BadRequest("label can't be empty".to_string()));
    }

    // Owner check ??? never trust a save_id from the request.
    let row: Option<(Uuid, String, String)> =
        sqlx::query_as("SELECT user_id, game_slug, label FROM saves WHERE id = $1")
            .bind(&save_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((owner, game_slug, old_label)) = row else {
        return Err(CloudError::NotFound("save not found"));
    };
    if owner != user.user_id {
        return Err(CloudError::Forbidden("save belongs to a different user"));
    }

    if new_label == old_label {
        // No-op: return the current state without touching the DB.
        return fetch_save_summary(&state, &save_id, &game_slug).await;
    }

    // UPDATE with UNIQUE(user_id, game_slug, label) -> 409 on collision.
    let result = sqlx::query(
        "UPDATE saves SET label = $1, updated_at = now() WHERE id = $2 AND user_id = $3",
    )
    .bind(new_label)
    .bind(&save_id)
    .bind(user.user_id)
    .execute(&state.pool)
    .await;

    match result {
        Ok(_) => {}
        Err(e) => {
            if e.to_string().contains("unique") || e.to_string().contains("UNIQUE") {
                return Err(CloudError::Conflict("label collision"));
            }
            return Err(CloudError::Db(e));
        }
    }

    fetch_save_summary(&state, &save_id, &game_slug).await
}

/// Fetch the current state of a save row for the rename response.
async fn fetch_save_summary(
    state: &CloudState,
    save_id: &str,
    game_slug: &str,
) -> Result<Json<SaveSummary>, CloudError> {
    let (label, latest_version_num, created_at, updated_at): (
        String,
        i64,
        time::OffsetDateTime,
        time::OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT label, latest_version_num, created_at, updated_at FROM saves WHERE id = $1",
    )
    .bind(save_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(SaveSummary {
        id: save_id.to_string(),
        game_slug: game_slug.to_string(),
        label,
        latest_version_num,
        created_at,
        updated_at,
    }))
}

/// Delete the blobs an abandoned `cas_init` uploaded and the retry no longer
/// wants. Only those: a sha the new manifest still names is about to be
/// committed, and dedup means one this account references anywhere else is a
/// live file of some other version.
///
/// Fails closed. The keep-set comes from a query, and a query that errors
/// returns no rows; treating that as "nothing is referenced" would delete every
/// candidate, which is how a cleanup takes an account's saves with it. So an
/// error here skips the whole pass and leaves the bytes for another day.
async fn collect_abandoned_blobs(
    state: &CloudState,
    user_id: Uuid,
    stale: &[String],
    keeping: &[CasFileEntry],
) {
    let drop = match abandoned_blobs_to_drop(&state.pool, user_id, stale, keeping).await {
        Ok(shas) => shas,
        Err(e) => {
            tracing::warn!(error = %e, %user_id, "cas_init: abandoned-blob check failed, leaving them");
            return;
        }
    };
    let mut gone = 0usize;
    for sha in &drop {
        let key = r2::key_for_blob(user_id, sha);
        match state.storage.delete_object(&key).await {
            Ok(()) => gone += 1,
            Err(e) => {
                tracing::warn!(error = %e, r2_key = %key, "cas_init: abandoned blob delete failed")
            }
        }
    }
    if gone > 0 {
        tracing::info!(%user_id, blobs = gone, "cas_init: cleaned up an abandoned attempt");
    }
}

/// Delete the objects at `shas` that no `cloud_blobs` row owns, so a conditional
/// PUT can write them. Fails closed like [`collect_abandoned_blobs`]: if the
/// owners can't be read, nothing is deleted and the upload may meet a 412.
async fn clear_unowned_blobs(state: &CloudState, user_id: Uuid, shas: &[String]) {
    if shas.is_empty() {
        return;
    }
    let owned: std::collections::HashSet<String> = match sqlx::query_scalar(
        "SELECT encode(sha256, 'hex') FROM cloud_blobs
          WHERE user_id = $1
            AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user_id)
    .bind(shas)
    .fetch_all(&state.pool)
    .await
    {
        Ok(rows) => rows.into_iter().collect(),
        Err(e) => {
            tracing::warn!(error = %e, %user_id, "cas_init: owner check failed, leaving the old attempt's blobs");
            return;
        }
    };
    for sha in shas.iter().filter(|s| !owned.contains(*s)) {
        let key = r2::key_for_blob(user_id, sha);
        if let Err(e) = state.storage.delete_object(&key).await {
            tracing::warn!(error = %e, r2_key = %key, "cas_init: clearing an old attempt's blob failed");
        }
    }
}

/// Which of `stale` are safe to delete: promised by the attempt being replaced,
/// absent from the manifest replacing it, and referenced nowhere else in the
/// account. The error is propagated rather than swallowed into an empty answer,
/// because an empty answer here means "delete nothing" and a failed query must
/// not be able to mean "delete everything".
pub async fn abandoned_blobs_to_drop(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    stale: &[String],
    keeping: &[CasFileEntry],
) -> Result<Vec<String>, sqlx::Error> {
    let fresh: std::collections::HashSet<&str> =
        keeping.iter().map(|f| f.sha256.as_str()).collect();
    let dropped: Vec<String> = stale
        .iter()
        .filter(|s| !fresh.contains(s.as_str()))
        .cloned()
        .collect();
    if dropped.is_empty() {
        return Ok(Vec::new());
    }

    // Dedup means a sha from the dead attempt can be some other version's live
    // file, so both the manifest catalogue and the blob table get a say.
    let referenced: Vec<String> = sqlx::query_scalar(
        "SELECT encode(e.sha256, 'hex')
           FROM file_entries e
           JOIN saves s ON s.id = e.save_id
          WHERE s.user_id = $1
            AND e.sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))
         UNION
         SELECT encode(b.sha256, 'hex')
           FROM cloud_blobs b
          WHERE b.user_id = $1
            AND b.sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user_id)
    .bind(&dropped)
    .fetch_all(pool)
    .await?;

    let referenced: std::collections::HashSet<String> = referenced.into_iter().collect();
    Ok(dropped
        .into_iter()
        .filter(|s| !referenced.contains(s))
        .collect())
}

/// Record a rejected sync in `sync_log` so failed syncs land in the same
/// analytics stream as successful uploads/downloads. `kind` is `'quota_block'`
/// (over storage limit), `'bandwidth_block'` (over the moving bandwidth
/// window) or `'save_too_large'` (over the per-save cap). All three extend the
/// enum documented in migration 0006; the column is plain TEXT with no CHECK,
/// so a new kind needs no migration. Without this a sync that 402/413/429s
/// leaves no trace and the failure rate is invisible.
///
/// `'save_too_large'` was added in sep-2026, after a read of prod found 24
/// accounts hitting the per-save cap and not one of them visible in the quota
/// metrics: only `paced_quota_reject` wrote here, so a 413 was counted nowhere.
/// The rejections it hides are not marginal: they are whole Wine prefixes and
/// game installs picked up as a save, which is a detection bug wearing a quota
/// error, and it stayed invisible for as long as nothing logged it.
///
/// Best-effort: a logging failure must never turn a clean rejection into a 500.
/// The FK `save_id` column stays NULL because on the init paths the `saves` row
/// may not exist yet; the save id and game slug always ride in `metadata`.
async fn log_sync_block(
    state: &CloudState,
    user_id: Uuid,
    kind: &str,
    save_id: &str,
    game_slug: Option<&str>,
    bytes: u64,
) {
    let meta = serde_json::json!({ "save_id": save_id, "game_slug": game_slug }).to_string();
    if let Err(e) = sqlx::query(
        "INSERT INTO sync_log (user_id, kind, bytes, metadata)
             VALUES ($1, $2, $3, $4::jsonb)",
    )
    .bind(user_id)
    .bind(kind)
    .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
    .bind(meta)
    .execute(&state.pool)
    .await
    {
        tracing::warn!(error = %e, %user_id, %kind, "failed to record sync block in sync_log");
    }
    crate::cloud::product_events::sync_block(state, user_id, kind, save_id, game_slug, bytes);
}

fn device_fingerprint(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get("x-hoard-device-fp")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Best-effort delete of the objects a commit uploaded and the quota then
/// refused, so they can't sit in the bucket unaccounted.
///
/// A sha that has a row by now stays. Another version committed the same file
/// meanwhile (one folder tracked as two games, both uploading at once), and the
/// object is that version's data now. When the rows can't be read, nothing is
/// deleted: an orphan costs storage, a deleted object someone references costs
/// a save.
async fn discard_refused_blobs(
    state: &CloudState,
    user_id: Uuid,
    fresh: &BTreeMap<String, i64>,
    patch_of: &HashMap<String, (String, String)>,
    lepton_shas: &std::collections::HashSet<String>,
    v3_shas: &std::collections::HashSet<String>,
) {
    let shas: Vec<String> = fresh.keys().cloned().collect();
    let kept: std::collections::HashSet<String> = match sqlx::query_scalar(
        "SELECT encode(sha256, 'hex') FROM cloud_blobs
              WHERE user_id = $1
                AND sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))",
    )
    .bind(user_id)
    .bind(&shas)
    .fetch_all(&state.pool)
    .await
    {
        Ok(rows) => rows.into_iter().collect(),
        Err(e) => {
            tracing::warn!(error = %e, %user_id, "cas_commit: kept refused blobs, could not tell which are claimed");
            return;
        }
    };
    let mut cleanup = Vec::with_capacity(shas.len());
    for sha in shas.into_iter().filter(|s| !kept.contains(s)) {
        let storage = state.storage.clone();
        let key = match patch_of.get(&sha) {
            Some((base, enc)) => r2::key_for_row(user_id, &sha, Some(base), Some(enc)),
            None if lepton_shas.contains(&sha) => r2::key_for_lepton(user_id, &sha),
            None if v3_shas.contains(&sha) => r2::key_for_v3(user_id, &sha),
            None => r2::key_for_blob(user_id, &sha),
        };
        cleanup.push(async move {
            if let Err(e) = storage.delete_object(&key).await {
                tracing::warn!(error = %e, sha = %sha, "cas_commit: orphan blob cleanup after quota reject failed");
            }
        });
    }
    futures::stream::iter(cleanup)
        .buffer_unordered(BLOB_CONCURRENCY)
        .for_each(|()| async {})
        .await;
}

/// A quota refusal, plus a wait once the account has been refused often enough
/// this hour to prove that nobody on the other end is listening.
///
/// The plain 402 stays the default, and it is the honest answer: an account
/// that fills up earns one refusal per tracked save on the sweep that
/// discovers it, and a dozen refusals in ten seconds is a library, not a loop.
/// What stops being honest is answering the same 402 to the same client 342
/// times in three hours (aug-2026, one account; 148 in a day, another). Every
/// client shipped up to v1.1.2 reads that 402 as a failure of *this* save and
/// comes straight back with the next one. Those same clients do understand a
/// 429, so past the threshold that is what they get.
///
/// The quota figures are reloaded for the paced body rather than pulled out of
/// `plain`, because by then it is a serialised `Response` and there is nothing
/// left to read. A window that says "slow down" without saying "you are full"
/// sends the user looking for a network problem they don't have.
async fn paced_quota_reject(
    state: &CloudState,
    user_id: Uuid,
    save_id: &str,
    game_slug: Option<&str>,
    requested: u64,
    plain: Response,
) -> Response {
    log_sync_block(state, user_id, "quota_block", save_id, game_slug, requested).await;
    let Some(pace) = loopguard::quota_brake(state, user_id).await else {
        return plain;
    };
    tracing::warn!(
        %user_id,
        %save_id,
        blocks_last_hour = pace.seen,
        retry_after_secs = pace.retry_after_secs,
        "cloud: pacing a full account that keeps retrying"
    );
    let detail = match quota::load(&state.pool, user_id).await {
        Ok(Some((_, info))) => serde_json::json!({
            "plan": info.plan,
            "used_bytes": info.used_bytes,
            "limit_bytes": info.limit_bytes,
            "requested_bytes": requested,
            "upgrade_url": state
                .config
                .cloud
                .as_ref()
                .map(|c| c.upgrade_url.clone())
                .unwrap_or_else(crate::config::default_upgrade_url),
        }),
        _ => serde_json::json!({ "requested_bytes": requested }),
    };
    loopguard::quota_paced_response(pace, detail)
}

/// How many downloads of the *same* (user, save, version) inside 24h stop
/// looking like a user and start looking like a loop.
///
/// Deliberately lax, because it's allowed to be: this only writes a log line.
/// Re-restoring one version two or three times in a day is ordinary: testing a
/// save, hopping between machines, undoing a bad session. By five there's no
/// benign reading left. A false positive costs one WARN; a false negative cost
/// us eight days and ~60 GB/day of the July-2026 incident, so if this number is
/// wrong it's wrong on the high side.
///
/// Note the interaction with the client-side escalating backoff (hoard-agent's
/// `AUTO_RESTORE_FAILURE_BACKOFF_SECS`): a *fixed* client now retries ~24×/day
/// at worst, not ~1440×, so reaching 5 takes far longer than it did during the
/// incident. That's the point: the threshold still trips, but tripping now
/// means "this has been broken for a while", which is exactly the signal an
/// operator wants. An old or third-party client with no backoff still trips it
/// within minutes.
const REPEAT_DOWNLOAD_WARN_THRESHOLD: i64 = 5;

/// Emit an operator signal when the same save version is downloaded over and
/// over by the same user inside 24h.
///
/// Only a log line, the *first* of two thresholds on the same signal. This one
/// is allowed to cry wolf at five, because all it costs is a WARN and its job is
/// to stop the loop being invisible (it was found by chance, eight days and
/// 10,6 GB in). The one that changes what the client gets lives in
/// [`crate::cloud::loopguard`] and sits higher up, at eight, where no benign
/// reading survives. Keep them in that order: a signal that only ever fires
/// together with the brake tells an operator nothing they can act on early.
///
/// Best-effort by construction: if the count query hiccups we log at debug and
/// move on. Failing a paid download because an observability query timed out
/// would be a worse bug than the one this detects.
async fn warn_on_repeat_download(
    state: &CloudState,
    user_id: Uuid,
    save_id: &str,
    game_slug: &str,
    version: i64,
) {
    // Counts the row the caller just inserted, so `n` is "including this one".
    // Backed by idx_sync_log_repeat_download (migration 0034).
    let row: Result<(i64,), _> = sqlx::query_as(
        "SELECT count(*) FROM sync_log
             WHERE user_id = $1 AND save_id = $2 AND version_num = $3
               AND kind = 'download' AND at > now() - interval '24 hours'",
    )
    .bind(user_id)
    .bind(save_id)
    .bind(version)
    .fetch_one(&state.pool)
    .await;
    match row {
        Ok((n,)) if n >= REPEAT_DOWNLOAD_WARN_THRESHOLD => {
            tracing::warn!(
                %user_id,
                %save_id,
                %game_slug,
                version_num = version,
                downloads_24h = n,
                "cloud: repeated downloads of the same save version — possible client restore loop"
            );
        }
        Ok(_) => {}
        Err(e) => {
            tracing::debug!(
                error = %e,
                %user_id,
                %save_id,
                "cloud: repeat-download counter query failed; ignoring"
            );
        }
    }
}

/// Tiny one-query helper to fetch a user's plan tag without going through
/// the full quota::load pipeline. Used by paths that need the plan but
/// don't need (yet) the storage figures.
/// Plan plus the limits actually in force for the per-save gates: the cap is
/// the user's to move, so reading the plan alone would enforce a number they
/// changed. One query, same cost as the plan lookup it replaces.
async fn save_limits_for_user(
    state: &CloudState,
    user_id: Uuid,
) -> Result<Option<(Plan, u64)>, CloudError> {
    let row: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT plan, max_save_size_bytes FROM profiles WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?;
    Ok(row.map(|(plan_s, cap)| {
        let plan = Plan::from_str(&plan_s).unwrap_or(Plan::Free);
        (
            plan,
            crate::cloud::plans::resolved_save_size_limit(plan, cap),
        )
    }))
}

async fn plan_for_user(state: &CloudState, user_id: Uuid) -> Result<Option<Plan>, CloudError> {
    let row: Option<(String,)> = sqlx::query_as("SELECT plan FROM profiles WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(&state.pool)
        .await?;
    Ok(row.map(|r| Plan::from_str(&r.0).unwrap_or(Plan::Free)))
}

#[cfg(test)]
mod charge_tests {
    use super::*;

    /// A raw upload is charged what R2 says it holds, and that has to be what
    /// the client declared.
    #[test]
    fn a_raw_blob_is_charged_what_actually_landed() {
        let (charged, stored) = charge_for_blob("aa", 4096, 4096, false).expect("accepted");
        assert_eq!(charged, 4096);
        assert_eq!(
            stored, None,
            "nothing to record: the object is its own size"
        );
    }

    /// Declaring ten bytes and PUTting 4 KiB, charged the 4 KiB, would keep the
    /// quota right and still let a save past the per-save cap, checked at init
    /// on the declared sizes. Smaller is refused too: it can't be the file the
    /// sha names.
    #[test]
    fn a_raw_blob_of_another_size_is_refused() {
        assert!(charge_for_blob("aa", 10, 4096, false).is_err());
        assert!(charge_for_blob("aa", 4096, 10, false).is_err());
    }

    /// A compressed upload is charged the raw size, so the quota keeps meaning
    /// "the size of my saves" rather than moving with how well a given game
    /// happens to compress. The compressed size is recorded separately, which
    /// is what the sweep would have written had it got there first.
    #[test]
    fn a_compressed_blob_is_charged_raw_and_records_what_it_stores() {
        let (charged, stored) = charge_for_blob("bb", 10_000, 2_500, true).expect("accepted");
        assert_eq!(
            charged, 10_000,
            "the user pays for their save, not for zstd"
        );
        assert_eq!(stored, Some(2_500), "and we keep what it really costs us");
    }

    /// The whole anti-abuse property in one case. Compression cannot inflate, so
    /// an object larger than the raw size it claims is lying or broken. Refusing
    /// it is what stops "declare one byte, store a gigabyte": the charge can
    /// never come out below what R2 actually holds.
    #[test]
    fn a_blob_that_stores_more_than_it_declared_is_refused() {
        let err = charge_for_blob("cc", 1, 1_000_000_000, true).expect_err("must refuse");
        let msg = format!("{err:?}");
        assert!(
            msg.contains("declared"),
            "the refusal should say what was claimed: {msg}"
        );
    }

    /// The boundary is allowed: an incompressible blob can come back the same
    /// size it went in, and that is a normal outcome, not an attack.
    #[test]
    fn storing_exactly_the_declared_size_is_fine() {
        let (charged, stored) = charge_for_blob("dd", 4096, 4096, true).expect("accepted");
        assert_eq!(charged, 4096);
        assert_eq!(stored, Some(4096));
    }

    #[tokio::test]
    async fn verify_zstd_stream_tells_real_zstd_from_raw_and_corrupt() {
        let raw = b"repeated save bytes repeated save bytes repeated save bytes".repeat(64);
        let sha = hex::encode(Sha256::digest(&raw));
        let compressed = zstd::encode_all(&raw[..], 3).unwrap();

        // Valid zstd stream matching declared size and sha.
        assert!(verify_zstd_stream(
            tokio::io::BufReader::new(std::io::Cursor::new(compressed.clone())),
            &sha,
            raw.len() as i64,
        )
        .await
        .unwrap());

        // Plain raw bytes (e.g. from a 412 race where an earlier client wrote raw).
        assert!(!verify_zstd_stream(
            tokio::io::BufReader::new(std::io::Cursor::new(raw.clone())),
            &sha,
            raw.len() as i64,
        )
        .await
        .unwrap());

        // Raw bytes that happen to start with zstd magic but are not valid zstd.
        let mut fake_magic = ZSTD_MAGIC.to_vec();
        fake_magic.extend_from_slice(&[0xff, 0x00, 0x11, 0x22, 0x33]);
        let fake_sha = hex::encode(Sha256::digest(&fake_magic));
        assert!(!verify_zstd_stream(
            tokio::io::BufReader::new(std::io::Cursor::new(fake_magic)),
            &fake_sha,
            9,
        )
        .await
        .unwrap());

        // Valid zstd stream whose decompressed size exceeds declared size.
        assert!(!verify_zstd_stream(
            tokio::io::BufReader::new(std::io::Cursor::new(compressed.clone())),
            &sha,
            (raw.len() - 1) as i64,
        )
        .await
        .unwrap());

        // Valid zstd stream with mismatched sha.
        assert!(!verify_zstd_stream(
            tokio::io::BufReader::new(std::io::Cursor::new(compressed)),
            &"0".repeat(64),
            raw.len() as i64,
        )
        .await
        .unwrap());
    }
}

#[cfg(test)]
mod blocked_install_tests {
    use super::*;

    fn files(n: usize, each: i64) -> Vec<CasFileEntry> {
        (0..n)
            .map(|i| CasFileEntry {
                relative_path: format!("Data/{i}.xml"),
                sha256: format!("{i:064x}"),
                size_bytes: each,
                modified_at: None,
            })
            .collect()
    }

    const LIST: &str = "aaa, bbb ,ccc";

    #[test]
    fn a_listed_install_is_refused_by_file_count_or_by_size() {
        assert!(blocked_install(LIST, "bbb", &files(15_626, 100)));
        // 59 files and 10 GB: an install made of a few huge archives.
        assert!(blocked_install(LIST, "aaa", &files(59, 180 << 20)));
    }

    #[test]
    fn the_same_save_pointed_at_its_saves_syncs_again() {
        assert!(!blocked_install(LIST, "bbb", &files(12, 2 << 20)));
    }

    /// Production sets the list as a secret, so it arrives through figment's
    /// environment provider, which turns values it can read as numbers or
    /// arrays into those. A list it reshaped would not parse into the `String`,
    /// and a config that does not parse is a server that does not boot.
    #[test]
    fn the_list_parses_from_the_environment() {
        use figment::{providers::Env, Figment};

        let ids = "0b9a3c1e-5d2f-4e7a-9c11-2f6d8e4a7b30,f1e2d3c4-b5a6-4978-8a1b-c2d3e4f50617";
        std::env::set_var("HOARDTESTBLOCKED__CLOUD__BLOCKED_SAVES", ids);
        #[derive(serde::Deserialize)]
        struct Root {
            cloud: crate::config::CloudConfig,
        }
        let root: Root = Figment::new()
            .merge(Env::prefixed("HOARDTESTBLOCKED__").split("__"))
            .extract()
            .expect("config parses");
        assert_eq!(root.cloud.blocked_saves, ids);
        assert!(blocked_install(
            &root.cloud.blocked_saves,
            "f1e2d3c4-b5a6-4978-8a1b-c2d3e4f50617",
            &files(15_626, 100)
        ));
    }

    #[test]
    fn nothing_outside_the_list_is_touched() {
        assert!(!blocked_install(LIST, "ddd", &files(15_626, 1 << 20)));
        assert!(!blocked_install("", "", &files(15_626, 1 << 20)));
        assert!(!blocked_install("aaa,,", "", &files(15_626, 1 << 20)));
    }
}

#[cfg(test)]
mod caps_new_saves_tests {
    use super::*;
    use crate::config::CloudConfig;

    const LISTED: &str = "0b9a3c1e-5d2f-4e7a-9c11-2f6d8e4a7b30";
    const OTHER: &str = "f1e2d3c4-b5a6-4978-8a1b-c2d3e4f50617";

    fn uuid(s: &str) -> Uuid {
        s.parse().unwrap()
    }

    /// Arrives as a secret, through figment's environment provider, like
    /// `blocked_saves`: a list it reshaped would keep the server from booting.
    #[test]
    fn the_list_caps_only_its_accounts_while_the_switch_is_off() {
        use figment::{providers::Env, Figment};

        let list = format!(" {}, ,{} ", LISTED.to_uppercase(), "not-a-uuid");
        std::env::set_var("HOARDTESTCAPUSERS__CLOUD__SAVE_VERSION_CAP_USERS", &list);
        #[derive(serde::Deserialize)]
        struct Root {
            cloud: CloudConfig,
        }
        let root: Root = Figment::new()
            .merge(Env::prefixed("HOARDTESTCAPUSERS__").split("__"))
            .extract()
            .expect("config parses");
        assert!(!root.cloud.save_version_cap_default);
        assert!(caps_new_saves(&root.cloud, uuid(LISTED)));
        assert!(!caps_new_saves(&root.cloud, uuid(OTHER)));
    }

    #[test]
    fn the_switch_caps_everyone_and_an_empty_list_nobody() {
        let off = CloudConfig::default();
        assert!(!caps_new_saves(&off, uuid(OTHER)));
        let on = CloudConfig {
            save_version_cap_default: true,
            ..CloudConfig::default()
        };
        assert!(caps_new_saves(&on, uuid(OTHER)));
    }
}
