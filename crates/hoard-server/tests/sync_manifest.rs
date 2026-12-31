//! The sync poll's fingerprint cache (`cloud/routes/sync.rs`), against a real
//! Postgres. The cache is only as good as the fingerprint: a change it misses
//! is a new version the other devices never hear about. So every column the
//! poll carries gets moved here, one at a time, and the fingerprint has to move
//! with it.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `blob_sha_paths`:
//!
//! ```sh
//! docker run -d --name hoard-pg -p 55432:5432 \
//!   -e POSTGRES_PASSWORD=hoard -e POSTGRES_DB=hoard postgres:17
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test sync_manifest
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::routes::sync::{cached_fingerprint, fingerprint, saves_for};
use hoard_server::cloud::state::CloudState;
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
    // Same bootstrap as `blob_sha_paths`, lock taken on one connection so the
    // unlock lands on it too.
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

/// One user with one save at version 1.
async fn seed(pool: &PgPool) -> (Uuid, String) {
    let user = Uuid::new_v4();
    let save_id = Uuid::new_v4().to_string();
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
    add_save(pool, user, &save_id).await;
    (user, save_id)
}

async fn add_save(pool: &PgPool, user: Uuid, save_id: &str) {
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES ($1, $2, 'test-game', 'default', 1)",
    )
    .bind(save_id)
    .bind(user)
    .execute(pool)
    .await
    .expect("save");
    sqlx::query(
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
         VALUES ($1, 1, 1000, 'a', '', 1, TRUE)",
    )
    .bind(save_id)
    .execute(pool)
    .await
    .expect("version");
}

async fn cleanup(pool: &PgPool, user: Uuid) {
    let _ = sqlx::query("DELETE FROM saves WHERE user_id = $1")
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

async fn run(pool: &PgPool, sql: &str, save_id: &str) {
    sqlx::query(sql)
        .bind(save_id)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

#[tokio::test]
async fn every_column_the_poll_carries_moves_the_fingerprint() {
    let Some(pool) = pool().await else { return };
    let (user, save) = seed(&pool).await;

    let mut prev = fingerprint(&pool, user).await.expect("fingerprint");
    assert_eq!(
        prev,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "nothing changed, so neither may the fingerprint"
    );

    // The version columns are the ones that matter: the `saves` trigger bumps
    // `updated_at` on any update of its own row, but nothing touches the save
    // when only its latest version changes.
    let changes = [
        "UPDATE save_versions SET size_bytes = 2000 WHERE save_id = $1",
        "UPDATE save_versions SET sha256 = 'b' WHERE save_id = $1",
        "UPDATE save_versions SET parent_version = 7 WHERE save_id = $1",
        "UPDATE save_versions SET file_count = 2 WHERE save_id = $1",
        "UPDATE saves SET label = 'with, a \"quote\" (and parens)' WHERE id = $1",
        "UPDATE saves SET game_slug = 'other-game' WHERE id = $1",
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
         VALUES ($1, 2, 1000, 'c', '', 1, TRUE)",
        "UPDATE saves SET latest_version_num = 2 WHERE id = $1",
        "UPDATE saves SET archived_at = now() WHERE id = $1",
        "UPDATE saves SET archived_at = NULL WHERE id = $1",
        "UPDATE saves SET backup_only = true WHERE id = $1",
    ];
    for sql in changes {
        run(&pool, sql, &save).await;
        let now = fingerprint(&pool, user).await.expect("fingerprint");
        // A second version that is not the latest is not in the list, so that
        // one step is the only one allowed to leave the fingerprint alone.
        if sql.starts_with("INSERT") {
            assert_eq!(now, prev, "a non-latest version is not part of the poll");
        } else {
            assert_ne!(now, prev, "missed: {sql}");
        }
        prev = now;
    }

    // Another save showing up moves it, and another user's saves do not.
    run(
        &pool,
        "UPDATE saves SET backup_only = false WHERE id = $1",
        &save,
    )
    .await;
    let before = fingerprint(&pool, user).await.expect("fingerprint");
    let (other, _) = seed(&pool).await;
    assert_eq!(
        before,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "another user's saves leaked into the fingerprint"
    );
    add_save(&pool, user, &Uuid::new_v4().to_string()).await;
    assert_ne!(
        before,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "a new save went unnoticed"
    );

    cleanup(&pool, user).await;
    cleanup(&pool, other).await;
}

#[tokio::test]
async fn the_poll_answers_fresh_after_a_change() {
    let Some(pool) = pool().await else { return };
    let (user, save) = seed(&pool).await;

    let first = saves_for(&pool, user).await.expect("first poll");
    assert_eq!(
        cached_fingerprint(user),
        Some(fingerprint(&pool, user).await.expect("fingerprint")),
        "the first poll fills the cache, so the next one skips the full read"
    );
    assert_eq!(first, saves_for(&pool, user).await.expect("second poll"));

    run(
        &pool,
        "UPDATE save_versions SET sha256 = 'fresh' WHERE save_id = $1",
        &save,
    )
    .await;
    let after = saves_for(&pool, user).await.expect("poll after the change");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].latest_sha256, "fresh", "served a stale list");

    cleanup(&pool, user).await;
}

