//! `GET /v1/cloud/version-counts` has to count what `list_versions` lists, or
//! the Panel's numbers stop matching a game's history. Against a real
//! Postgres, skipped unless `HOARD_PG_TEST_URL` is set (see `sync_manifest`).
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::routes::saves::version_counts_for;
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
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

async fn user(pool: &PgPool) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO auth.users (id) VALUES ($1)")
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

async fn save(pool: &PgPool, user: Uuid, slug: &str) -> String {
    let id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES ($1, $2, $3, 'default', 0)",
    )
    .bind(&id)
    .bind(user)
    .bind(slug)
    .execute(pool)
    .await
    .expect("save");
    id
}

/// `sha256` empty is an upload that never committed; `deleted` is the trash.
async fn version(pool: &PgPool, save: &str, n: i64, sha256: &str, deleted: bool) {
    sqlx::query(
        "INSERT INTO save_versions
           (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed, deleted_at)
         VALUES ($1, $2, 1000, $3, '', 1, TRUE, CASE WHEN $4 THEN now() END)",
    )
    .bind(save)
    .bind(n)
    .bind(sha256)
    .bind(deleted)
    .execute(pool)
    .await
    .expect("version");
}

async fn cleanup(pool: &PgPool, user: Uuid) {
    for sql in [
        "DELETE FROM saves WHERE user_id = $1",
        "DELETE FROM profiles WHERE user_id = $1",
        "DELETE FROM auth.users WHERE id = $1",
    ] {
        let _ = sqlx::query(sql).bind(user).execute(pool).await;
    }
}

#[tokio::test]
async fn counts_what_the_history_lists() {
    let Some(pool) = pool().await else { return };
    let me = user(&pool).await;
    let other = user(&pool).await;

    let busy = save(&pool, me, "busy-game").await;
    for n in 1..=3 {
        version(&pool, &busy, n, "a", false).await;
    }
    version(&pool, &busy, 4, "a", true).await;
    version(&pool, &busy, 5, "", false).await;
    let empty = save(&pool, me, "empty-game").await;
    let theirs = save(&pool, other, "busy-game").await;
    version(&pool, &theirs, 1, "a", false).await;

    let counts = version_counts_for(&pool, me).await.expect("counts");
    assert_eq!(counts.len(), 2, "another user's save leaked in: {counts:?}");
    assert_eq!(
        counts[&busy], 3,
        "trash and uncommitted uploads are not versions"
    );
    assert_eq!(
        counts[&empty], 0,
        "a save with nothing committed is a 0, not missing"
    );

    cleanup(&pool, me).await;
    cleanup(&pool, other).await;
}
