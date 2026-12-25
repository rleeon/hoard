//! Blob refcounts and quota across every path that adds or drops a reference,
//! against a real Postgres.
//!
//! The invariant under test: a blob's `refcount` equals the number of committed
//! versions of live (not archived) saves that reference it, and
//! `profiles.storage_bytes` equals the size of the blobs with `refcount > 0`.
//! In September 2026 a save delete cut short by the client's timeout broke the
//! first half for ten accounts, and the second half followed: users were charged
//! for up to a gigabyte of files that no longer existed.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set:
//!
//! ```sh
//! docker run -d --name hoard-pg -p 55432:5432 \
//!   -e POSTGRES_PASSWORD=hoard -e POSTGRES_DB=hoard postgres:17
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test blob_accounting
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::state::CloudState;
use hoard_server::cloud::{integrity, r2, reconcile};
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
    // Same bootstrap as `blob_sha_paths`, lock on one connection included.
    let mut guard = pool.acquire().await.expect("bootstrap connection");
    sqlx::query("SELECT pg_advisory_lock(8_233_119_402)")
        .execute(&mut *guard)
        .await
        .expect("bootstrap lock");
    for role in ["anon", "authenticated", "service_role"] {
        let _ = sqlx::query(&format!("CREATE ROLE {role} NOLOGIN"))
            .execute(&pool)
            .await;
    }
    sqlx::query("CREATE SCHEMA IF NOT EXISTS auth")
        .execute(&pool)
        .await
        .expect("auth schema");
    sqlx::query("CREATE TABLE IF NOT EXISTS auth.users (id UUID PRIMARY KEY)")
        .execute(&pool)
        .await
        .expect("auth.users");
    sqlx::query(
        "CREATE OR REPLACE FUNCTION auth.uid() RETURNS UUID LANGUAGE sql STABLE AS $$ SELECT NULL::uuid $$",
    )
    .execute(&pool)
    .await
    .expect("auth.uid()");
    hoard_server::cloud::db::run_migrations(&pool)
        .await
        .expect("migrations");
    sqlx::query("SELECT pg_advisory_unlock(8_233_119_402)")
        .execute(&mut *guard)
        .await
        .expect("bootstrap unlock");
    drop(guard);
    Some(pool)
}

/// A `CloudState` whose R2 points at the discard port, like `blob_sha_paths`:
/// every object call is refused at once, which is exactly the "R2 delete
/// failed" branch the deferral logic has to survive.
async fn state_for(pool: PgPool) -> CloudState {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let dir = std::env::temp_dir().join(format!("hoard-acct-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        base.replace(r#"endpoint = """#, r#"endpoint = "http://127.0.0.1:9""#)
            .replace(
                r#"supabase_jwks_url = """#,
                r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
            )
            .replace(r#"access_key_id = """#, r#"access_key_id = "test""#)
            .replace(r#"secret_access_key = """#, r#"secret_access_key = "test""#),
    )
    .expect("write config");
    let config = hoard_server::config::Config::load(&path).expect("load config");
    let r2 = hoard_server::cloud::r2::R2Store::from_config(
        &config.cloud.as_ref().expect("cloud section").r2,
    )
    .await
    .expect("r2 client");
    CloudState::for_test(pool, config, std::sync::Arc::new(r2))
}

/// A `CloudState` on a real S3 endpoint, for the tests that list and delete
/// objects. `None` (skip) unless `HOARD_R2_TEST_ENDPOINT` names one, e.g. an
/// ephemeral MinIO:
///
/// ```sh
/// docker run -d --rm --name hoard-minio-test -p 127.0.0.1:59000:9000 \
///   -e MINIO_ROOT_USER=hoardtest -e MINIO_ROOT_PASSWORD=hoardtest-secret \
///   quay.io/minio/minio server /data
/// curl --aws-sigv4 "aws:amz:us-east-1:s3" --user hoardtest:hoardtest-secret \
///   -X PUT http://127.0.0.1:59000/hoard-test
/// export HOARD_R2_TEST_ENDPOINT=http://127.0.0.1:59000
/// ```
async fn bucket_state(pool: PgPool) -> Option<CloudState> {
    let endpoint = std::env::var("HOARD_R2_TEST_ENDPOINT").ok()?;
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let dir = std::env::temp_dir().join(format!("hoard-acct-s3-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        base.replace(r#"endpoint = """#, &format!(r#"endpoint = "{endpoint}""#))
            .replace(
                r#"bucket = "hoard-snapshots-prod""#,
                r#"bucket = "hoard-test""#,
            )
            .replace(r#"region = "auto""#, r#"region = "us-east-1""#)
            .replace(
                r#"supabase_jwks_url = """#,
                r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
            )
            .replace(r#"access_key_id = """#, r#"access_key_id = "hoardtest""#)
            .replace(
                r#"secret_access_key = """#,
                r#"secret_access_key = "hoardtest-secret""#,
            ),
    )
    .expect("write config");
    let config = hoard_server::config::Config::load(&path).expect("load config");
    let r2 = hoard_server::cloud::r2::R2Store::from_config(
        &config.cloud.as_ref().expect("cloud section").r2,
    )
    .await
    .expect("r2 client");
    Some(CloudState::for_test(pool, config, std::sync::Arc::new(r2)))
}

async fn put_blob(state: &CloudState, user: Uuid, seed: u16, size: usize) {
    state
        .storage
        .put_object(&r2::key_for_blob(user, &sha(seed)), vec![7u8; size])
        .await
        .expect("put object");
}

/// A patch of `seed` against `base`, at the key a patch row points to.
async fn put_patch(
    state: &CloudState,
    user: Uuid,
    seed: u16,
    base: u16,
    size: usize,
    inflated: bool,
) {
    state
        .storage
        .put_object(
            &r2::key_for_patch(user, &sha(seed), &sha(base), inflated),
            vec![9u8; size],
        )
        .await
        .expect("put patch");
}

async fn patch_in_bucket(
    state: &CloudState,
    user: Uuid,
    seed: u16,
    base: u16,
    inflated: bool,
) -> bool {
    state
        .storage
        .head(&r2::key_for_patch(user, &sha(seed), &sha(base), inflated))
        .await
        .expect("head")
        .is_some()
}

async fn in_bucket(state: &CloudState, user: Uuid, seed: u16) -> bool {
    state
        .storage
        .head(&r2::key_for_blob(user, &sha(seed)))
        .await
        .expect("head")
        .is_some()
}

/// Three days on: every object in these tests is past `reconcile::MIN_AGE`.
fn later() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp() + 3 * 24 * 60 * 60
}

/// 64 hex chars, distinct per seed.
fn sha(seed: u16) -> String {
    format!("{seed:04x}{}", "a".repeat(60))
}

async fn new_user(pool: &PgPool) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO auth.users (id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user)
        .execute(pool)
        .await
        .expect("auth user");
    sqlx::query(
        "INSERT INTO profiles (user_id, email, plan, storage_bytes) VALUES ($1, $2, 'free', 0)",
    )
    .bind(user)
    .bind(format!("{user}@test.invalid"))
    .execute(pool)
    .await
    .expect("profile");
    user
}

async fn new_save(pool: &PgPool, user: Uuid, slug: &str) -> String {
    let save_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES ($1, $2, $3, 'main', 0)",
    )
    .bind(&save_id)
    .bind(user)
    .bind(slug)
    .execute(pool)
    .await
    .expect("save");
    save_id
}

/// Write a version and its manifest. `committed` decides whether it also takes
/// its blob references the way `cas_commit` does (+1 per distinct sha, a new
/// blob inserted at 1) and advances the head; a pending one takes none.
async fn add_version(
    pool: &PgPool,
    user: Uuid,
    save_id: &str,
    num: i64,
    files: &[(u16, i64)],
    committed: bool,
) {
    let mut tx = pool.begin().await.expect("tx");
    let (vid,): (i64,) = sqlx::query_as(
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
         VALUES ($1, $2, $3, $4, '', $5, TRUE) RETURNING id",
    )
    .bind(save_id)
    .bind(num)
    .bind(files.iter().map(|f| f.1).sum::<i64>())
    .bind(if committed { "digest" } else { "" })
    .bind(files.len() as i64)
    .fetch_one(&mut *tx)
    .await
    .expect("version");
    for (seed, size) in files {
        let (eid,): (i64,) = sqlx::query_as(
            "INSERT INTO file_entries (save_id, relative_path, sha256, size_bytes)
             VALUES ($1, $2, decode($3, 'hex'), $4)
             ON CONFLICT (save_id, relative_path, sha256) DO UPDATE SET size_bytes = EXCLUDED.size_bytes
             RETURNING id",
        )
        .bind(save_id)
        .bind(format!("f{seed}.sav"))
        .bind(sha(*seed))
        .bind(size)
        .fetch_one(&mut *tx)
        .await
        .expect("entry");
        sqlx::query(
            "INSERT INTO version_files (version_id, entry_id, modified_at) VALUES ($1, $2, 0)",
        )
        .bind(vid)
        .bind(eid)
        .execute(&mut *tx)
        .await
        .expect("version file");
    }
    if committed {
        let mut seen = std::collections::BTreeMap::new();
        for (seed, size) in files {
            seen.entry(*seed).or_insert(*size);
        }
        for (seed, size) in seen {
            sqlx::query(
                "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount)
                 VALUES ($1, decode($2, 'hex'), $3, 1)
                 ON CONFLICT (user_id, sha256)
                 DO UPDATE SET refcount = cloud_blobs.refcount + 1, purge_after = NULL",
            )
            .bind(user)
            .bind(sha(seed))
            .bind(size)
            .execute(&mut *tx)
            .await
            .expect("blob");
        }
        sqlx::query(
            "UPDATE saves SET latest_version_num = $1 WHERE id = $2 AND latest_version_num < $1",
        )
        .bind(num)
        .bind(save_id)
        .execute(&mut *tx)
        .await
        .expect("head");
    }
    tx.commit().await.expect("commit");
}

async fn refcount(pool: &PgPool, user: Uuid, seed: u16) -> Option<(i64, bool)> {
    sqlx::query_as(
        "SELECT refcount, purge_after IS NOT NULL FROM cloud_blobs
          WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user)
    .bind(sha(seed))
    .fetch_optional(pool)
    .await
    .expect("refcount")
}

async fn storage(pool: &PgPool, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT storage_bytes FROM profiles WHERE user_id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("storage")
}

async fn audit(pool: &PgPool, users: &[Uuid]) -> integrity::Report {
    integrity::audit(pool, Some(users)).await.expect("audit")
}