/// Fifteen saves nobody had played in months went to the top of "Recent", after a
/// device asked about files that were already here.
#[tokio::test]
async fn the_date_is_the_latest_versions() {
    let Some(pool) = pool().await else { return };
    let (user, save) = seed(&pool).await;
    run(
        &pool,
        "UPDATE save_versions SET created_at = '2026-08-20T06:56:00Z' WHERE save_id = $1",
        &save,
    )
    .await;
    let date = || async {
        let list = saves_for(&pool, user).await.expect("poll");
        list[0].updated_at.clone()
    };
    assert_eq!(date().await, "2026-08-20T06:56:00Z");

    run(
        &pool,
        "UPDATE saves SET label = 'main' WHERE id = $1",
        &save,
    )
    .await;
    assert_eq!(date().await, "2026-08-20T06:56:00Z", "a rename is no copy");

    run(
        &pool,
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed,
            created_at)
         VALUES ($1, 2, 1000, 'c', '', 1, TRUE, '2026-12-31T17:00:00Z')",
        &save,
    )
    .await;
    run(
        &pool,
        "UPDATE saves SET latest_version_num = 2 WHERE id = $1",
        &save,
    )
    .await;
    assert_eq!(date().await, "2026-12-31T17:00:00Z");

    cleanup(&pool, user).await;
}

/// A `CloudState` whose R2 is a dead endpoint: the poll never touches it.
async fn state_for(pool: PgPool) -> CloudState {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let dir = std::env::temp_dir().join(format!("hoard-sync-test-{}", Uuid::new_v4()));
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

async fn poll(
    state: &CloudState,
    user: Uuid,
    if_none_match: Option<&str>,
) -> (u16, Option<String>) {
    use axum::http::header;
    let mut headers = axum::http::HeaderMap::new();
    if let Some(tag) = if_none_match {
        headers.insert(header::IF_NONE_MATCH, tag.parse().expect("header value"));
    }
    let resp = hoard_server::cloud::routes::sync::manifest(
        axum::extract::State(state.clone()),
        axum::Extension(hoard_server::cloud::auth::CloudUser {
            user_id: user,
            email: format!("{user}@test.invalid"),
            role: "authenticated".into(),
            avatar_url: None,
            display_name: None,
        }),
        headers,
    )
    .await
    .expect("poll");
    let etag = resp
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    (resp.status().as_u16(), etag)
}

#[tokio::test]
async fn an_unchanged_list_answers_304() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let (user, save) = seed(&pool).await;

    let (status, etag) = poll(&state, user, None).await;
    assert_eq!(status, 200);
    let etag = etag.expect("the list carries its etag");
    assert_eq!(poll(&state, user, Some(&etag)).await.0, 304);

    run(
        &pool,
        "UPDATE save_versions SET sha256 = 'moved' WHERE save_id = $1",
        &save,
    )
    .await;
    let (status, fresh) = poll(&state, user, Some(&etag)).await;
    assert_eq!(status, 200, "a changed list comes in full");
    assert_ne!(fresh.as_deref(), Some(etag.as_str()));

    cleanup(&pool, user).await;
}

