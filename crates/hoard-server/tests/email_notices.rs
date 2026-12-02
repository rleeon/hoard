//! The once-only gate behind every service email, against a real Postgres.
//!
//! `claim` is a primary-key conflict, so it cannot be tested without the
//! database that owns the constraint: a mock would just be asserting that
//! `INSERT ... ON CONFLICT DO NOTHING` was spelled right.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `blob_sha_paths`:
//!
//! ```sh
//! docker run -d --name hoard-pg -p 55432:5432 \
//!   -e POSTGRES_PASSWORD=hoard -e POSTGRES_DB=hoard postgres:17
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test email_notices
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::notices::{self, Kind, ACCOUNT};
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

/// A profile to hang notices off, since `user_id` is a foreign key.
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

#[tokio::test]
async fn claim_gives_the_first_caller_and_nobody_else() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;

    assert!(notices::claim(&pool, u, Kind::StorageFull, ACCOUNT)
        .await
        .unwrap());
    // The 402 comes back on every retry; only the first one may send.
    for _ in 0..5 {
        assert!(!notices::claim(&pool, u, Kind::StorageFull, ACCOUNT)
            .await
            .unwrap());
    }

    // Clearing re-arms it: filling up again next month is worth telling.
    notices::clear(&pool, u, Kind::StorageFull, ACCOUNT)
        .await
        .unwrap();
    assert!(notices::claim(&pool, u, Kind::StorageFull, ACCOUNT)
        .await
        .unwrap());
}

#[tokio::test]
async fn scopes_and_kinds_do_not_shadow_each_other() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;

    // Two oversized games are two emails, not one.
    assert!(notices::claim(&pool, u, Kind::SaveTooLarge, "factorio")
        .await
        .unwrap());
    assert!(notices::claim(&pool, u, Kind::SaveTooLarge, "cyberpunk")
        .await
        .unwrap());
    assert!(!notices::claim(&pool, u, Kind::SaveTooLarge, "factorio")
        .await
        .unwrap());

    // A different notice about the same game is still its own.
    assert!(notices::claim(&pool, u, Kind::ArchiveExpiring, "factorio")
        .await
        .unwrap());

    // Deleting the save forgets everything said about it, both kinds.
    notices::clear_scope(&pool, "factorio").await.unwrap();
    assert!(notices::claim(&pool, u, Kind::SaveTooLarge, "factorio")
        .await
        .unwrap());
    assert!(notices::claim(&pool, u, Kind::ArchiveExpiring, "factorio")
        .await
        .unwrap());
    // ...and leaves the other game alone.
    assert!(!notices::claim(&pool, u, Kind::SaveTooLarge, "cyberpunk")
        .await
        .unwrap());
}

#[tokio::test]
async fn clear_all_scopes_re_arms_every_game_at_once() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;

    notices::claim(&pool, u, Kind::SaveTooLarge, "a")
        .await
        .unwrap();
    notices::claim(&pool, u, Kind::SaveTooLarge, "b")
        .await
        .unwrap();
    notices::claim(&pool, u, Kind::DevicesFull, ACCOUNT)
        .await
        .unwrap();

    notices::clear_all_scopes(&pool, u, Kind::SaveTooLarge)
        .await
        .unwrap();
    assert!(notices::claim(&pool, u, Kind::SaveTooLarge, "a")
        .await
        .unwrap());
    assert!(notices::claim(&pool, u, Kind::SaveTooLarge, "b")
        .await
        .unwrap());
    // An unrelated kind is untouched.
    assert!(!notices::claim(&pool, u, Kind::DevicesFull, ACCOUNT)
        .await
        .unwrap());
}

#[tokio::test]
async fn deleting_the_account_takes_its_notices() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    notices::claim(&pool, u, Kind::StoragePurgeStarted, ACCOUNT)
        .await
        .unwrap();

    sqlx::query("DELETE FROM profiles WHERE user_id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .expect("delete profile");

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM email_notices WHERE user_id = $1")
        .bind(u)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "notices should cascade with the profile");
}