async fn cleanup(pool: &PgPool, users: &[Uuid]) {
    for user in users {
        let _ = sqlx::query("DELETE FROM saves WHERE user_id = $1")
            .bind(user)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM cloud_blobs WHERE user_id = $1")
            .bind(user)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM profiles WHERE user_id = $1")
            .bind(user)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM auth.users WHERE id = $1")
            .bind(user)
            .execute(pool)
            .await;
    }
}

// ---- level 1: the read-only audit

/// Two saves sharing a file, one of them with a pending attempt on top: the
/// shape every other test starts from, and it has to read as clean, or the
/// audit would page someone for ordinary use.
#[tokio::test]
async fn audit_is_clean_on_ordinary_use() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;
    add_version(&pool, user, &b, 2, &[(1, 100), (4, 400)], false).await;

    assert_eq!(refcount(&pool, user, 1).await, Some((3, false)));
    assert_eq!(storage(&pool, user).await, 600);
    let r = audit(&pool, &[user]).await;
    assert!(r.is_clean(), "{r:?}");
    cleanup(&pool, &[user]).await;
}

/// The September 2026 leak, exactly: a blob still charged after the only
/// version that referenced it is gone.
#[tokio::test]
async fn audit_finds_blobs_charged_for_nothing() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 5000)], true).await;
    // The row goes, the release never runs.
    sqlx::query("DELETE FROM saves WHERE id = $1")
        .bind(&a)
        .execute(&pool)
        .await
        .unwrap();

    let r = audit(&pool, &[user]).await;
    assert_eq!(r.charged_for_nothing_blobs, 2);
    assert_eq!(r.charged_for_nothing_bytes, 5100);
    assert_eq!(r.charged_for_nothing_accounts, vec![user]);
    assert_eq!(r.under_counted_blobs, 0);
    // The trigger kept storage_bytes in step with the rows: this is not drift,
    // it is rows that should not be charged at all.
    assert!(r.drift_accounts.is_empty());
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn audit_finds_under_counted_stuck_and_drift() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (2, 200)], true).await;
    // Under: two versions reference sha 1, the row says one.
    sqlx::query(
        "UPDATE cloud_blobs SET refcount = 1 WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user)
    .bind(sha(1))
    .execute(&pool)
    .await
    .unwrap();
    // Stuck: an unreferenced row at 0 that nothing will ever sweep.
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount) VALUES ($1, decode($2, 'hex'), 50, 0)",
    )
    .bind(user)
    .bind(sha(9))
    .execute(&pool)
    .await
    .unwrap();
    // Drift: someone wrote around the trigger.
    sqlx::query("UPDATE profiles SET storage_bytes = storage_bytes + 7 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    let r = audit(&pool, &[user]).await;
    assert_eq!(r.under_counted_blobs, 1);
    assert_eq!(r.under_counted_accounts, vec![user]);
    assert_eq!(r.stuck_blobs, 1);
    assert_eq!(r.drift_accounts, vec![user]);
    assert_eq!(r.drift_bytes, 7);
    assert_eq!(r.charged_for_nothing_blobs, 0);
    cleanup(&pool, &[user]).await;
}

/// An archived save hands its references back and keeps its versions. That is
/// by design and must not read as under-counted.
#[tokio::test]
async fn audit_leaves_archived_saves_alone() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    sqlx::query("UPDATE saves SET archived_at = now() WHERE id = $1")
        .bind(&a)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE cloud_blobs SET refcount = 0, purge_after = now() + interval '7 days' WHERE user_id = $1",
    )
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();

    let r = audit(&pool, &[user]).await;
    assert!(r.is_clean(), "{r:?}");
    cleanup(&pool, &[user]).await;
}

// ---- level 2: the bucket against the rows, counting only

/// The four kinds of object an account can hold, side by side: a live file, a
/// file an upload in flight has promised, litter, and a live row whose object
/// is gone. Only the litter is an orphan, and nothing is deleted.
#[tokio::test]
async fn reconcile_counts_orphans_and_missing_without_deleting() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10), (2, 20)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 10), (3, 30)], false).await;
    put_blob(&state, user, 1, 10).await; // live
    put_blob(&state, user, 3, 30).await; // promised by the pending version
    put_blob(&state, user, 4, 40).await; // litter
                                         // sha 2 has a live row and no object.

    let f = reconcile::reconcile(&state, Some(&[user]), later(), false)
        .await
        .expect("reconcile");
    assert_eq!(f.orphan_objects, 1);
    assert_eq!(f.orphan_bytes, 40);
    assert_eq!(f.missing_objects, 1);
    assert_eq!(f.missing_accounts, vec![user]);
    assert_eq!(f.deleted_objects, 0);
    assert!(in_bucket(&state, user, 4).await);

    // Today, the same litter is too young to call.
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let f = reconcile::reconcile(&state, Some(&[user]), now, false)
        .await
        .expect("reconcile");
    assert_eq!(f.orphan_objects, 0);
    cleanup(&pool, &[user]).await;
}

// ---- level 3: the blob GC

async fn due(pool: &PgPool, user: Uuid, seed: u16, size: i64) {
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount, purge_after)
         VALUES ($1, decode($2, 'hex'), $3, 0, now() - interval '1 minute')",
    )
    .bind(user)
    .bind(sha(seed))
    .bind(size)
    .execute(pool)
    .await
    .expect("due blob");
}

/// Due rows lose their object and then their row; a row that is live, or not
/// due yet, is left alone. The row really has to go: in sep-2026 the GC's
/// `DELETE` compared the bytea `sha256` with hex text, matched nothing, and 221
/// rows whose objects were already gone had piled up before anyone noticed.
#[tokio::test]
async fn gc_deletes_due_blobs_and_nothing_else() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    due(&pool, user, 1, 10).await;
    put_blob(&state, user, 1, 10).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(2, 20)], true).await;
    put_blob(&state, user, 2, 20).await;
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount, purge_after)
         VALUES ($1, decode($2, 'hex'), 30, 0, now() + interval '1 day')",
    )
    .bind(user)
    .bind(sha(3))
    .execute(&pool)
    .await
    .unwrap();
    put_blob(&state, user, 3, 30).await;

    let n = hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .expect("gc");
    assert_eq!(n, 1);
    assert_eq!(refcount(&pool, user, 1).await, None);
    assert!(!in_bucket(&state, user, 1).await);
    assert_eq!(refcount(&pool, user, 2).await, Some((1, false)));
    assert!(in_bucket(&state, user, 2).await);
    assert_eq!(refcount(&pool, user, 3).await, Some((0, true)));
    assert!(in_bucket(&state, user, 3).await);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// When the bucket refuses the delete, the row stays and comes back tomorrow.
/// It used to be dropped anyway, stranding the object with nothing pointing at
/// it.
#[tokio::test]
async fn gc_keeps_the_row_when_the_bucket_refuses() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    due(&pool, user, 1, 10).await;

    let n = hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .expect("gc");
    assert_eq!(n, 0);
    let later: bool =
        sqlx::query_scalar("SELECT purge_after > now() FROM cloud_blobs WHERE user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(later, "pushed to tomorrow");
    cleanup(&pool, &[user]).await;
}

/// A row somebody else holds (an upload reviving it) is skipped, not waited on
/// and not deleted.
#[tokio::test]
async fn gc_skips_rows_another_transaction_holds() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    due(&pool, user, 1, 10).await;
    put_blob(&state, user, 1, 10).await;

    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM cloud_blobs WHERE user_id = $1 FOR UPDATE")
        .bind(user)
        .execute(&mut *holder)
        .await
        .unwrap();
    let n = hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .expect("gc");
    assert_eq!(n, 0);
    // The holder revives it, as a commit re-referencing the file would.
    sqlx::query("UPDATE cloud_blobs SET refcount = 1, purge_after = NULL WHERE user_id = $1")
        .bind(user)
        .execute(&mut *holder)
        .await
        .unwrap();
    holder.commit().await.unwrap();

    let n = hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .expect("gc");
    assert_eq!(n, 0);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert!(in_bucket(&state, user, 1).await);
    cleanup(&pool, &[user]).await;
}

// ---- level 4: archive and reactivate

/// Save `a` shares file 1 with save `b` and has an upload in flight naming file
/// 1 and a new file 5. Archiving `a` hands back exactly what its two committed
/// versions took: file 1 keeps `b`'s reference, `a`'s own files drop to 0 with
/// a week's grace, and the pending version takes nothing from anyone.
#[tokio::test]
async fn archive_hands_back_only_committed_references() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(1, 100), (5, 500)], false).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;
    assert_eq!(storage(&pool, user).await, 600);

    let out = hoard_server::cloud::archive::archive_save(&state, user, &a)
        .await
        .expect("archive");
    assert_eq!(out.freed_bytes, 500);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 2).await, Some((0, true)));
    assert_eq!(refcount(&pool, user, 3).await, Some((0, true)));
    assert_eq!(storage(&pool, user).await, 100);
    assert!(audit(&pool, &[user]).await.is_clean());

    hoard_server::cloud::archive::reactivate_save(&state, user, &a)
        .await
        .expect("reactivate");
    assert_eq!(refcount(&pool, user, 1).await, Some((3, false)));
    assert_eq!(refcount(&pool, user, 2).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 3).await, Some((1, false)));
    assert_eq!(storage(&pool, user).await, 600);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// Two archive requests racing used to both pass the "already archived?" check
/// and hand the references back twice.
#[tokio::test]
async fn concurrent_archives_release_once() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;

    let (s1, s2) = (state.clone(), state.clone());
    let (a1, a2) = (a.clone(), a.clone());
    let (r1, r2) = tokio::join!(
        tokio::spawn(
            async move { hoard_server::cloud::archive::archive_save(&s1, user, &a1).await }
        ),
        tokio::spawn(
            async move { hoard_server::cloud::archive::archive_save(&s2, user, &a2).await }
        ),
    );
    r1.unwrap().expect("first archive");
    r2.unwrap().expect("second archive");
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

// ---- level 5: deleting saves and versions

fn ctx(user: Uuid) -> hoard_server::cloud::auth::CloudUser {
    hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    }
}

