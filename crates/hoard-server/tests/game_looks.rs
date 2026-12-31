//! What is picked for each game, against a real Postgres.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `device_saves`.
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_core::wire::{GameLook, LookField};
use hoard_server::cloud::routes::game_looks::{changed, record};
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
    sqlx::query("SELECT pg_advisory_lock(8_233_119_404)")
        .execute(&pool)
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
    sqlx::query("SELECT pg_advisory_unlock(8_233_119_404)")
        .execute(&pool)
        .await
        .expect("bootstrap unlock");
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

fn look(slug: &str, field: LookField, value: Option<&str>) -> GameLook {
    GameLook {
        game_slug: slug.into(),
        field,
        value: value.map(Into::into),
    }
}

#[tokio::test]
async fn a_pick_reaches_the_others_and_the_same_again_is_no_news() {
    let Some(pool) = pool().await else { return };
    let (ana, eva) = (user(&pool).await, user(&pool).await);
    let picked = vec![
        look("larp", LookField::Name, Some("GTA VI")),
        look("larp", LookField::Cover, Some("https://a/a.jpg")),
    ];
    assert_eq!(record(&pool, ana, picked.clone()).await.unwrap(), 2);
    assert_eq!(record(&pool, ana, picked.clone()).await.unwrap(), 0);
    let all = changed(&pool, ana, 0).await.unwrap();
    assert_eq!(all.looks.len(), 2);
    assert!(all.cursor > 0);
    assert!(changed(&pool, eva, 0).await.unwrap().looks.is_empty());

    // Given up is news, and its row stays for whoever was off.
    let given_up = vec![look("larp", LookField::Cover, None)];
    assert_eq!(record(&pool, ana, given_up.clone()).await.unwrap(), 1);
    let since = changed(&pool, ana, all.cursor).await.unwrap();
    assert!(since.looks.contains(&given_up[0]));
    assert!(since.cursor >= all.cursor);

    // An answer a day later brings nothing it already had.
    let later = changed(&pool, ana, since.cursor + 86_400_000)
        .await
        .unwrap();
    assert!(later.looks.is_empty());
}

#[tokio::test]
async fn an_account_at_its_limit_can_still_change_what_it_has() {
    let Some(pool) = pool().await else { return };
    let ana = user(&pool).await;
    sqlx::query(
        "INSERT INTO game_looks (user_id, game_slug, field, value, changed_at)
         SELECT $1, 'g' || n, 'name', 'x', 1 FROM generate_series(1, 9000) n",
    )
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();
    let new = vec![look("one-more", LookField::Name, Some("y"))];
    assert_eq!(record(&pool, ana, new).await.unwrap(), 0);
    let old = vec![look("g7", LookField::Name, Some("y"))];
    assert_eq!(record(&pool, ana, old).await.unwrap(), 1);
}