#[tokio::test]
async fn the_purge_notice_repeats_daily_and_the_link_ends_it() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let kind = Kind::StoragePurgeStarted;
    let day = std::time::Duration::from_secs(24 * 60 * 60);

    // First purge of the day sends; the next upload minutes later does not.
    let token = notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .expect("first purge sends");
    assert!(notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .is_none());

    // Tomorrow it sends again: more history went today than yesterday.
    sqlx::query(
        "UPDATE email_notices SET sent_at = now() - interval '25 hours' WHERE user_id = $1",
    )
    .bind(u)
    .execute(&pool)
    .await
    .unwrap();
    assert!(notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .is_some());

    // The reader clicks the link in the message.
    assert_eq!(
        notices::mute_by_token(&pool, token)
            .await
            .unwrap()
            .as_deref(),
        Some("storage_purge_started")
    );
    // Clicking twice is harmless, which is what makes the endpoint safe to
    // expose without a session.
    assert!(notices::mute_by_token(&pool, token)
        .await
        .unwrap()
        .is_none());

    // Muted: not tomorrow either.
    sqlx::query(
        "UPDATE email_notices SET sent_at = now() - interval '25 hours' WHERE user_id = $1",
    )
    .bind(u)
    .execute(&pool)
    .await
    .unwrap();
    assert!(notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn a_quiet_fortnight_lifts_the_mute() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let kind = Kind::StoragePurgeStarted;
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    let fortnight = std::time::Duration::from_secs(14 * 24 * 60 * 60);

    let token = notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .unwrap();
    notices::mute_by_token(&pool, token).await.unwrap();

    // Still purging: the row is fresh, so the sweep leaves it muted.
    assert_eq!(
        notices::expire_stale(&pool, kind, fortnight).await.unwrap(),
        0
    );

    // Two weeks without a single purge. The situation passed, so the next one
    // is news again and the mute goes with the row.
    sqlx::query("UPDATE email_notices SET sent_at = now() - interval '15 days' WHERE user_id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        notices::expire_stale(&pool, kind, fortnight).await.unwrap(),
        1
    );
    assert!(notices::claim_periodic(&pool, u, kind, ACCOUNT, day)
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn the_footer_link_turns_offers_off_for_good() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let token: Uuid = sqlx::query_scalar("SELECT offers_token FROM profiles WHERE user_id = $1")
        .bind(u)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Every profile gets its own token, including the ones that existed before
    // the column did: that is what the volatile default is for.
    let other = user(&pool).await;
    let other_token: Uuid =
        sqlx::query_scalar("SELECT offers_token FROM profiles WHERE user_id = $1")
            .bind(other)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_ne!(token, other_token);

    assert!(notices::opt_out_of_offers(&pool, token).await.unwrap());
    // A second click, or a replay, changes nothing and says so.
    assert!(!notices::opt_out_of_offers(&pool, token).await.unwrap());
    // An invented token touches nobody.
    assert!(!notices::opt_out_of_offers(&pool, Uuid::new_v4())
        .await
        .unwrap());

    let (mine, theirs): (Option<time::OffsetDateTime>, Option<time::OffsetDateTime>) =
        sqlx::query_as(
            "SELECT (SELECT offers_opt_out_at FROM profiles WHERE user_id = $1),
                    (SELECT offers_opt_out_at FROM profiles WHERE user_id = $2)",
        )
        .bind(u)
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(mine.is_some(), "the refusal is recorded with its date");
    assert!(theirs.is_none(), "and only for the account it belongs to");
}

/// The "new device" mail: one switch per account that a single click turns
/// off for good, beside per-machine rows the daily sweep is free to drop.
#[tokio::test]
async fn the_new_device_switch_mutes_every_machine_and_survives_the_sweep() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let day = std::time::Duration::from_secs(24 * 60 * 60);

    let first = notices::account_switch(&pool, u, Kind::NewDevice)
        .await
        .unwrap();
    assert!(!first.muted);
    let again = notices::account_switch(&pool, u, Kind::NewDevice)
        .await
        .unwrap();
    assert_eq!(first.mute_token, again.mute_token, "one switch per account");

    assert!(
        notices::claim_periodic(&pool, u, Kind::NewDevice, "fp-desk", day)
            .await
            .unwrap()
            .is_some()
    );
    // Same machine within the day: no second mail.
    assert!(
        notices::claim_periodic(&pool, u, Kind::NewDevice, "fp-desk", day)
            .await
            .unwrap()
            .is_none()
    );

    assert_eq!(
        notices::mute_by_token(&pool, first.mute_token)
            .await
            .unwrap()
            .as_deref(),
        Some("new_device")
    );
    assert!(
        notices::account_switch(&pool, u, Kind::NewDevice)
            .await
            .unwrap()
            .muted
    );

    // Age every row past the cooldown, then sweep.
    sqlx::query("UPDATE email_notices SET sent_at = now() - interval '3 days' WHERE user_id = $1")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
    notices::expire_stale_scopes(&pool, Kind::NewDevice, day)
        .await
        .unwrap();

    let left: Vec<(String,)> = sqlx::query_as(
        "SELECT scope FROM email_notices WHERE user_id = $1 AND kind = 'new_device'",
    )
    .bind(u)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left, vec![(ACCOUNT.to_string(),)]);
    assert!(
        notices::account_switch(&pool, u, Kind::NewDevice)
            .await
            .unwrap()
            .muted
    );
}