async fn delete_save(state: &CloudState, user: Uuid, save_id: &str) -> u16 {
    use axum::response::IntoResponse;
    match hoard_server::cloud::routes::saves::delete_save(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path(save_id.to_string()),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

async fn delete_version(state: &CloudState, user: Uuid, save_id: &str, v: i64) -> u16 {
    use axum::response::IntoResponse;
    match hoard_server::cloud::routes::saves::delete_version(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

/// Same shape as the archive test. The old delete counted the pending version
/// too, took three references off file 1, and left save `b` pointing at a blob
/// at 0 that the GC would have deleted.
#[tokio::test]
async fn deleting_a_save_hands_back_exactly_its_committed_references() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(1, 100), (5, 500)], false).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;

    // The bucket is unreachable: the delete must not need it.
    assert_eq!(delete_save(&state, user, &a).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 2).await, Some((0, true)));
    assert_eq!(refcount(&pool, user, 3).await, Some((0, true)));
    assert_eq!(storage(&pool, user).await, 100);
    assert!(audit(&pool, &[user]).await.is_clean());
    assert_eq!(delete_save(&state, user, &a).await, 404);
    cleanup(&pool, &[user]).await;
}

/// An archived save already handed its references back; deleting it must not
/// take them a second time from the saves it shares files with.
#[tokio::test]
async fn deleting_an_archived_save_releases_nothing_twice() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;
    hoard_server::cloud::archive::archive_save(&state, user, &a)
        .await
        .expect("archive");

    assert_eq!(delete_save(&state, user, &a).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 2).await, Some((0, true)));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn deleting_versions_one_by_one() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(1, 100), (5, 500)], false).await;

    // The head goes: file 3 is free, file 1 keeps v1's reference.
    assert_eq!(delete_version(&state, user, &a, 2).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 3).await, Some((0, true)));
    let head: i64 = sqlx::query_scalar("SELECT latest_version_num FROM saves WHERE id = $1")
        .bind(&a)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(head, 1);
    // A pending version took nothing and gives nothing back.
    assert_eq!(delete_version(&state, user, &a, 3).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    // The last committed version takes the save with it.
    assert_eq!(delete_version(&state, user, &a, 1).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((0, true)));
    let gone: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM saves WHERE id = $1)")
        .bind(&a)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(gone);
    assert_eq!(storage(&pool, user).await, 0);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn concurrent_deletes_of_one_save_release_once() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    add_version(&pool, user, &b, 1, &[(1, 100)], true).await;

    let (s1, s2) = (state.clone(), state.clone());
    let (a1, a2) = (a.clone(), a.clone());
    let (r1, r2) = tokio::join!(
        tokio::spawn(async move { delete_save(&s1, user, &a1).await }),
        tokio::spawn(async move { delete_save(&s2, user, &a2).await }),
    );
    let mut codes = [r1.unwrap(), r2.unwrap()];
    codes.sort();
    assert_eq!(codes, [204, 404]);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// The September 2026 bug, as it happened: the client hangs up halfway. The
/// release used to die with the request, after the save was gone and before the
/// references were, leaving them charged forever. Now the whole delete is one
/// transaction that outlives the request: hanging up changes nothing about how
/// it ends.
#[tokio::test]
async fn a_delete_the_client_abandons_still_finishes_whole() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;

    // Park the delete on a blob lock, then drop the handler the way hyper does
    // when the connection closes.
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM cloud_blobs WHERE user_id = $1 FOR UPDATE")
        .bind(user)
        .execute(&mut *holder)
        .await
        .unwrap();
    let (s1, a1) = (state.clone(), a.clone());
    let handler = tokio::spawn(async move { delete_save(&s1, user, &a1).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    handler.abort();
    let _ = handler.await;
    // Nothing is half done while it waits.
    assert_eq!(storage(&pool, user).await, 300);
    holder.rollback().await.unwrap();

    let mut gone = false;
    for _ in 0..50 {
        gone = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM saves WHERE id = $1)")
            .bind(&a)
            .fetch_one(&pool)
            .await
            .unwrap();
        if gone {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(gone, "the delete finished without anyone waiting for it");
    assert_eq!(storage(&pool, user).await, 0);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// The max-versions cap prunes through `purge_one`: same accounting.
#[tokio::test]
async fn pruning_to_the_version_cap_keeps_the_books_straight() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(1, 100), (4, 400)], true).await;
    sqlx::query("UPDATE profiles SET max_versions = 1 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    let pruned = hoard_server::cloud::purge::prune_version_caps(&state, user, None)
        .await
        .expect("prune");
    assert_eq!(pruned, 2);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(refcount(&pool, user, 2).await, Some((0, true)));
    assert_eq!(refcount(&pool, user, 3).await, Some((0, true)));
    assert_eq!(storage(&pool, user).await, 500);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// What the quota purge believes each version would free: the blobs it alone
/// holds. A shared one frees nothing, a pending upload is no candidate, and
/// another account's copy of the same bytes is none of this one's business.
#[tokio::test]
async fn purge_candidates_are_sized_by_what_each_version_alone_holds() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let other = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, user, "game-b").await;
    let c = new_save(&pool, other, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(1, 100)], true).await;
    add_version(&pool, user, &a, 4, &[(6, 600)], false).await;
    add_version(&pool, user, &b, 1, &[(1, 100), (5, 500)], true).await;
    add_version(&pool, other, &c, 1, &[(2, 200), (7, 700)], true).await;

    async fn sized(state: &CloudState, user: Uuid) -> Vec<(String, i64, i64, bool)> {
        let mut out: Vec<_> = hoard_server::cloud::purge::load_candidates(state, user)
            .await
            .expect("candidates")
            .into_iter()
            .map(|c| (c.save_id, c.version_num, c.freeable_bytes, c.is_head))
            .collect();
        out.sort();
        out
    }

    let mut want = vec![
        (a.clone(), 1, 200, false),
        (a.clone(), 2, 300, false),
        (a.clone(), 3, 0, true),
        (b.clone(), 1, 500, true),
    ];
    want.sort();
    assert_eq!(sized(&state, user).await, want);
    assert_eq!(sized(&state, other).await, vec![(c.clone(), 1, 900, true)]);
    cleanup(&pool, &[user, other]).await;
}

/// The shas reconcile must leave alone: whatever a version names, pending or
/// committed. An entry no version points at any more names nothing.
#[tokio::test]
async fn reconcile_reads_the_named_shas_off_the_catalogue() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let other = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let c = new_save(&pool, other, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(3, 300)], false).await;
    add_version(&pool, other, &c, 1, &[(9, 900)], true).await;
    sqlx::query(
        "INSERT INTO file_entries (save_id, relative_path, sha256, size_bytes)
         VALUES ($1, 'gone.sav', decode($2, 'hex'), 1)",
    )
    .bind(&a)
    .bind(sha(4))
    .execute(&pool)
    .await
    .unwrap();

    let named = reconcile::named_by_any_version(&pool, user)
        .await
        .expect("named");
    let want: std::collections::HashSet<String> = [sha(1), sha(2), sha(3)].into();
    assert_eq!(named, want);
    cleanup(&pool, &[user, other]).await;
}

// ---- level 6: a commit reusing blobs the GC is after

async fn commit(state: &CloudState, user: Uuid, save_id: &str, v: i64) -> u16 {
    use axum::response::IntoResponse;
    match hoard_server::cloud::routes::saves::cas_commit(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        None,
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

#[tokio::test]
async fn an_ordinary_commit_takes_its_references() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10), (2, 20)], false).await;
    put_blob(&state, user, 1, 10).await;
    put_blob(&state, user, 2, 20).await;

    assert_eq!(commit(&state, user, &a, 1).await, 200);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(storage(&pool, user).await, 30);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// Delete a game and add it straight back: the rows are still there at 0, the
/// commit takes them back without a byte uploaded, and the quota returns.
#[tokio::test]
async fn re_adding_a_deleted_game_revives_its_blobs() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], false).await;
    put_blob(&state, user, 1, 10).await;
    assert_eq!(commit(&state, user, &a, 1).await, 200);
    assert_eq!(delete_save(&state, user, &a).await, 204);
    assert_eq!(refcount(&pool, user, 1).await, Some((0, true)));
    assert_eq!(storage(&pool, user).await, 0);

    let b = new_save(&pool, user, "game-a-again").await;
    add_version(&pool, user, &b, 1, &[(1, 10)], false).await;
    assert_eq!(commit(&state, user, &b, 1).await, 200);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert_eq!(storage(&pool, user).await, 10);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// A row at 0 whose object is already gone must not be revived: the version
/// would point at bytes that don't exist. The commit refuses, drops the row, and
/// the retry is asked for the upload.
#[tokio::test]
async fn reviving_a_blob_whose_bytes_are_gone_is_refused_and_heals() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount, purge_after)
         VALUES ($1, decode($2, 'hex'), 10, 0, now() + interval '1 day')",
    )
    .bind(user)
    .bind(sha(1))
    .execute(&pool)
    .await
    .unwrap();
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], false).await;

    assert_eq!(commit(&state, user, &a, 1).await, 400);
    assert_eq!(refcount(&pool, user, 1).await, None, "the dead row is gone");
    let pending: bool =
        sqlx::query_scalar("SELECT sha256 = '' FROM save_versions WHERE save_id = $1")
            .bind(&a)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(pending, "nothing was committed");

    // The retry uploads the bytes, and lands.
    put_blob(&state, user, 1, 10).await;
    assert_eq!(commit(&state, user, &a, 1).await, 200);
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// The GC takes a row between the commit's first look and its lock. The GC
/// deletes the object before the row, so the bytes are gone: refuse.
#[tokio::test]
async fn a_blob_collected_under_a_commit_is_not_referenced() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount, purge_after)
         VALUES ($1, decode($2, 'hex'), 10, 0, now() - interval '1 minute')",
    )
    .bind(user)
    .bind(sha(1))
    .execute(&pool)
    .await
    .unwrap();
    put_blob(&state, user, 1, 10).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], false).await;

    // Play the GC: hold the row, let the commit queue behind it, then delete
    // the object and the row and let go.
    let mut gc = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM cloud_blobs WHERE user_id = $1 FOR UPDATE")
        .bind(user)
        .execute(&mut *gc)
        .await
        .unwrap();
    let (s1, a1) = (state.clone(), a.clone());
    let pending = tokio::spawn(async move { commit(&s1, user, &a1, 1).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    state
        .storage
        .delete_object(&r2::key_for_blob(user, &sha(1)))
        .await
        .unwrap();
    sqlx::query("DELETE FROM cloud_blobs WHERE user_id = $1")
        .bind(user)
        .execute(&mut *gc)
        .await
        .unwrap();
    gc.commit().await.unwrap();

    assert_eq!(pending.await.unwrap(), 400);
    assert_eq!(refcount(&pool, user, 1).await, None);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

// ---- level 7: storage accounted once per statement (0064)

async fn lifetime(pool: &PgPool, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT lifetime_storage_bytes FROM profiles WHERE user_id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("lifetime")
}

/// One upsert that inserts some blobs and revives others is two statements'
/// worth of triggers (INSERT and UPDATE); both halves count, and only arriving
/// bytes add to the lifetime total.
#[tokio::test]
async fn an_upsert_that_inserts_and_revives_counts_both() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount)
         VALUES ($1, decode($2, 'hex'), 100, 0), ($1, decode($3, 'hex'), 200, 1)",
    )
    .bind(user)
    .bind(sha(1))
    .bind(sha(2))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(storage(&pool, user).await, 200);
    assert_eq!(lifetime(&pool, user).await, 200);

    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount)
         SELECT $1, decode(s, 'hex'), 300, 1 FROM unnest($2::text[]) AS s
         ON CONFLICT (user_id, sha256) DO UPDATE SET refcount = cloud_blobs.refcount + 1",
    )
    .bind(user)
    .bind(vec![sha(1), sha(2), sha(3)])
    .execute(&pool)
    .await
    .unwrap();
    // sha 1 revived (+100), sha 2 already charged, sha 3 new (+300).
    assert_eq!(storage(&pool, user).await, 600);
    assert_eq!(lifetime(&pool, user).await, 600);

    sqlx::query("UPDATE cloud_blobs SET refcount = 0 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(storage(&pool, user).await, 0);
    assert_eq!(
        lifetime(&pool, user).await,
        600,
        "leaving never lowers the lifetime total"
    );
    cleanup(&pool, &[user]).await;
}

