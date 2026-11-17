//! The `sync_log` roll-up (0075), against a real Postgres.
//!
//! The invariant: for every account, Madrid day and kind, the count and the
//! bytes read the same before and after, adding `sync_log_daily` to whatever
//! is still in `sync_log`. However many batches it takes, and however many
//! times it runs.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set:
//!
//! ```sh
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test sync_log_rollup
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::sync_log_rollup::{cutoff, roll_up, DETAIL_DAYS};
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = PgPool::connect(&url).await.expect("connect");
    sqlx::migrate!("./migrations/postgres")
        .set_ignore_missing(true)
        .run(&pool)
        .await
        .expect("migrate");
    Some(pool)
}

async fn user(pool: &PgPool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO profiles (user_id, email) VALUES ($1, $2)")
        .bind(id)
        .bind(format!("{id}@test.invalid"))
        .execute(pool)
        .await
        .expect("insert profile");
    id
}

/// A row at a Madrid wall-clock time `days` days before today.
async fn log(pool: &PgPool, user: Uuid, days: i32, clock: &str, kind: &str, bytes: Option<i64>) {
    sqlx::query(
        "INSERT INTO sync_log (user_id, kind, bytes, at)
         VALUES ($1, $2, $3,
                 ((now() AT TIME ZONE 'Europe/Madrid')::date - $4 + $5::time)
                   AT TIME ZONE 'Europe/Madrid')",
    )
    .bind(user)
    .bind(kind)
    .bind(bytes)
    .bind(days)
    .bind(clock)
    .execute(pool)
    .await
    .expect("insert sync_log");
}

type Totals = Vec<(Uuid, String, String, i64, i64)>;

/// Count and bytes per account, Madrid day and kind, from both tables.
async fn totals(pool: &PgPool, users: &[Uuid]) -> Totals {
    sqlx::query_as(
        "SELECT user_id, day::text, kind, sum(events)::bigint, sum(bytes)::bigint FROM (
             SELECT user_id, (at AT TIME ZONE 'Europe/Madrid')::date AS day, kind,
                    count(*) AS events, coalesce(sum(bytes), 0) AS bytes
               FROM sync_log WHERE user_id = ANY($1) GROUP BY 1, 2, 3
             UNION ALL
             SELECT user_id, day, kind, events, bytes
               FROM sync_log_daily WHERE user_id = ANY($1)) t
          GROUP BY 1, 2, 3 ORDER BY 1, 2, 3",
    )
    .bind(users)
    .fetch_all(pool)
    .await
    .expect("totals")
}

async fn detail_rows(pool: &PgPool, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sync_log WHERE user_id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("count")
}

async fn daily_rows(pool: &PgPool, users: &[Uuid]) -> Vec<(Uuid, String, String, i64, i64)> {
    sqlx::query_as(
        "SELECT user_id, day::text, kind, events, bytes FROM sync_log_daily
          WHERE user_id = ANY($1) ORDER BY 1, 2, 3",
    )
    .bind(users)
    .fetch_all(pool)
    .await
    .expect("daily")
}

async fn cleanup(pool: &PgPool, users: &[Uuid]) {
    for u in users {
        let _ = sqlx::query("DELETE FROM profiles WHERE user_id = $1")
            .bind(u)
            .execute(pool)
            .await;
    }
}