/// Age the storage-full notice by `days`, standing in for the week passing.
async fn age_storage_full(pool: &PgPool, u: Uuid, days: i32) {
    sqlx::query(
        "UPDATE email_notices SET sent_at = now() - make_interval(days => $2)
          WHERE user_id = $1 AND kind = 'storage_full'",
    )
    .bind(u)
    .bind(days)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn storage_full_repeats_weekly_until_the_reader_asks_for_once() {
    use notices::StorageFullSend::{Once, Quiet, WithReminders};
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let week = hoard_server::cloud::notify::STORAGE_FULL_REMINDER;
    let claim = || notices::claim_storage_full(&pool, u, week);

    // First refusal sends, with the link; the retries behind it do not.
    let WithReminders(token) = claim().await.unwrap() else {
        panic!("the first refusal has to send, with the link");
    };
    for _ in 0..5 {
        assert_eq!(claim().await.unwrap(), Quiet);
    }
    // Still refused a week on: a reminder, carrying the same link.
    age_storage_full(&pool, u, 8).await;
    assert_eq!(claim().await.unwrap(), WithReminders(token));
    assert_eq!(claim().await.unwrap(), Quiet);

    // The reader follows it. This time was already told: nothing more, not
    // next week either.
    assert_eq!(
        notices::mute_by_token(&pool, token)
            .await
            .unwrap()
            .as_deref(),
        Some("storage_full_reminders")
    );
    age_storage_full(&pool, u, 8).await;
    assert_eq!(claim().await.unwrap(), Quiet);

    // Room again: `rearm_storage` deletes the notice's row, and that has to
    // leave the choice alone. The next time gets its one email, without the
    // link, and then silence however long it lasts.
    for _ in 0..2 {
        notices::clear(&pool, u, Kind::StorageFull, ACCOUNT)
            .await
            .unwrap();
        assert_eq!(claim().await.unwrap(), Once);
        assert_eq!(claim().await.unwrap(), Quiet);
        age_storage_full(&pool, u, 30).await;
        assert_eq!(claim().await.unwrap(), Quiet);
    }
}

#[tokio::test]
async fn a_full_account_hears_again_after_the_old_once_only_email() {
    let Some(pool) = pool().await else { return };
    let u = user(&pool).await;
    let week = hoard_server::cloud::notify::STORAGE_FULL_REMINDER;

    // The row the once-only rule left behind: told in September, still full.
    assert!(notices::claim(&pool, u, Kind::StorageFull, ACCOUNT)
        .await
        .unwrap());
    age_storage_full(&pool, u, 74).await;

    assert!(matches!(
        notices::claim_storage_full(&pool, u, week).await.unwrap(),
        notices::StorageFullSend::WithReminders(_)
    ));
}
