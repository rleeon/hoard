//! Where each machine keeps each save, against a real Postgres.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `device_prune`:
//!
//! ```sh
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test device_saves
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_core::wire::{SavePlace, SavePlacesIn, SavePlacesQuery};
use hoard_server::cloud::routes::device_saves::{kept_elsewhere, record};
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

async fn device(pool: &PgPool, user_id: Uuid, name: &str) -> String {
    let fp = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO devices (user_id, device_name, fingerprint) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(name)
        .bind(&fp)
        .execute(pool)
        .await
        .expect("insert device");
    fp
}

async fn save(pool: &PgPool, user_id: Uuid, slug: &str) -> String {
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO saves (id, user_id, game_slug, label) VALUES ($1, $2, $3, 'main')")
        .bind(&id)
        .bind(user_id)
        .bind(slug)
        .execute(pool)
        .await
        .expect("insert save");
    id
}

fn place(id: &str, slug: &str, path: &str, version_num: Option<i64>) -> SavePlace {
    SavePlace {
        save_id: id.into(),
        game_slug: slug.into(),
        label: "main".into(),
        path: path.into(),
        version_num,
    }
}

fn looking_at(id: &str, slug: &str) -> SavePlacesQuery {
    SavePlacesQuery {
        save_id: id.into(),
        game_slug: slug.into(),
        label: "main".into(),
    }
}

#[tokio::test]
async fn each_machine_sees_the_folders_of_the_others() {
    let Some(pool) = pool().await else { return };
    let me = user(&pool).await;
    let (pc, deck) = (
        device(&pool, me, "pc").await,
        device(&pool, me, "deck").await,
    );
    let id = save(&pool, me, "factorio").await;

    // The deck knows the save by an id of its own, and says it twice.
    let body = SavePlacesIn {
        saves: vec![
            place("its-own-id", "factorio", "~/other", None),
            place(&id, "factorio", "~/.factorio/saves", Some(4)),
            place("never-uploaded", "celeste", "~/celeste", Some(1)),
        ],
        reset: true,
        ..Default::default()
    };
    record(&pool, me, &deck, &body).await.unwrap();

    let seen = kept_elsewhere(&pool, me, &pc, &looking_at(&id, "factorio"))
        .await
        .unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].device_name, "deck");
    assert_eq!(seen[0].path, "~/.factorio/saves");
    assert_eq!(seen[0].version_num, Some(4));
    assert_eq!(seen[0].version_at, None, "no such version on the server");
    let itself = kept_elsewhere(&pool, me, &deck, &looking_at("its-own-id", "factorio"))
        .await
        .unwrap();
    assert!(itself.is_empty());

    let gone = SavePlacesIn {
        gone: vec![id.clone()],
        ..Default::default()
    };
    record(&pool, me, &deck, &gone).await.unwrap();
    let seen = kept_elsewhere(&pool, me, &pc, &looking_at(&id, "factorio"))
        .await
        .unwrap();
    assert!(seen.is_empty());
}

/// Neither an account nor a machine it does not have can be written to or read.
#[tokio::test]
async fn nobody_else_gets_in() {
    let Some(pool) = pool().await else { return };
    let (me, stranger) = (user(&pool).await, user(&pool).await);
    let mine = device(&pool, me, "pc").await;
    let theirs = device(&pool, stranger, "theirs").await;
    let id = save(&pool, me, "factorio").await;
    let body = SavePlacesIn {
        saves: vec![place(&id, "factorio", "~/x", Some(1))],
        ..Default::default()
    };

    assert!(record(&pool, stranger, &theirs, &body).await.unwrap());
    assert!(!record(&pool, me, "a-machine-nobody-linked", &body)
        .await
        .unwrap());
    assert!(record(&pool, me, &mine, &body).await.unwrap());

    let seen = kept_elsewhere(&pool, me, "", &looking_at(&id, "factorio"))
        .await
        .unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].device_name, "pc");
    let peeked = kept_elsewhere(&pool, stranger, "", &looking_at(&id, "factorio"))
        .await
        .unwrap();
    assert!(peeked.is_empty());

    sqlx::query("DELETE FROM saves WHERE id = $1")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM device_saves WHERE save_id = $1")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
