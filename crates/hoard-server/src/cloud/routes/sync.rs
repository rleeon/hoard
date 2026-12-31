//! `/v1/cloud/sync`: manifest endpoint. Clients call this on startup and
//! periodically to learn which versions exist on the server side.

use crate::cloud::auth::CloudUser;
use crate::cloud::errors::CloudError;
use crate::cloud::state::CloudState;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{extract::State, response::Json, Extension};
use serde::Serialize;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ManifestEntry {
    pub save_id: String,
    pub game_slug: String,
    pub label: String,
    pub latest_version_num: i64,
    /// Parent of the latest version (`None` = root). Lets a syncing device
    /// see the DAG edge without a per-version round-trip.
    pub latest_parent_version: Option<i64>,
    pub latest_size_bytes: i64,
    /// Files inside the latest version's archive (0 = unknown, e.g. uploaded
    /// by a client predating file-count reporting). Lets the History view show
    /// "N archivos" for cloud saves.
    pub latest_file_count: i64,
    pub latest_sha256: String,
    /// When the latest version was made: every app shows it as the last copy and sorts
    /// by it. Not the row's own `updated_at`, which moves with a rename, or when a
    /// device asks about files that are already here.
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct Manifest {
    pub generated_at: String,
    pub saves: Vec<ManifestEntry>,
}

pub async fn manifest(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    headers: HeaderMap,
) -> Result<Response, CloudError> {
    let (saves, fingerprint) = saves_and_fingerprint(&state.pool, user.user_id).await?;
    // The fingerprint stands for the whole list, so it doubles as its ETag:
    // ~95% of polls change nothing and get a bodyless 304 (~7.8 KB otherwise).
    let etag = fingerprint.and_then(|fp| HeaderValue::from_str(&format!("\"{fp}\"")).ok());
    if let Some(tag) = &etag {
        if headers.get(header::IF_NONE_MATCH) == Some(tag) {
            return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, tag.clone())]).into_response());
        }
    }
    let mut resp = Json(Manifest {
        generated_at: OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        saves,
    })
    .into_response();
    if let Some(tag) = etag {
        resp.headers_mut().insert(header::ETAG, tag);
    }
    Ok(resp)
}

// ---- poll cache
//
// Every installed client polls this route once a minute, and almost every
// answer is the list it got the minute before. Sending that list whole each
// time came to ~200 MB a day out of the Supabase pooler (61.7k polls a day,
// 16 rows each, ~200 B a row), on its own more than the free plan's 5 GB of
// monthly egress, which the org overran (101%) on 2026-09-13. So the database
// first answers with a fingerprint of the list, one short row, and the list
// itself only travels when the fingerprint moves.
//
// Nothing in Rust has to remember to invalidate this: triggers on `saves` and
// `save_versions` log every write that can change the list (migration 0080),
// and the fingerprint is read from that log on every poll. The list is read
// after the fingerprint, so a cached pair can hold rows newer than its
// fingerprint (one wasted read on the next poll) but never older ones.

/// Backstop in case the fingerprint ever misses a change: one full read per
/// user per half hour, whatever it says.
const MAX_CACHE_AGE: Duration = Duration::from_secs(30 * 60);

struct Cached {
    fingerprint: String,
    fetched_at: Instant,
    saves: Vec<ManifestEntry>,
}

/// Per process, which is per machine: the cloud runs on exactly one.
static CACHE: LazyLock<Mutex<HashMap<Uuid, Cached>>> = LazyLock::new(Default::default);

// `backup_only` saves are hidden from the manifest pull: other devices won't
// see them, so the agent won't auto-restore the file. The save is still
// uploadable and downloadable through the explicit per-id endpoints; that's
// the data-saver toggle.
const SCOPE: &str = "
      FROM saves s
 LEFT JOIN save_versions sv
        ON sv.save_id = s.id AND sv.version_num = s.latest_version_num
     WHERE s.user_id = $1 AND s.backup_only = false
       AND s.archived_at IS NULL";

/// The list this route serves, from the cache when nothing has changed.
pub async fn saves_for(pool: &PgPool, user_id: Uuid) -> Result<Vec<ManifestEntry>, CloudError> {
    Ok(saves_and_fingerprint(pool, user_id).await?.0)
}