#[tokio::test]
async fn deletes_move_the_fingerprint_only_when_the_list_changes() {
    let Some(pool) = pool().await else { return };
    let (user, save) = seed(&pool).await;
    run(
        &pool,
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
         VALUES ($1, 2, 1000, 'c', '', 1, TRUE)",
        &save,
    )
    .await;
    run(
        &pool,
        "UPDATE saves SET latest_version_num = 2 WHERE id = $1",
        &save,
    )
    .await;

    // Version 1 is history now: pruning it leaves the list as it was.
    let before = fingerprint(&pool, user).await.expect("fingerprint");
    run(
        &pool,
        "DELETE FROM save_versions WHERE save_id = $1 AND version_num = 1",
        &save,
    )
    .await;
    assert_eq!(
        before,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "an old version is not part of the poll"
    );

    // The latest one is.
    run(
        &pool,
        "DELETE FROM save_versions WHERE save_id = $1 AND version_num = 2",
        &save,
    )
    .await;
    let after_head = fingerprint(&pool, user).await.expect("fingerprint");
    assert_ne!(
        before, after_head,
        "deleting the latest version went unseen"
    );

    // So is the save going away, versions and all.
    run(&pool, "DELETE FROM saves WHERE id = $1", &save).await;
    assert_ne!(
        after_head,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "a deleted save went unseen"
    );

    cleanup(&pool, user).await;
}

// Ids are taken at insert and seen at commit. A change committing after a later
// one must still move the fingerprint, which a newest-id fingerprint would miss.
#[tokio::test]
async fn a_change_that_commits_late_still_moves_the_fingerprint() {
    let Some(pool) = pool().await else { return };
    let (user, first) = seed(&pool).await;
    // `add_save` always names its save the same; move the first one aside.
    run(
        &pool,
        "UPDATE saves SET game_slug = 'first' WHERE id = $1",
        &first,
    )
    .await;
    let second = Uuid::new_v4().to_string();
    add_save(&pool, user, &second).await;

    let mut slow = pool.begin().await.expect("slow transaction");
    sqlx::query("UPDATE save_versions SET sha256 = 'slow' WHERE save_id = $1")
        .bind(&first)
        .execute(&mut *slow)
        .await
        .expect("slow change");
    run(
        &pool,
        "UPDATE save_versions SET sha256 = 'fast' WHERE save_id = $1",
        &second,
    )
    .await;

    let seen = fingerprint(&pool, user).await.expect("fingerprint");
    slow.commit().await.expect("commit the slow change");
    assert_ne!(
        seen,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "the late commit went unseen"
    );

    cleanup(&pool, user).await;
}

#[tokio::test]
async fn pruning_keeps_the_fingerprint_working() {
    let Some(pool) = pool().await else { return };
    let (user, save) = seed(&pool).await;
    for sha in ["p1", "p2", "p3"] {
        sqlx::query("UPDATE save_versions SET sha256 = $2 WHERE save_id = $1")
            .bind(&save)
            .bind(sha)
            .execute(&pool)
            .await
            .expect("change");
    }
    let rows = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM save_list_changes WHERE user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .expect("count")
    };
    assert!(rows(pool.clone()).await > 1);

    hoard_server::cloud::routes::sync::prune_changes(&pool, Some(user))
        .await
        .expect("prune");
    assert_eq!(
        rows(pool.clone()).await,
        1,
        "the newest row per account stays"
    );

    let pruned = fingerprint(&pool, user).await.expect("fingerprint");
    assert_ne!(pruned, "", "an account with saves keeps a fingerprint");
    run(
        &pool,
        "UPDATE save_versions SET sha256 = 'after' WHERE save_id = $1",
        &save,
    )
    .await;
    assert_ne!(
        pruned,
        fingerprint(&pool, user).await.expect("fingerprint"),
        "a change after pruning went unseen"
    );

    // An account that is gone leaves nothing behind.
    cleanup(&pool, user).await;
    hoard_server::cloud::routes::sync::prune_changes(&pool, Some(user))
        .await
        .expect("prune");
    assert_eq!(rows(pool.clone()).await, 0);
}
