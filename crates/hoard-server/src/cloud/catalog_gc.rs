//! Manifest catalogue entries that no version points at any more.
//!
//! Since 0053 a save's manifest is two tables: `file_entries` holds each
//! distinct (path, sha) of the save once, and `version_files` points every
//! version at the entries it holds. Deleting a version (the cap, the quota
//! purge, the abandoned sweep, a manual delete) drops its references and leaves
//! the entries behind, and nothing ever collected them. On 2026-11-16 a 10 %
//! sample of production put it at 35.7 % of the catalogue, some 370 thousand of
//! 1.04 million rows, in a table that had just filled the volume.
//!
//! An entry with no reference holds nothing: refcounts, the quota purge and the
//! bucket reconciliation all reach blobs through `version_files`, so dropping
//! one never releases or loses a blob. The one reader that looks at the
//! catalogue alone is the abandoned-upload sweep, which counts a sha named
//! there as still in use; without the dead entry it falls back on
//! `cloud_blobs`, which is what every live file has.
//!
//! ## Why an upload in flight cannot lose an entry under it
//!
//! `cas_init` is the only writer of `version_files`, and it reuses entries: its
//! insert takes the existing id for a (path, sha) the save already has. The
//! danger is the gap between "this entry has no reference" and the delete, with
//! an upload adding the first reference in between. It is closed by the saves
//! row. `cas_init` takes that row's lock in `resolve_save_row` (an UPDATE) and
//! holds it until its manifest is committed. Here every batch first takes the
//! same row with `FOR NO KEY UPDATE SKIP LOCKED`, and only then, in a later
//! statement with a fresh snapshot, looks for entries with no reference:
//!
//! * Upload first: the save is skipped this round, and by the next one the
//!   upload's references are committed and visible.
//! * Sweep first: the upload waits for the batch to commit, and its insert
//!   starts after it. The deleted entries are simply not there, so it inserts
//!   them again and points at the new ids.
//!
//! Behind that, the foreign key from `version_files` is checked at commit
//! (0058), so a path that ever skipped the lock would fail its own commit
//! instead of leaving a reference to nothing.
//!
//! `NO KEY UPDATE` rather than `UPDATE` so the lock does not stop the inserts of
//! other tables whose foreign key points at the save (`sync_log`, versions).
//!
//! By default it only counts. `cloud.catalog_gc_delete` lets it delete.

use super::incidents::{self, Kind};
use crate::cloud::state::CloudState;
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// After the integrity audit (10 min) and before the bucket reconciliation
/// (30 min), so the three don't start together.
const STARTUP_GRACE: Duration = Duration::from_secs(20 * 60);

/// Entries per transaction. The save's row stays locked for one batch, and an
/// upload to that save waits for it: a few milliseconds.
const BATCH: i64 = 1_000;

/// Deletes per round. The first pass in production is ~370 thousand rows, and
/// every heap page it touches goes to the WAL archive whole, so it is spread
/// over a few days rather than done in one go.
const MAX_DELETES_PER_ROUND: u64 = 100_000;

const SAVES_PER_PAGE: i64 = 500;

const PAUSE: Duration = Duration::from_millis(50);

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Findings {
    pub saves: u64,
    /// Saves skipped because an upload or a delete held them.
    pub busy: u64,
    pub orphans: u64,
    pub deleted: u64,
}

pub fn spawn(state: CloudState) {
    tokio::spawn(async move {
        tokio::time::sleep(STARTUP_GRACE).await;
        let mut tick = tokio::time::interval(INTERVAL);
        loop {
            tick.tick().await;
            let delete = state
                .config
                .cloud
                .as_ref()
                .is_some_and(|c| c.catalog_gc_delete);
            match sweep(&state.pool, None, delete).await {
                Ok(f) => tracing::info!(
                    saves = f.saves,
                    busy = f.busy,
                    orphans = f.orphans,
                    deleted = f.deleted,
                    delete,
                    "catalog gc: round done"
                ),
                Err(e) => {
                    tracing::warn!(error = %e, "catalog gc: round failed");
                    incidents::record(Kind::Delete, "catalog gc: round failed");
                }
            }
        }
    });
}

/// One round over every save, or over the saves of `only`. With `delete`
/// false nothing is written: `orphans` is what a deleting round would find.
pub async fn sweep(
    pool: &PgPool,
    only: Option<&[Uuid]>,
    delete: bool,
) -> Result<Findings, sqlx::Error> {
    let mut f = Findings::default();
    let mut after = String::new();
    loop {
        let page: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM saves
              WHERE id > $1 AND ($2::uuid[] IS NULL OR user_id = ANY($2))
              ORDER BY id LIMIT $3",
        )
        .bind(&after)
        .bind(only)
        .bind(SAVES_PER_PAGE)
        .fetch_all(pool)
        .await?;
        let Some(last) = page.last() else {
            return Ok(f);
        };
        after = last.clone();
        for save_id in &page {
            f.saves += 1;
            if !delete {
                f.orphans += count(pool, save_id).await? as u64;
                continue;
            }
            if f.deleted >= MAX_DELETES_PER_ROUND {
                return Ok(f);
            }
            loop {
                match delete_batch(pool, save_id).await? {
                    None => {
                        f.busy += 1;
                        break;
                    }
                    Some(n) => {
                        f.orphans += n;
                        f.deleted += n;
                        if n < BATCH as u64 || f.deleted >= MAX_DELETES_PER_ROUND {
                            break;
                        }
                        tokio::time::sleep(PAUSE).await;
                    }
                }
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
}

// Both `OFFSET 0` are fences, as in `purge::load_candidates`: a NOT EXISTS
// the planner may flatten can become an anti-join that reads all of
// `version_files` (8 M rows in Nov 2026) for one save. Fenced, it is an index
// lookup by `entry_id` per entry.
async fn count(pool: &PgPool, save_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM file_entries e
          WHERE e.save_id = $1
            AND NOT EXISTS (SELECT 1 FROM version_files vf
                             WHERE vf.entry_id = e.id OFFSET 0)",
    )
    .bind(save_id)
    .fetch_one(pool)
    .await
}

/// One batch of one save, under its row lock. `None` when someone else holds
/// the save (or it is gone).
async fn delete_batch(pool: &PgPool, save_id: &str) -> Result<Option<u64>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let held: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM saves WHERE id = $1 FOR NO KEY UPDATE SKIP LOCKED")
            .bind(save_id)
            .fetch_optional(&mut *tx)
            .await?;
    if held.is_none() {
        return Ok(None);
    }
    // A statement of its own, after the lock: in READ COMMITTED it gets a fresh
    // snapshot, which is what lets it see the references of an upload that
    // held the row until a moment ago.
    let n = sqlx::query(
        "DELETE FROM file_entries
          WHERE id IN (SELECT e.id FROM file_entries e
                        WHERE e.save_id = $1
                          AND NOT EXISTS (SELECT 1 FROM version_files vf
                                           WHERE vf.entry_id = e.id OFFSET 0)
                        LIMIT $2)",
    )
    .bind(save_id)
    .bind(BATCH)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(Some(n))
}