/// One statement touching several accounts charges each its own share.
#[tokio::test]
async fn one_statement_across_accounts_splits_by_account() {
    let Some(pool) = pool().await else { return };
    let (u1, u2) = (new_user(&pool).await, new_user(&pool).await);
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount)
         VALUES ($1, decode($3, 'hex'), 10, 1), ($1, decode($4, 'hex'), 20, 1),
                ($2, decode($3, 'hex'), 40, 1)",
    )
    .bind(u1)
    .bind(u2)
    .bind(sha(1))
    .bind(sha(2))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(storage(&pool, u1).await, 30);
    assert_eq!(storage(&pool, u2).await, 40);

    sqlx::query("DELETE FROM cloud_blobs WHERE user_id = ANY($1) AND sha256 = decode($2, 'hex')")
        .bind(vec![u1, u2])
        .bind(sha(1))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(storage(&pool, u1).await, 20);
    assert_eq!(storage(&pool, u2).await, 0);
    cleanup(&pool, &[u1, u2]).await;
}

/// A counter that had already drifted low stops at zero instead of going
/// negative, as the row triggers did.
#[tokio::test]
async fn the_counter_never_goes_below_zero() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    sqlx::query(
        "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount) VALUES ($1, decode($2, 'hex'), 100, 1)",
    )
    .bind(user)
    .bind(sha(1))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE profiles SET storage_bytes = 30 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM cloud_blobs WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(storage(&pool, user).await, 0);
    cleanup(&pool, &[user]).await;
}

/// Purging an account cascades from `profiles` into `cloud_blobs`; the
/// statement trigger then updates a profile row that is already gone, which
/// must be a no-op and not an error.
#[tokio::test]
async fn purging_an_account_cascades_cleanly() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    sqlx::query("DELETE FROM profiles WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .expect("cascade");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM cloud_blobs WHERE user_id = $1")
        .bind(user)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    cleanup(&pool, &[user]).await;
}

/// The reason for 0064: handing back the references of a save the size of the
/// largest in production. Row by row this was quadratic, 38 s for 20,000 on a
/// laptop; per statement it is one pass.
#[tokio::test]
async fn a_twenty_thousand_blob_release_is_quick() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "huge").await;
    let files: Vec<(u16, i64)> = (0..20_000u16).map(|i| (i, 1000)).collect();
    add_version(&pool, user, &a, 1, &files, true).await;
    assert_eq!(storage(&pool, user).await, 20_000_000);

    let started = std::time::Instant::now();
    assert_eq!(delete_save(&state, user, &a).await, 204);
    let took = started.elapsed();
    assert_eq!(storage(&pool, user).await, 0);
    assert!(took < std::time::Duration::from_secs(10), "took {took:?}");
    eprintln!("20,000-blob delete: {took:?}");
    cleanup(&pool, &[user]).await;
}

// ---- level 8: what a commit asks the bucket

async fn commit_with_raw(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    v: i64,
    raw: &[u16],
) -> u16 {
    use axum::response::IntoResponse;
    let body = hoard_server::cloud::routes::saves::CasCommitIn {
        lepton: Vec::new(),
        v3: Vec::new(),
        zstd: Vec::new(),
        raw: raw.iter().map(|s| sha(*s)).collect(),
        patches: Vec::new(),
        upload_id: None,
    };
    match hoard_server::cloud::routes::saves::cas_commit(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        Some(axum::Json(body)),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

async fn encoding(pool: &PgPool, user: Uuid, seed: u16) -> Option<String> {
    sqlx::query_scalar(
        "SELECT encoding FROM cloud_blobs WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user)
    .bind(sha(seed))
    .fetch_one(pool)
    .await
    .expect("encoding")
}

/// Every blob already known: the commit lands with the bucket unreachable.
#[tokio::test]
async fn a_commit_with_no_new_blobs_never_asks_the_bucket() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 10)], false).await;

    assert_eq!(commit(&state, user, &a, 2).await, 200);
    assert_eq!(refcount(&pool, user, 1).await, Some((2, false)));
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn a_small_commit_heads_its_new_blobs_and_files_the_raw_verdict() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10), (2, 20)], false).await;
    put_blob(&state, user, 1, 10).await;

    assert_eq!(
        commit_with_raw(&state, user, &a, 1, &[1]).await,
        400,
        "blob 2 never landed"
    );
    put_blob(&state, user, 2, 20).await;
    assert_eq!(commit_with_raw(&state, user, &a, 1, &[1]).await, 200);
    assert_eq!(encoding(&pool, user, 1).await.as_deref(), Some("raw"));
    assert_eq!(
        encoding(&pool, user, 2).await,
        None,
        "no verdict, the sweep still may"
    );
    assert_eq!(storage(&pool, user).await, 30);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn a_big_commit_still_finds_its_blobs_by_listing() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let files: Vec<(u16, i64)> = (1..=101).map(|s| (s, 10)).collect();
    add_version(&pool, user, &a, 1, &files, false).await;
    for (seed, size) in &files {
        put_blob(&state, user, *seed, *size as usize).await;
    }

    assert_eq!(commit(&state, user, &a, 1).await, 200);
    assert_eq!(storage(&pool, user).await, 1010);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

// ---- level 9: blobs stored as patches

async fn patch_state(pool: PgPool) -> Option<CloudState> {
    let mut state = bucket_state(pool).await?;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .blob_patch = true;
    Some(state)
}

async fn device(pool: &PgPool, user: Uuid, version: &str) {
    sqlx::query(
        "INSERT INTO devices (user_id, device_name, fingerprint, last_seen_at, app_version)
         VALUES ($1, $2, $2, now(), $3)",
    )
    .bind(user)
    .bind(format!("dev-{version}-{}", Uuid::new_v4()))
    .bind(version)
    .execute(pool)
    .await
    .expect("device");
}

async fn commit_patch(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    v: i64,
    patch: u16,
    base: u16,
) -> u16 {
    commit_patch_as(state, user, save_id, v, patch, base, None).await
}

async fn commit_patch_as(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    v: i64,
    patch: u16,
    base: u16,
    encoding: Option<&str>,
) -> u16 {
    use axum::response::IntoResponse;
    let body = hoard_server::cloud::routes::saves::CasCommitIn {
        lepton: Vec::new(),
        v3: Vec::new(),
        zstd: Vec::new(),
        raw: Vec::new(),
        patches: vec![hoard_server::cloud::routes::saves::PatchIn {
            sha256: sha(patch),
            base: sha(base),
            encoding: encoding.map(str::to_string),
        }],
        upload_id: None,
    };
    match hoard_server::cloud::routes::saves::cas_commit(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        Some(axum::Json(body)),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

async fn manifest(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    v: i64,
    patch: bool,
) -> (u16, serde_json::Value) {
    let resp = hoard_server::cloud::routes::saves::version_manifest(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        axum::http::HeaderMap::new(),
        axum::extract::Query(hoard_server::cloud::routes::saves::ManifestQuery {
            encodings: None,
            presign: true,
            zstd: true,
            patch,
        }),
    )
    .await
    .expect("manifest runs");
    let status = resp.status().as_u16();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

/// The base outlives the version that brought it for as long as a patch needs
/// it, and goes once the patch does.
#[tokio::test]
async fn a_patch_keeps_its_base_alive() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    put_blob(&state, user, 1, 1000).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_patch(&state, user, 2, 1, 40, false).await;

    assert_eq!(commit_patch(&state, user, &a, 2, 2, 1).await, 200);
    let (enc, base, stored): (Option<String>, Option<String>, Option<i64>) = sqlx::query_as(
        "SELECT encoding, encode(base_sha256, 'hex'), stored_bytes FROM cloud_blobs
          WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user)
    .bind(sha(2))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(enc.as_deref(), Some("zstd-patch"));
    assert_eq!(base, Some(sha(1)));
    assert_eq!(stored, Some(40));
    assert_eq!(
        storage(&pool, user).await,
        2000,
        "charged raw, both of them"
    );

    // Version 1 goes: its blob drops to 0 but stays, version 2 needs it.
    assert_eq!(delete_version(&state, user, &a, 1).await, 204);
    sqlx::query("UPDATE cloud_blobs SET purge_after = now() - interval '1 minute' WHERE user_id = $1 AND refcount = 0")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .unwrap();
    assert!(
        refcount(&pool, user, 1).await.is_some(),
        "the base must survive"
    );
    assert!(in_bucket(&state, user, 1).await);

    // The patch goes, and the base right after it.
    assert_eq!(delete_version(&state, user, &a, 2).await, 204);
    sqlx::query("UPDATE cloud_blobs SET purge_after = now() - interval '1 minute' WHERE user_id = $1 AND refcount = 0")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    hoard_server::cloud::archive::purge_due_blobs(&state, Some(&[user]))
        .await
        .unwrap();
    assert_eq!(refcount(&pool, user, 2).await, None);
    assert_eq!(refcount(&pool, user, 1).await, None);
    assert!(!in_bucket(&state, user, 1).await);
    assert!(!patch_in_bucket(&state, user, 2, 1, false).await);
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn a_patch_against_a_missing_base_is_refused() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(2, 1000)], false).await;
    put_patch(&state, user, 2, 9, 40, false).await;

    assert_eq!(commit_patch(&state, user, &a, 1, 2, 9).await, 409);
    let pending: bool =
        sqlx::query_scalar("SELECT sha256 = '' FROM save_versions WHERE save_id = $1")
            .bind(&a)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(pending, "nothing committed");
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn patches_are_refused_when_switched_off() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_blob(&state, user, 2, 40).await;
    assert_eq!(commit_patch(&state, user, &a, 2, 2, 1).await, 400);
    cleanup(&pool, &[user]).await;
}

