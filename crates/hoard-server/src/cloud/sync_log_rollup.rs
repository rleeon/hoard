//! Folds old `sync_log` rows into `sync_log_daily` (0075).
//!
//! Every row older than [`DETAIL_DAYS`] becomes part of one row per account,
//! Madrid day and kind, with the count and the bytes, and is deleted in the
//! same statement that adds it. That is what makes a round safe to repeat or to
//! cut short: a row is either still in `sync_log` or already counted in
//! `sync_log_daily`, never both and never neither.
//!
//! The window is the same for every kind. The rejections (quota, bandwidth,
//! pacing) could go sooner, but the admin panel draws 30- and 60-day windows of
//! all of them, and the ~13 thousand rows a 7-day window would have saved in
//! November 2026 were not worth fifteen of its numbers going wrong. The readers
//! inside the server look back an hour (`loopguard`) or a day
//! (`warn_on_repeat_download`).

use super::incidents::{self, Kind};
use crate::cloud::state::CloudState;
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

/// Whole Madrid days kept row by row, today aside.
pub const DETAIL_DAYS: i32 = 60;

const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

const STARTUP_GRACE: Duration = Duration::from_secs(12 * 60);

const BATCH: i64 = 2_000;

const PAUSE: Duration = Duration::from_millis(100);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Rolled {
    /// `sync_log` rows folded and deleted.
    pub rows: u64,
    /// `sync_log_daily` rows inserted or added to.
    pub days: u64,
}

pub fn spawn(state: CloudState) {
    tokio::spawn(async move {
        tokio::time::sleep(STARTUP_GRACE).await;
        let mut tick = tokio::time::interval(INTERVAL);
        loop {
            tick.tick().await;
            let result = async {
                let cutoff = cutoff(&state.pool, DETAIL_DAYS).await?;
                roll_up(&state.pool, cutoff, None, BATCH).await
            }
            .await;
            match result {
                Ok(r) if r.rows == 0 => {}
                Ok(r) => tracing::info!(rows = r.rows, days = r.days, "sync_log roll-up: done"),
                Err(e) => {
                    tracing::warn!(error = %e, "sync_log roll-up: round failed");
                    incidents::record(Kind::Delete, "sync_log roll-up: round failed");
                }
            }
        }
    });
}

/// Start of the Madrid day `days` days before today: rows before it are folded.
pub async fn cutoff(pool: &PgPool, days: i32) -> Result<time::OffsetDateTime, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT (date_trunc('day', now() AT TIME ZONE 'Europe/Madrid')
                 - make_interval(days => $1)) AT TIME ZONE 'Europe/Madrid'",
    )
    .bind(days)
    .fetch_one(pool)
    .await
}

/// Fold every row before `cutoff`, `batch` at a time, for every account or for
/// the ones in `only`.
pub async fn roll_up(
    pool: &PgPool,
    cutoff: time::OffsetDateTime,
    only: Option<&[Uuid]>,
    batch: i64,
) -> Result<Rolled, sqlx::Error> {
    let mut total = Rolled::default();
    loop {
        let (rows, days): (i64, i64) = sqlx::query_as(
            r#"
            WITH picked AS (
                SELECT id FROM sync_log
                 WHERE at < $1 AND ($2::uuid[] IS NULL OR user_id = ANY($2))
                 ORDER BY at
                 LIMIT $3
                   FOR UPDATE SKIP LOCKED
            ),
            gone AS (
                DELETE FROM sync_log l USING picked p
                 WHERE l.id = p.id
             RETURNING l.user_id, l.at, l.kind, l.bytes
            ),
            added AS (
                INSERT INTO sync_log_daily AS d (user_id, day, kind, events, bytes)
                SELECT user_id, (at AT TIME ZONE 'Europe/Madrid')::date, kind,
                       count(*), coalesce(sum(bytes), 0)
                  FROM gone
                 GROUP BY 1, 2, 3
                ON CONFLICT (user_id, day, kind) DO UPDATE
                   SET events = d.events + EXCLUDED.events,
                       bytes  = d.bytes + EXCLUDED.bytes
             RETURNING 1
            )
            SELECT (SELECT count(*) FROM gone), (SELECT count(*) FROM added)
            "#,
        )
        .bind(cutoff)
        .bind(only)
        .bind(batch)
        .fetch_one(pool)
        .await?;
        total.rows += rows as u64;
        total.days += days as u64;
        if rows < batch {
            return Ok(total);
        }
        tokio::time::sleep(PAUSE).await;
    }
}