#[tokio::test]
async fn rolling_up_keeps_every_total_and_counts_nothing_twice() {
    let Some(pool) = pool().await else { return };
    let a = user(&pool).await;
    let b = user(&pool).await;
    let edge = DETAIL_DAYS + 1;
    // Both ends of one Madrid day, which are two different UTC days, and a
    // day split across batches below.
    for clock in ["00:10", "06:00", "12:00", "23:50"] {
        log(&pool, a, 70, clock, "upload", Some(100)).await;
    }
    log(&pool, a, 70, "08:00", "download", Some(5)).await;
    log(&pool, a, 70, "09:00", "quota_block", Some(7_000)).await;
    log(&pool, a, 70, "09:30", "restore_paced", None).await;
    log(&pool, a, edge, "23:59", "upload", Some(1)).await;
    log(&pool, b, 65, "13:00", "save_too_large", Some(9)).await;
    log(&pool, b, 65, "13:00", "save_too_large", Some(11)).await;
    // Inside the window: never touched.
    log(&pool, a, DETAIL_DAYS, "00:00", "upload", Some(3)).await;
    log(&pool, a, 2, "10:00", "quota_block", Some(4)).await;
    log(&pool, b, 0, "00:01", "download", Some(8)).await;

    let before = totals(&pool, &[a, b]).await;
    let cut = cutoff(&pool, DETAIL_DAYS).await.expect("cutoff");

    let first = roll_up(&pool, cut, Some(&[a, b]), 3)
        .await
        .expect("roll up");
    assert_eq!(first.rows, 10);
    assert_eq!(totals(&pool, &[a, b]).await, before);
    assert_eq!(
        detail_rows(&pool, a).await,
        2,
        "the window stays row by row"
    );
    assert_eq!(detail_rows(&pool, b).await, 1);

    let daily = daily_rows(&pool, &[a, b]).await;
    let kinds: Vec<(Uuid, &str, i64, i64)> = daily
        .iter()
        .map(|(u, _, k, n, by)| (*u, k.as_str(), *n, *by))
        .collect();
    let mut want = vec![
        (a, "download", 1, 5),
        (a, "quota_block", 1, 7_000),
        (a, "restore_paced", 1, 0),
        (a, "upload", 4, 400),
        (a, "upload", 1, 1),
        (b, "save_too_large", 2, 20),
    ];
    let mut got = kinds.clone();
    want.sort();
    got.sort();
    assert_eq!(got, want, "one row per account, day and kind");

    let again = roll_up(&pool, cut, Some(&[a, b]), 3).await.expect("again");
    assert_eq!(again, Default::default());
    assert_eq!(daily_rows(&pool, &[a, b]).await, daily);
    assert_eq!(totals(&pool, &[a, b]).await, before);

    // A later round adds to the day it already folded, without a second row.
    log(&pool, a, 70, "15:00", "upload", Some(50)).await;
    let late = totals(&pool, &[a, b]).await;
    roll_up(&pool, cut, Some(&[a, b]), 1000)
        .await
        .expect("late row");
    assert_eq!(totals(&pool, &[a, b]).await, late);
    assert_eq!(daily_rows(&pool, &[a, b]).await.len(), daily.len());
    cleanup(&pool, &[a, b]).await;
}

/// The cutoff is a Madrid midnight, so a day is folded whole or not at all.
#[tokio::test]
async fn the_cutoff_is_the_start_of_a_madrid_day() {
    let Some(pool) = pool().await else { return };
    let (local, days): (String, i32) = sqlx::query_as(
        "SELECT to_char($1 AT TIME ZONE 'Europe/Madrid', 'HH24:MI:SS'),
                ((now() AT TIME ZONE 'Europe/Madrid')::date
                  - ($1 AT TIME ZONE 'Europe/Madrid')::date)",
    )
    .bind(cutoff(&pool, DETAIL_DAYS).await.expect("cutoff"))
    .fetch_one(&pool)
    .await
    .expect("read cutoff");
    assert_eq!((local.as_str(), days), ("00:00:00", DETAIL_DAYS));
}

/// Deleting the account takes its days with it, as it does its rows.
#[tokio::test]
async fn an_account_purge_takes_its_days() {
    let Some(pool) = pool().await else { return };
    let a = user(&pool).await;
    log(&pool, a, 90, "12:00", "upload", Some(1)).await;
    let cut = cutoff(&pool, DETAIL_DAYS).await.expect("cutoff");
    roll_up(&pool, cut, Some(&[a]), 100).await.expect("roll up");
    assert_eq!(daily_rows(&pool, &[a]).await.len(), 1);
    cleanup(&pool, &[a]).await;
    assert!(daily_rows(&pool, &[a]).await.is_empty());
}