/// A client that can't apply patches gets 426; one that can gets the base and
/// a link to it.
#[tokio::test]
async fn the_manifest_hands_out_the_base() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    put_blob(&state, user, 1, 1000).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_patch(&state, user, 2, 1, 40, false).await;
    assert_eq!(commit_patch(&state, user, &a, 2, 2, 1).await, 200);

    assert_eq!(manifest(&state, user, &a, 2, false).await.0, 426);
    let (status, json) = manifest(&state, user, &a, 2, true).await;
    assert_eq!(status, 200);
    let file = &json["files"][0];
    assert_eq!(file["encoding"], "zstd-patch");
    let url = file["download"]["url"].as_str().unwrap();
    assert!(url.contains(&format!("{}.zp.{}", sha(2), sha(1))), "{url}");
    assert_eq!(file["base_sha256"], sha(1));
    assert!(file["base_download"]["url"].as_str().is_some());
    assert!(
        file.get("base_encoding").is_none(),
        "the base is stored raw"
    );
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn an_inflated_patch_keeps_its_encoding_and_an_unknown_one_is_refused() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    put_blob(&state, user, 1, 1000).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_patch(&state, user, 2, 1, 40, true).await;

    let odd = commit_patch_as(&state, user, &a, 2, 2, 1, Some("zstd-patch-v9")).await;
    assert_eq!(odd, 400, "nothing could restore it");
    let inflated = Some("zstd-patch-inflated");
    assert_eq!(
        commit_patch_as(&state, user, &a, 2, 2, 1, inflated).await,
        200
    );
    assert_eq!(encoding(&pool, user, 2).await.as_deref(), inflated);
    let (status, json) = manifest(&state, user, &a, 2, true).await;
    assert_eq!(status, 200);
    assert_eq!(json["files"][0]["encoding"], "zstd-patch-inflated");
    assert_eq!(json["files"][0]["base_sha256"], sha(1));
    cleanup(&pool, &[user]).await;
}

/// Two devices upload the same new file at once, one whole and one as a
/// patch. Each lands at its own key, the first commit decides what the row
/// describes, and the loser's bytes are litter, never the winner's.
#[tokio::test]
async fn a_patch_that_loses_the_race_is_litter_and_the_winner_is_untouched() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    put_blob(&state, user, 1, 1000).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_blob(&state, user, 2, 1000).await;
    put_patch(&state, user, 2, 1, 40, false).await;

    assert_eq!(
        commit(&state, user, &a, 2).await,
        200,
        "the whole copy wins"
    );
    assert_eq!(encoding(&pool, user, 2).await, None);
    assert!(
        in_bucket(&state, user, 2).await,
        "its bytes are where its row says"
    );

    let f = reconcile::reconcile(&state, Some(&[user]), later(), false)
        .await
        .expect("reconcile");
    assert_eq!(
        (f.orphan_objects, f.orphan_bytes, f.missing_objects),
        (1, 40, 0)
    );
    let f = reconcile::reconcile(&state, Some(&[user]), later(), true)
        .await
        .expect("reconcile");
    assert_eq!(f.deleted_objects, 1);
    assert!(!patch_in_bucket(&state, user, 2, 1, false).await);
    assert!(in_bucket(&state, user, 2).await);
    cleanup(&pool, &[user]).await;
}

/// A committed patch is found at its own key: neither missing nor litter.
#[tokio::test]
async fn a_live_patch_is_neither_missing_nor_litter() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1000)], true).await;
    put_blob(&state, user, 1, 1000).await;
    add_version(&pool, user, &a, 2, &[(2, 1000)], false).await;
    put_patch(&state, user, 2, 1, 40, true).await;
    assert_eq!(
        commit_patch_as(&state, user, &a, 2, 2, 1, Some("zstd-patch-inflated")).await,
        200
    );

    let f = reconcile::reconcile(&state, Some(&[user]), later(), false)
        .await
        .expect("reconcile");
    assert_eq!((f.orphan_objects, f.missing_objects), (0, 0));
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn only_accounts_whose_devices_all_decode_patches_may_send_them() {
    let Some(pool) = pool().await else { return };
    let Some(state) = patch_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    assert!(
        !hoard_server::cloud::patches::account_ok(&state, user)
            .await
            .unwrap(),
        "no devices"
    );
    device(&pool, user, "1.3.0").await;
    assert!(hoard_server::cloud::patches::account_ok(&state, user)
        .await
        .unwrap());
    device(&pool, user, "1.2.2").await;
    assert!(
        !hoard_server::cloud::patches::account_ok(&state, user)
            .await
            .unwrap(),
        "an old one"
    );
    let _ = sqlx::query("DELETE FROM devices WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await;
    cleanup(&pool, &[user]).await;
}

// ---- level 9: links that can't be used twice, and blobs that were rewritten

async fn put(url: &str, headers: &[(String, String)], body: Vec<u8>) -> u16 {
    let mut req = reqwest::Client::new().put(url);
    for (name, value) in headers {
        req = req.header(name.as_str(), value.as_str());
    }
    req.body(body).send().await.expect("put").status().as_u16()
}

fn if_none_match() -> Vec<(String, String)> {
    vec![("if-none-match".to_string(), "*".to_string())]
}

async fn init(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    files: &[(u16, i64)],
    conditional: bool,
) -> (u16, serde_json::Value) {
    use axum::response::IntoResponse;
    let body = hoard_server::cloud::routes::saves::CasInit {
        lepton_shas: Vec::new(),
        v3_shas: Vec::new(),
        save_id: save_id.to_string(),
        game_slug: "game-c".into(),
        label: Some("default".into()),
        device_name: None,
        notes: None,
        backup_only: false,
        base_version: None,
        files: files
            .iter()
            .map(
                |(seed, size)| hoard_server::cloud::routes::saves::CasFileEntry {
                    relative_path: format!("f{seed}.sav"),
                    sha256: sha(*seed),
                    size_bytes: *size,
                    modified_at: None,
                },
            )
            .collect(),
        patch_from: Vec::new(),
        conditional_put: conditional,
        initial_version_cap: None,
    };
    let resp = match hoard_server::cloud::routes::saves::cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::Json(body),
    )
    .await
    {
        Ok(r) => r,
        Err(e) => e.into_response(),
    };
    let status = resp.status().as_u16();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("body");
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

async fn manifest_status(state: &CloudState, user: Uuid, save_id: &str, v: i64) -> u16 {
    use axum::response::IntoResponse;
    match hoard_server::cloud::routes::saves::version_manifest(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        axum::http::HeaderMap::new(),
        axum::extract::Query(hoard_server::cloud::routes::saves::ManifestQuery {
            encodings: None,
            presign: true,
            zstd: true,
            patch: true,
        }),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

/// The hole this level exists for: an unconditional link writes its key again
/// for as long as it lives, after the commit that measured it included. A
/// conditional one writes it once, and leaving the header out breaks the
/// signature rather than the condition.
#[tokio::test]
async fn a_conditional_link_writes_once() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = Uuid::new_v4();
    let key = r2::key_for_blob(user, &sha(1));
    let link = state
        .storage
        .presign_put(&key, None, true)
        .await
        .expect("presign");
    assert_eq!(
        link.headers.get("if-none-match").map(String::as_str),
        Some("*")
    );
    assert!(link.url.contains("if-none-match"), "unsigned: {}", link.url);
    // Refused outright: MinIO answers 400, S3 403.
    let without = put(&link.url, &[], b"one".to_vec()).await;
    assert!((400..500).contains(&without), "{without}");
    assert_eq!(state.storage.head(&key).await.expect("head"), None);
    assert_eq!(put(&link.url, &if_none_match(), b"one".to_vec()).await, 200);
    assert_eq!(
        put(&link.url, &if_none_match(), vec![0u8; 5_000]).await,
        412
    );
    assert_eq!(state.storage.head(&key).await.expect("head"), Some(3));

    let open_key = r2::key_for_blob(user, &sha(2));
    let open = state
        .storage
        .presign_put(&open_key, None, false)
        .await
        .expect("presign");
    assert!(open.headers.is_empty());
    assert_eq!(put(&open.url, &[], b"one".to_vec()).await, 200);
    assert_eq!(put(&open.url, &[], vec![0u8; 5_000]).await, 200);
    assert_eq!(
        state.storage.head(&open_key).await.expect("head"),
        Some(5_000)
    );
}

/// What the client counts on when a file changes under it: a PUT whose body
/// fails before its `content-length` leaves nothing at the key.
#[tokio::test]
async fn a_put_cut_short_stores_nothing() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let key = r2::key_for_blob(Uuid::new_v4(), &sha(1));
    let link = state
        .storage
        .presign_put(&key, None, true)
        .await
        .expect("presign");
    let chunks: Vec<std::io::Result<bytes::Bytes>> = vec![
        Ok(bytes::Bytes::from_static(b"half")),
        Err(std::io::Error::other("the file changed")),
    ];
    let sent = reqwest::Client::new()
        .put(&link.url)
        .header("if-none-match", "*")
        .header(reqwest::header::CONTENT_LENGTH, 8)
        .body(reqwest::Body::wrap_stream(futures::stream::iter(chunks)))
        .send()
        .await;
    assert!(sent.is_err(), "{sent:?}");
    assert_eq!(state.storage.head(&key).await.expect("head"), None);
}

/// One byte committed and five thousand put there an hour later is charged
/// the five thousand. The same size rewritten, or a bigger object older than
/// its row, is not what this looks for.
#[tokio::test]
async fn reconcile_charges_a_blob_rewritten_after_its_commit() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10), (2, 20), (3, 30)], true).await;
    sqlx::query("UPDATE cloud_blobs SET created_at = now() - interval '1 hour' WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .expect("backdate");
    sqlx::query(
        "UPDATE cloud_blobs SET created_at = now() + interval '1 hour'
          WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user)
    .bind(sha(3))
    .execute(&pool)
    .await
    .expect("postdate");
    put_blob(&state, user, 1, 10).await;
    put_blob(&state, user, 2, 5_000).await;
    put_blob(&state, user, 3, 9_000).await;
    assert_eq!(storage(&pool, user).await, 60);

    let f = reconcile::reconcile(&state, Some(&[user]), later(), false)
        .await
        .expect("reconcile");
    assert_eq!(f.overwritten_objects, 1);
    assert_eq!(f.overwritten_charged, 4_980);
    assert_eq!(f.overwritten_accounts, vec![user]);
    assert_eq!(storage(&pool, user).await, 5_040);
    assert_eq!(encoding(&pool, user, 2).await.as_deref(), Some("raw"));
    assert!(in_bucket(&state, user, 2).await, "charged, not deleted");
    let r = audit(&pool, &[user]).await;
    assert!(r.is_clean(), "{r:?}");

    let f = reconcile::reconcile(&state, Some(&[user]), later(), false)
        .await
        .expect("reconcile");
    assert_eq!(f.overwritten_objects, 0, "charged once");
    assert_eq!(storage(&pool, user).await, 5_040);

    assert_eq!(delete_save(&state, user, &a).await, 204);
    assert_eq!(storage(&pool, user).await, 0, "and handed back whole");
    cleanup(&pool, &[user]).await;
}