/// [`saves_for`] plus the fingerprint it was checked against, `None` when that
/// query failed.
pub async fn saves_and_fingerprint(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<(Vec<ManifestEntry>, Option<String>), CloudError> {
    // A fingerprint that fails costs the saving, never the answer.
    let fingerprint = match fingerprint(pool, user_id).await {
        Ok(fp) => Some(fp),
        Err(e) => {
            tracing::warn!(error = %e, "sync fingerprint failed, sending the full list");
            None
        }
    };
    if let Some(fp) = &fingerprint {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = cache.get(&user_id) {
            if c.fingerprint == *fp && c.fetched_at.elapsed() < MAX_CACHE_AGE {
                return Ok((c.saves.clone(), fingerprint));
            }
        }
    }

    let saves = load(pool, user_id).await?;
    if let Some(fp) = &fingerprint {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        // Users who stopped polling fall out, so the map holds who is online
        // rather than everyone ever seen.
        cache.retain(|_, c| c.fetched_at.elapsed() < MAX_CACHE_AGE);
        cache.insert(
            user_id,
            Cached {
                fingerprint: fp.clone(),
                fetched_at: Instant::now(),
                saves: saves.clone(),
            },
        );
    }
    Ok((saves, fingerprint))
}

/// One short row standing for the whole list: a hash of the account's change
/// log. Why count, sum and time rather than the newest id is in migration 0080.
/// Not a hash of the list itself: that reads the latest version of every save
/// on every poll, 3.2 s for an account with 642 of them.
pub async fn fingerprint(pool: &PgPool, user_id: Uuid) -> Result<String, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(md5(count(*) || ':' || sum(id) || ':' || max(at)), '')
           FROM save_list_changes
          WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// Keep the newest change per account, and none for accounts that are gone.
/// Pruning moves the fingerprint of every account it touches, so it runs once
/// a day: those accounts read their list once more, and only they had changes
/// that day anyway.
///
/// `only` narrows it to one account, for a test sharing its database.
pub async fn prune_changes(pool: &PgPool, only: Option<Uuid>) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "DELETE FROM save_list_changes c
          WHERE ($1::uuid IS NULL OR c.user_id = $1)
            AND (EXISTS (SELECT 1 FROM save_list_changes n
                          WHERE n.user_id = c.user_id AND n.id > c.id)
                 OR NOT EXISTS (SELECT 1 FROM profiles p WHERE p.user_id = c.user_id))",
    )
    .bind(only)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

pub fn spawn_prune(pool: PgPool) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(25 * 60)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
        loop {
            tick.tick().await;
            match prune_changes(&pool, None).await {
                Ok(n) => tracing::info!(rows = n, "sync: pruned the list change log"),
                Err(e) => tracing::warn!(error = %e, "sync: pruning the list change log failed"),
            }
        }
    });
}

#[doc(hidden)]
pub fn cached_fingerprint(user_id: Uuid) -> Option<String> {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&user_id)
        .map(|c| c.fingerprint.clone())
}

async fn load(pool: &PgPool, user_id: Uuid) -> Result<Vec<ManifestEntry>, CloudError> {
    let sql = format!(
        "SELECT s.id, s.game_slug, s.label, s.latest_version_num,
                COALESCE(sv.created_at, s.updated_at) AS saved_at,
                sv.size_bytes, sv.sha256, sv.parent_version, sv.file_count
         {SCOPE}
         ORDER BY saved_at DESC"
    );
    let rows: Vec<(
        String,
        String,
        String,
        i64,
        OffsetDateTime,
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<i64>,
    )> = sqlx::query_as(&sql).bind(user_id).fetch_all(pool).await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, slug, label, ver, saved_at, size, sha, parent, file_count)| ManifestEntry {
                save_id: id,
                game_slug: slug,
                label,
                latest_version_num: ver,
                latest_parent_version: parent,
                latest_size_bytes: size.unwrap_or(0),
                latest_file_count: file_count.unwrap_or(0),
                latest_sha256: sha.unwrap_or_default(),
                updated_at: saved_at
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap_or_default(),
            },
        )
        .collect())
}