/// A version still uploading has a manifest of whatever the client declared
/// and blobs nobody has measured or charged. Serving it was a way to store
/// and fetch data that never counted against anything.
#[tokio::test]
async fn a_version_still_uploading_is_not_served() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], true).await;
    add_version(&pool, user, &a, 2, &[(2, 5_000)], false).await;
    assert_eq!(manifest_status(&state, user, &a, 2).await, 404);
    assert_eq!(manifest_status(&state, user, &a, 1).await, 200);
    cleanup(&pool, &[user]).await;
}

/// The manifest's size for a file the account already had is the client's
/// word, never checked. The download is charged what the blob holds.
#[tokio::test]
async fn a_download_is_charged_what_the_blobs_hold() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 5_000)], true).await;
    sqlx::query("UPDATE file_entries SET size_bytes = 1 WHERE save_id = $1")
        .bind(&a)
        .execute(&pool)
        .await
        .expect("understate");
    assert_eq!(manifest_status(&state, user, &a, 1).await, 200);
    let charged: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(bytes), 0)::bigint FROM sync_log WHERE user_id = $1 AND kind = 'download'",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .expect("sync_log");
    assert_eq!(charged, 5_000);
    cleanup(&pool, &[user]).await;
}

/// Declared ten bytes, PUT four thousand: refused, so the size the per-save
/// cap was checked against at init is the size that is stored.
#[tokio::test]
async fn a_raw_blob_must_be_the_size_it_was_declared() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 10)], false).await;
    put_blob(&state, user, 1, 4_096).await;
    assert_eq!(commit_with_raw(&state, user, &a, 1, &[1]).await, 400);
    assert_eq!(storage(&pool, user).await, 0);
    put_blob(&state, user, 1, 10).await;
    assert_eq!(commit_with_raw(&state, user, &a, 1, &[1]).await, 200);
    assert_eq!(storage(&pool, user).await, 10);
    cleanup(&pool, &[user]).await;
}

/// An older client caught the file changing only after its PUT, and left the
/// wrong bytes at the key for the next attempt to write over. A conditional
/// link can't, so the retry clears them before handing it out.
#[tokio::test]
async fn a_conditional_retry_clears_what_the_last_attempt_left() {
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let save_id = Uuid::new_v4().to_string();
    let (status, out) = init(&state, user, &save_id, &[(1, 10)], false).await;
    assert_eq!(status, 200, "{out}");
    assert!(out["missing"][0]["upload"].get("headers").is_none());
    put_blob(&state, user, 1, 10).await;

    let (status, out) = init(&state, user, &save_id, &[(1, 10)], true).await;
    assert_eq!(status, 200, "{out}");
    assert!(!in_bucket(&state, user, 1).await, "cleared first");
    let upload = &out["missing"][0]["upload"];
    assert_eq!(upload["headers"]["if-none-match"], "*");
    let url = upload["url"].as_str().expect("url");
    assert_eq!(put(url, &if_none_match(), vec![1u8; 10]).await, 200);
    assert_eq!(put(url, &if_none_match(), vec![1u8; 10]).await, 412);
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn an_old_client_is_turned_away_once_conditional_links_are_required() {
    let Some(pool) = pool().await else { return };
    let mut state = state_for(pool.clone()).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .require_conditional_put = true;
    let user = new_user(&pool).await;
    let save_id = Uuid::new_v4().to_string();
    let (status, out) = init(&state, user, &save_id, &[(1, 10)], false).await;
    assert_eq!(status, 426, "{out}");
    assert_eq!(out["code"], "update_required");
    let (status, out) = init(&state, user, &save_id, &[(1, 10)], true).await;
    assert_eq!(status, 200, "{out}");
    cleanup(&pool, &[user]).await;
}

/// A file the account already holds counts at its stored size, whatever the
/// new manifest claims for it.
#[tokio::test]
async fn the_per_save_cap_counts_held_blobs_at_their_stored_size() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 1_800_000_000)], true).await;
    let (status, out) = init(&state, user, &Uuid::new_v4().to_string(), &[(1, 1)], true).await;
    assert_eq!(status, 413, "{out}");
    assert_eq!(out["actual_bytes"], 1_800_000_000u64);
    cleanup(&pool, &[user]).await;
}

#[tokio::test]
async fn the_whole_archive_upload_is_gone() {
    let resp = hoard_server::cloud::routes::saves::legacy_upload_gone().await;
    assert_eq!(resp.status().as_u16(), 410);
}

// ---- level 10: catalogue entries no version points at

async fn entry_paths(pool: &PgPool, save_id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT relative_path FROM file_entries WHERE save_id = $1 ORDER BY relative_path",
    )
    .bind(save_id)
    .fetch_all(pool)
    .await
    .expect("entries")
}

async fn orphan_entry(pool: &PgPool, save_id: &str, seed: u16) {
    sqlx::query(
        "INSERT INTO file_entries (save_id, relative_path, sha256, size_bytes)
         VALUES ($1, $2, decode($3, 'hex'), 1)",
    )
    .bind(save_id)
    .bind(format!("f{seed}.sav"))
    .bind(sha(seed))
    .execute(pool)
    .await
    .expect("orphan entry");
}

/// Files of a version as the restore reads them, through the catalogue.
async fn manifest_of(pool: &PgPool, save_id: &str, v: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT e.relative_path FROM save_versions sv
           JOIN version_files vf ON vf.version_id = sv.id
           JOIN file_entries e ON e.id = vf.entry_id
          WHERE sv.save_id = $1 AND sv.version_num = $2
          ORDER BY 1",
    )
    .bind(save_id)
    .bind(v)
    .fetch_all(pool)
    .await
    .expect("manifest")
}

fn cas_init_body(save_id: &str, slug: &str, base: i64, seeds: &[u16]) -> serde_json::Value {
    serde_json::json!({
        "save_id": save_id,
        "game_slug": slug,
        "label": "main",
        "base_version": base,
        "files": seeds.iter().map(|s| serde_json::json!({
            "relative_path": format!("f{s}.sav"),
            "sha256": sha(*s),
            "size_bytes": 10,
            "modified_at": 1,
        })).collect::<Vec<_>>(),
    })
}

async fn cas_init(state: &CloudState, user: Uuid, body: serde_json::Value) -> u16 {
    use axum::response::IntoResponse;
    let body = serde_json::from_value(body).expect("cas_init body");
    match hoard_server::cloud::routes::saves::cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::Json(body),
    )
    .await
    {
        Ok(r) => r.status().as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

/// Counting writes nothing; deleting takes exactly the entries nothing points
/// at, in this account only, and every version still reads whole.
#[tokio::test]
async fn catalog_gc_drops_only_entries_no_version_points_at() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let other = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    let b = new_save(&pool, other, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100), (2, 200)], true).await;
    add_version(&pool, user, &a, 2, &[(1, 100), (3, 300)], true).await;
    add_version(&pool, user, &a, 3, &[(4, 400)], false).await;
    assert_eq!(delete_version(&state, user, &a, 1).await, 204);
    orphan_entry(&pool, &a, 5).await;
    orphan_entry(&pool, &b, 6).await;

    let gc = hoard_server::cloud::catalog_gc::sweep;
    let counted = gc(&pool, Some(&[user]), false).await.expect("count");
    assert_eq!((counted.orphans, counted.deleted), (2, 0));
    assert_eq!(
        entry_paths(&pool, &a).await,
        ["f1.sav", "f2.sav", "f3.sav", "f4.sav", "f5.sav"]
    );

    let swept = gc(&pool, Some(&[user]), true).await.expect("sweep");
    assert_eq!((swept.saves, swept.busy, swept.deleted), (1, 0, 2));
    assert_eq!(
        entry_paths(&pool, &a).await,
        ["f1.sav", "f3.sav", "f4.sav"],
        "the pending upload's entry stays"
    );
    assert_eq!(manifest_of(&pool, &a, 2).await, ["f1.sav", "f3.sav"]);
    assert_eq!(manifest_of(&pool, &a, 3).await, ["f4.sav"]);
    assert_eq!(entry_paths(&pool, &b).await, ["f6.sav"], "another account");
    assert_eq!(refcount(&pool, user, 1).await, Some((1, false)));
    assert!(audit(&pool, &[user]).await.is_clean());

    let again = gc(&pool, Some(&[user]), true).await.expect("again");
    assert_eq!(again.deleted, 0);
    cleanup(&pool, &[user, other]).await;
}

/// An upload holds the save's row from `resolve_save_row` to its commit. The
/// sweep steps around it, and the entry the upload takes back is still there.
#[tokio::test]
async fn catalog_gc_leaves_a_save_an_upload_holds() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    orphan_entry(&pool, &a, 2).await;

    let mut upload = pool.begin().await.expect("tx");
    sqlx::query("UPDATE saves SET updated_at = now() WHERE id = $1")
        .bind(&a)
        .execute(&mut *upload)
        .await
        .expect("the lock cas_init takes");

    let swept = hoard_server::cloud::catalog_gc::sweep(&pool, Some(&[user]), true)
        .await
        .expect("sweep");
    assert_eq!((swept.busy, swept.deleted), (1, 0));

    // The upload reuses the entry it found, as cas_init's insert does.
    let (vid,): (i64,) = sqlx::query_as(
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
         VALUES ($1, 2, 1, '', '', 1, TRUE) RETURNING id",
    )
    .bind(&a)
    .fetch_one(&mut *upload)
    .await
    .expect("pending version");
    sqlx::query(
        "INSERT INTO version_files (version_id, entry_id, modified_at)
         SELECT $1, id, 0 FROM file_entries WHERE save_id = $2 AND relative_path = 'f2.sav'",
    )
    .bind(vid)
    .bind(&a)
    .execute(&mut *upload)
    .await
    .expect("reference");
    upload.commit().await.expect("upload commits");

    let swept = hoard_server::cloud::catalog_gc::sweep(&pool, Some(&[user]), true)
        .await
        .expect("sweep");
    assert_eq!((swept.busy, swept.deleted), (0, 0));
    assert_eq!(manifest_of(&pool, &a, 2).await, ["f2.sav"]);
    cleanup(&pool, &[user]).await;
}

/// The other order: the sweep holds the row and drops the entry, and a real
/// `cas_init` naming the same (path, sha) waits for it, then catalogues the
/// file again. The version it opens lists every file.
#[tokio::test]
async fn an_upload_behind_the_catalog_gc_catalogues_the_file_again() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    add_version(&pool, user, &a, 1, &[(1, 100)], true).await;
    orphan_entry(&pool, &a, 2).await;

    // The sweep's own two statements, held open.
    let mut gc = pool.begin().await.expect("tx");
    sqlx::query("SELECT 1 FROM saves WHERE id = $1 FOR NO KEY UPDATE SKIP LOCKED")
        .bind(&a)
        .fetch_one(&mut *gc)
        .await
        .expect("lock");
    let dropped = sqlx::query(
        "DELETE FROM file_entries e WHERE e.save_id = $1
           AND NOT EXISTS (SELECT 1 FROM version_files vf WHERE vf.entry_id = e.id)",
    )
    .bind(&a)
    .execute(&mut *gc)
    .await
    .expect("delete")
    .rows_affected();
    assert_eq!(dropped, 1);

    let upload = {
        let state = state.clone();
        let body = cas_init_body(&a, "game-a", 1, &[1, 2]);
        tokio::spawn(async move { cas_init(&state, user, body).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert!(
        !upload.is_finished(),
        "cas_init waits for the sweep's batch"
    );
    gc.commit().await.expect("sweep commits");

    assert_eq!(upload.await.expect("join"), 200);
    assert_eq!(manifest_of(&pool, &a, 2).await, ["f1.sav", "f2.sav"]);
    cleanup(&pool, &[user]).await;
}

// ---- level 11: a cap per save (0076)

/// A content-addressed version per number, each with its own file.
async fn versions(pool: &PgPool, user: Uuid, save_id: &str, nums: std::ops::RangeInclusive<i64>) {
    for n in nums {
        add_version(pool, user, save_id, n, &[(1000 + n as u16, 10)], true).await;
    }
}

async fn live_versions(pool: &PgPool, save_id: &str) -> Vec<i64> {
    sqlx::query_scalar(
        "SELECT version_num FROM save_versions
          WHERE save_id = $1 AND sha256 <> '' AND deleted_at IS NULL ORDER BY 1",
    )
    .bind(save_id)
    .fetch_all(pool)
    .await
    .expect("versions")
}

async fn save_cap(pool: &PgPool, save_id: &str) -> (Option<i32>, bool) {
    sqlx::query_as("SELECT max_versions, max_versions_set_at IS NOT NULL FROM saves WHERE id = $1")
        .bind(save_id)
        .fetch_one(pool)
        .await
        .expect("cap")
}

/// What `cas_commit` leaves behind, without the bucket: the pending version
/// committed and the head on it.
async fn settle(pool: &PgPool, save_id: &str, head: i64) {
    sqlx::query("UPDATE save_versions SET sha256 = 'digest' WHERE save_id = $1 AND sha256 = ''")
        .bind(save_id)
        .execute(pool)
        .await
        .expect("settle");
    sqlx::query("UPDATE saves SET latest_version_num = $2 WHERE id = $1")
        .bind(save_id)
        .bind(head)
        .execute(pool)
        .await
        .expect("head");
}

/// The body of an app that picks the cap a new save starts with.
fn new_app(mut body: serde_json::Value) -> serde_json::Value {
    body["initial_version_cap"] = 10.into();
    body
}

/// A server with `cloud.save_version_cap_default` on.
async fn capping_state(pool: PgPool) -> CloudState {
    let mut state = state_for(pool).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .save_version_cap_default = true;
    state
}

async fn set_save_cap(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    cap: Option<i64>,
    dry_run: bool,
) -> usize {
    let body =
        serde_json::from_value(serde_json::json!({ "max_versions": cap, "dry_run": dry_run }))
            .expect("body");
    hoard_server::cloud::routes::saves::set_save_max_versions(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path(save_id.to_string()),
        axum::Json(body),
    )
    .await
    .expect("set cap")
    .0
    .pruned
}

async fn prune_save(state: &CloudState, user: Uuid, save_id: &str) -> usize {
    hoard_server::cloud::purge::prune_version_caps(state, user, Some(save_id))
        .await
        .expect("prune")
}

/// The one this has to get right: a save from before 0076 with more than ten
/// versions, pushed to by an app that shows caps, keeps every version.
#[tokio::test]
async fn a_save_from_before_keeps_every_version_after_a_new_upload() {
    let Some(pool) = pool().await else { return };
    let state = capping_state(pool.clone()).await;
    let user = new_user(&pool).await;
    let a = new_save(&pool, user, "game-a").await;
    versions(&pool, user, &a, 1..=15).await;

    let body = new_app(cas_init_body(&a, "game-a", 15, &[1, 2]));
    assert_eq!(cas_init(&state, user, body).await, 200);
    settle(&pool, &a, 16).await;
    assert_eq!(prune_save(&state, user, &a).await, 0);

    assert_eq!(live_versions(&pool, &a).await, (1..=16).collect::<Vec<_>>());
    assert_eq!(
        save_cap(&pool, &a).await,
        (None, false),
        "an old row gets no cap"
    );
    cleanup(&pool, &[user]).await;
}

/// New saves start at the app's ten, and a save from an app that sends none
/// starts with no cap. The cap counts automatic versions: manual and pinned
/// ones stay, the head too, and so does every tenth as a backup.
#[tokio::test]
async fn a_save_an_app_that_shows_the_cap_creates_starts_at_ten() {
    let Some(pool) = pool().await else { return };
    let state = capping_state(pool.clone()).await;
    let user = new_user(&pool).await;
    let new_id = Uuid::new_v4().to_string();
    let old_id = Uuid::new_v4().to_string();
    assert_eq!(
        cas_init(
            &state,
            user,
            new_app(cas_init_body(&new_id, "game-new", 0, &[1]))
        )
        .await,
        200
    );
    assert_eq!(
        cas_init(&state, user, cas_init_body(&old_id, "game-old", 0, &[1])).await,
        200
    );
    assert_eq!(save_cap(&pool, &new_id).await, (Some(10), false));
    assert_eq!(save_cap(&pool, &old_id).await, (None, false), "older app");

    for id in [&new_id, &old_id] {
        sqlx::query("DELETE FROM save_versions WHERE save_id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        versions(&pool, user, id, 1..=14).await;
    }
    sqlx::query("UPDATE save_versions SET notes = 'manual' WHERE save_id = $1 AND version_num = 2")
        .bind(&new_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE save_versions SET is_pinned = TRUE WHERE save_id = $1 AND version_num = 1")
        .bind(&new_id)
        .execute(&pool)
        .await
        .unwrap();

    // 14 versions: 1 pinned, 2 manual, 10 a backup, 11 automatic of which
    // 10 stay.
    assert_eq!(prune_save(&state, user, &new_id).await, 1);
    assert_eq!(
        live_versions(&pool, &new_id).await,
        [1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
    );
    assert_eq!(prune_save(&state, user, &old_id).await, 0);
    assert_eq!(live_versions(&pool, &old_id).await.len(), 14);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// Lifting the cap is a choice the save remembers, and it deletes nothing,
/// then or later.
#[tokio::test]
async fn a_lifted_save_cap_stays_lifted() {
    let Some(pool) = pool().await else { return };
    let state = capping_state(pool.clone()).await;
    let user = new_user(&pool).await;
    let id = Uuid::new_v4().to_string();
    cas_init(&state, user, new_app(cas_init_body(&id, "game-a", 0, &[1]))).await;
    sqlx::query("DELETE FROM save_versions WHERE save_id = $1")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    versions(&pool, user, &id, 1..=10).await;

    assert_eq!(set_save_cap(&state, user, &id, None, true).await, 0);
    assert_eq!(set_save_cap(&state, user, &id, None, false).await, 0);
    assert_eq!(
        save_cap(&pool, &id).await,
        (None, true),
        "lifted, not never set"
    );
    versions(&pool, user, &id, 11..=13).await;
    assert_eq!(prune_save(&state, user, &id).await, 0);
    assert_eq!(live_versions(&pool, &id).await.len(), 13);

    // Choosing one prunes at once, after the same count the dialog shows. The
    // backup, 10, stays out of it.
    assert_eq!(set_save_cap(&state, user, &id, Some(4), true).await, 8);
    assert_eq!(live_versions(&pool, &id).await.len(), 13, "a dry run");
    assert_eq!(set_save_cap(&state, user, &id, Some(4), false).await, 8);
    assert_eq!(live_versions(&pool, &id).await, [9, 10, 11, 12, 13]);
    assert_eq!(save_cap(&pool, &id).await, (Some(4), true));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// Both caps are limits and the stricter applies, so lifting the account's
/// never deletes anything, and the save's own keeps holding.
#[tokio::test]
async fn the_stricter_of_the_two_caps_applies() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let capped = new_save(&pool, user, "game-a").await;
    let legacy = new_save(&pool, user, "game-b").await;
    sqlx::query("UPDATE saves SET max_versions = 10 WHERE id = $1")
        .bind(&capped)
        .execute(&pool)
        .await
        .unwrap();
    versions(&pool, user, &capped, 1..=8).await;
    versions(&pool, user, &legacy, 1..=8).await;

    let account =
        |cap| hoard_server::cloud::purge::count_version_cap_excess(&state, user, cap, false);
    assert_eq!(account(5).await.unwrap(), 6, "three in each save");
    sqlx::query("UPDATE profiles SET max_versions = 5 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        hoard_server::cloud::purge::prune_version_caps(&state, user, None)
            .await
            .unwrap(),
        6
    );

    sqlx::query("UPDATE profiles SET max_versions = NULL WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    versions(&pool, user, &capped, 9..=15).await;
    versions(&pool, user, &legacy, 9..=15).await;
    assert_eq!(prune_save(&state, user, &legacy).await, 0, "no cap left");
    assert_eq!(prune_save(&state, user, &capped).await, 1, "its own ten");
    assert_eq!(live_versions(&pool, &capped).await.len(), 11, "ten and 10");
    assert_eq!(live_versions(&pool, &legacy).await.len(), 12);
    cleanup(&pool, &[user]).await;
}

/// A deploy changes nothing until `cloud.save_version_cap_default` is on: the
/// cap the app asks for is not stored, and neither is one out of range.
#[tokio::test]
async fn the_app_s_cap_waits_for_the_switch() {
    let Some(pool) = pool().await else { return };
    let user = new_user(&pool).await;
    let off = Uuid::new_v4().to_string();
    let state = state_for(pool.clone()).await;
    let body = new_app(cas_init_body(&off, "game-a", 0, &[1]));
    assert_eq!(cas_init(&state, user, body).await, 200);
    assert_eq!(save_cap(&pool, &off).await, (None, false));

    let state = capping_state(pool.clone()).await;
    for (n, cap) in [(0, 0), (1, 10_001), (2, -3)] {
        let id = Uuid::new_v4().to_string();
        let mut body = cas_init_body(&id, &format!("game-b{n}"), 0, &[1]);
        body["initial_version_cap"] = cap.into();
        assert_eq!(cas_init(&state, user, body).await, 200);
        assert_eq!(save_cap(&pool, &id).await, (None, false), "{cap}");
    }
    cleanup(&pool, &[user]).await;
}

/// Past the cap every tenth automatic version stays as a backup, the newest ten
/// of them, and the listing says which. A manual copy on a tenth stays what it
/// is, and no backup takes its place.
#[tokio::test]
async fn every_tenth_version_stays_as_a_backup() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let user = new_user(&pool).await;
    let id = new_save(&pool, user, "game-a").await;
    sqlx::query("UPDATE saves SET max_versions = 10 WHERE id = $1")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    versions(&pool, user, &id, 1..=125).await;
    sqlx::query(
        "UPDATE save_versions SET notes = 'manual' WHERE save_id = $1 AND version_num = 110",
    )
    .bind(&id)
    .execute(&pool)
    .await
    .unwrap();

    // Eleven backups (10 to 120 but 110) of which 10 stay, and 113 ordinary
    // ones of which 10 stay.
    assert_eq!(prune_save(&state, user, &id).await, 104);
    let mut want: Vec<i64> = (2..=10).map(|n| n * 10).collect();
    want.push(110);
    want.extend(115..=125);
    assert_eq!(live_versions(&pool, &id).await, want);
    assert_eq!(prune_save(&state, user, &id).await, 0, "settled");

    let listed = hoard_server::cloud::routes::saves::list_versions(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path(id.clone()),
        axum::extract::Query(hoard_server::cloud::routes::saves::ListVersionsQuery {
            include_deleted: false,
        }),
    )
    .await
    .expect("list")
    .0;
    let mut keepers: Vec<i64> = listed
        .iter()
        .filter(|v| v.keeper)
        .map(|v| v.version_num)
        .collect();
    keepers.sort_unstable();
    assert_eq!(keepers, [20, 30, 40, 50, 60, 70, 80, 90, 100, 120]);

    // Without a cap nothing is a backup: there is nothing to be kept from.
    sqlx::query("UPDATE saves SET max_versions = NULL WHERE id = $1")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let listed = hoard_server::cloud::routes::saves::list_versions(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path(id.clone()),
        axum::extract::Query(hoard_server::cloud::routes::saves::ListVersionsQuery {
            include_deleted: false,
        }),
    )
    .await
    .expect("list")
    .0;
    assert!(listed.iter().all(|v| !v.keeper));
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user]).await;
}

/// Commits of one account in flight at once, each of which fits on its own and
/// no two together. On 15-11-2026 three of them passed the quota check against
/// the same figure in the same second, and an account with 3 GB ended at 4.18
/// GiB. Only the first may land now, and what the others uploaded goes with
/// them. Four rather than two: with two, the code before the fix let both in
/// only about one run in three, since the first often committed before the
/// second was checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_commits_cannot_overshoot_the_quota() {
    use hoard_server::cloud::routes::saves::{cas_commit, cas_init, CasFileEntry, CasInit};
    let Some(pool) = pool().await else { return };
    let Some(state) = bucket_state(pool.clone()).await else {
        return;
    };
    let user = new_user(&pool).await;
    let limit: i64 = 2 * 1024 * 1024 * 1024;
    // 150 bytes short of Free's limit; each version brings 100 new ones, so
    // there is room for one.
    sqlx::query("UPDATE profiles SET storage_bytes = $2 WHERE user_id = $1")
        .bind(user)
        .bind(limit - 150)
        .execute(&pool)
        .await
        .expect("fill the account");
    let ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };

    let mut pending = Vec::new();
    for (slug, seed) in [
        ("race-a", 901u16),
        ("race-b", 902),
        ("race-c", 903),
        ("race-d", 904),
    ] {
        let body = CasInit {
            lepton_shas: Vec::new(),
            v3_shas: Vec::new(),
            save_id: Uuid::new_v4().to_string(),
            game_slug: slug.into(),
            label: Some("default".into()),
            device_name: None,
            notes: None,
            backup_only: false,
            base_version: None,
            files: vec![CasFileEntry {
                relative_path: "save.dat".into(),
                sha256: sha(seed),
                size_bytes: 100,
                modified_at: Some(1),
            }],
            patch_from: Vec::new(),
            initial_version_cap: None,
            conditional_put: false,
        };
        let resp = cas_init(
            axum::extract::State(state.clone()),
            axum::Extension(ctx.clone()),
            axum::Json(body),
        )
        .await
        .expect("cas_init runs");
        assert_eq!(resp.status(), axum::http::StatusCode::OK, "each fits alone");
        let out: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .expect("init body"),
        )
        .expect("init json");
        put_blob(&state, user, seed, 100).await;
        pending.push((
            seed,
            out["save_id"].as_str().expect("save_id").to_string(),
            out["version_num"].as_i64().expect("version_num"),
        ));
    }

    let commits: Vec<_> = pending
        .into_iter()
        .map(|(seed, save_id, version)| {
            let state = state.clone();
            let ctx = ctx.clone();
            tokio::spawn(async move {
                let resp = cas_commit(
                    axum::extract::State(state),
                    axum::Extension(ctx),
                    axum::extract::Path((save_id, version)),
                    None,
                )
                .await
                .expect("cas_commit runs");
                (seed, resp.status())
            })
        })
        .collect();
    let mut outcome = Vec::new();
    for c in commits {
        outcome.push(c.await.expect("commit task"));
    }

    let accepted: Vec<u16> = outcome
        .iter()
        .filter(|(_, s)| *s == axum::http::StatusCode::OK)
        .map(|(seed, _)| *seed)
        .collect();
    let refused: Vec<u16> = outcome
        .iter()
        .filter(|(_, s)| *s == axum::http::StatusCode::PAYMENT_REQUIRED)
        .map(|(seed, _)| *seed)
        .collect();
    assert_eq!(
        (accepted.len(), refused.len()),
        (1, 3),
        "exactly one commit fits: {outcome:?}"
    );
    assert_eq!(storage(&pool, user).await, limit - 50);
    assert_eq!(refcount(&pool, user, accepted[0]).await, Some((1, false)));
    assert!(in_bucket(&state, user, accepted[0]).await);
    for seed in refused {
        assert_eq!(refcount(&pool, user, seed).await, None);
        assert!(
            !in_bucket(&state, user, seed).await,
            "the refused upload {seed} left its object behind"
        );
    }

    let _ = state
        .storage
        .delete_object(&r2::key_for_blob(user, &sha(accepted[0])))
        .await;
    cleanup(&pool, &[user]).await;
}

async fn mark_version(
    state: &CloudState,
    user: Uuid,
    save_id: &str,
    v: i64,
    marks: hoard_core::wire::VersionMarks,
) -> u16 {
    use axum::response::IntoResponse;
    match hoard_server::cloud::routes::saves::mark_version(
        axum::extract::State(state.clone()),
        axum::Extension(ctx(user)),
        axum::extract::Path((save_id.to_string(), v)),
        axum::Json(marks),
    )
    .await
    {
        Ok(code) => code.as_u16(),
        Err(e) => e.into_response().status().as_u16(),
    }
}

/// The user's marks through the real route: a secured version outlives the cap,
/// one only kept at the top does not, the places never repeat, and nobody
/// touches somebody else's version.
#[tokio::test]
async fn a_secured_version_outlives_the_cap() {
    use hoard_core::wire::VersionMarks;
    let Some(pool) = pool().await else { return };
    let state = capping_state(pool.clone()).await;
    let user = new_user(&pool).await;
    let stranger = new_user(&pool).await;
    let id = Uuid::new_v4().to_string();
    cas_init(&state, user, new_app(cas_init_body(&id, "game-a", 0, &[1]))).await;
    sqlx::query("DELETE FROM save_versions WHERE save_id = $1")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    versions(&pool, user, &id, 1..=14).await;

    let secure = VersionMarks {
        is_pinned: Some(true),
        name: Some("First day".into()),
        ..Default::default()
    };
    let place = |n| VersionMarks {
        pin_order: Some(n),
        ..Default::default()
    };
    assert_eq!(
        mark_version(&state, stranger, &id, 1, secure.clone()).await,
        403
    );
    assert_eq!(mark_version(&state, user, &id, 99, place(1)).await, 404);
    assert_eq!(mark_version(&state, user, &id, 1, secure).await, 204);
    assert_eq!(mark_version(&state, user, &id, 2, place(1)).await, 204);
    assert_eq!(
        mark_version(&state, user, &id, 14, place(i64::MAX)).await,
        204
    );
    assert_eq!(mark_version(&state, user, &id, 13, place(1)).await, 204);

    let top: Vec<(i64, i32)> = sqlx::query_as(
        "SELECT version_num, pin_order FROM save_versions
          WHERE save_id = $1 AND pin_order IS NOT NULL ORDER BY pin_order",
    )
    .bind(&id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(top, [(13, 1), (2, 2), (14, 3)]);

    prune_save(&state, user, &id).await;
    let live = live_versions(&pool, &id).await;
    assert!(live.contains(&1), "secured: {live:?}");
    assert!(!live.contains(&2), "only at the top: {live:?}");

    // By hand it still goes.
    assert_eq!(delete_version(&state, user, &id, 1).await, 204);
    assert!(audit(&pool, &[user]).await.is_clean());
    cleanup(&pool, &[user, stranger]).await;
}
