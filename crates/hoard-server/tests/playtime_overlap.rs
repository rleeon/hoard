//! A day two games were open at once, through both servers' `/playtime`.
//!
//! The cloud half needs a real Postgres and is skipped unless `HOARD_PG_TEST_URL` is
//! set, like `blob_accounting`. **Never point it at production.**

use serde_json::{json, Value};

/// Rust for three hours and Factorio for one of them.
fn both(overlap: Option<u64>) -> Value {
    let mut body = json!({
        "device_fp": "desk",
        "authoritative": false,
        "rows": [
            { "day": "2026-12-28", "game_slug": "rust", "secs": 10_800 },
            { "day": "2026-12-28", "game_slug": "factorio", "secs": 3_600 },
            { "day": "2026-12-27", "game_slug": "rust", "secs": 600 },
        ],
    });
    if let Some(secs) = overlap {
        body["overlap"] = json!({ "2026-12-28": secs });
    }
    body
}

/// Each upload and the seconds the day has after it. In order: they share a user.
fn steps() -> Vec<(&'static str, Value, u64)> {
    let mut stray = both(Some(3_600));
    stray["rows"] = json!([{ "day": "2026-12-27", "game_slug": "rust", "secs": 600 }]);
    let mut twice = both(Some(u64::MAX));
    twice["rows"].as_array_mut().unwrap().extend([
        json!({ "day": "2026-12-28", "game_slug": "rust", "secs": 10_800 }),
        json!({ "day": "nonsense", "game_slug": "rust", "secs": 10_800 }),
    ]);
    twice["overlap"]["nonsense"] = json!(60);
    let mut second = both(Some(3_600));
    second["device_fp"] = json!("laptop");
    vec![
        ("a client that does not send it", both(None), 14_400),
        ("told of the overlap", both(Some(3_600)), 10_800),
        ("the same again", both(Some(3_600)), 10_800),
        ("a day it does not restate", stray, 10_800),
        ("more than the day holds", both(Some(u64::MAX)), 0),
        ("a row sent twice and a day that is none", twice, 0),
        ("back to an old client", both(None), 14_400),
        ("told again", both(Some(3_600)), 10_800),
        ("a second device", second, 21_600),
    ]
}

fn check(what: &str, day: u64, got: &Value) {
    assert_eq!(got["days"]["2026-12-28"], json!(day), "{what}: {got}");
    assert_eq!(
        got["days"]["2026-12-27"].as_u64().unwrap() % 600,
        0,
        "{what}"
    );
    let others = got["days"]["2026-12-27"].as_u64().unwrap();
    assert_eq!(got["total_secs"], json!(day + others), "{what}");
    let games = got["by_game"].as_object().unwrap();
    assert!(!games.contains_key("__other__"), "{what}: {got}");
    let times = if what == "a second device" { 2 } else { 1 };
    assert_eq!(games["factorio"], json!(3_600 * times), "{what}");
    assert_eq!(
        got["daily_by_game"]["2026-12-28"],
        json!({ "rust": 10_800 * times, "factorio": 3_600 * times }),
        "{what}"
    );
}

#[tokio::test]
async fn self_hosted_days_are_real_time() {
    use axum::extract::{Extension, State};
    use axum::response::Json;
    use hoard_server::routes::playtime::{aggregate, upload};

    let dir = tempfile::tempdir().unwrap();
    let slashed = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
    let cfg = dir.path().join("config.toml");
    std::fs::write(
        &cfg,
        format!(
            r#"
[server]
host = "127.0.0.1"
port = 12421
public_url = "http://localhost:12421"
[storage]
data_dir = "{}"
max_snapshot_size_mb = 64
upload_timeout_secs = 600
[database]
url = "sqlite://{}"
max_connections = 1
[auth]
token_lifetime_days = 365
allow_registration = true
[retention]
trash_retention_days = 30
tmp_cleanup_hours = 24
[logging]
level = "warn"
format = "pretty"
"#,
            slashed(dir.path()),
            slashed(&dir.path().join("hoard.db")),
        ),
    )
    .unwrap();
    let config = hoard_server::config::Config::load(&cfg).unwrap();
    let pool = hoard_server::db::connect(&config.database.url, 1)
        .await
        .unwrap();

    // A server that already keeps hours: the table is built again under them.
    const USER: &str = "11111111-2222-4333-8444-555555555555";
    let mut before = sqlx::migrate!("./migrations");
    before.migrations = before
        .migrations
        .iter()
        .filter(|m| m.version < 26)
        .cloned()
        .collect();
    before.run(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, 'jacka', 'x')")
        .bind(USER)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO playtime (user_id, device_fp, day, game_slug, secs)
         VALUES (?, 'old', '2026-01-01', 'stellaris', 77)",
    )
    .bind(USER)
    .execute(&pool)
    .await
    .unwrap();
    hoard_server::db::run_migrations(&pool).await.unwrap();
    let kept: i64 =
        sqlx::query_scalar("DELETE FROM playtime WHERE device_fp = 'old' RETURNING secs")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, 77);

    let store = hoard_server::store::build_store(&config).await.unwrap();
    let state = std::sync::Arc::new(hoard_server::routes::health::ServerState {
        trusted_proxies: Default::default(),
        pool,
        config,
        start_time: std::time::Instant::now(),
        store,
        events: Default::default(),
    });
    let user = hoard_server::auth::AuthUser {
        user_id: USER.parse().unwrap(),
        username: "jacka".into(),
        is_admin: false,
    };
    for (what, body, day) in steps() {
        let sent = upload(
            Extension(user.clone()),
            State(state.clone()),
            Json(serde_json::from_value(body).unwrap()),
        )
        .await;
        assert!(sent.is_ok(), "{what}");
        let Json(got) = aggregate(Extension(user.clone()), State(state.clone()))
            .await
            .unwrap();
        check(what, day, &serde_json::to_value(got).unwrap());
    }
}

#[cfg(feature = "cloud")]
#[tokio::test]
async fn cloud_days_are_real_time() {
    use axum::extract::{Extension, State};
    use axum::response::Json;
    use hoard_server::cloud::auth::CloudUser;
    use hoard_server::cloud::routes::playtime::{aggregate, upload};
    use hoard_server::cloud::state::CloudState;

    let Ok(url) = std::env::var("HOARD_PG_TEST_URL") else {
        return;
    };
    let pool = hoard_server::cloud::db::connect(&url, 2).await.unwrap();
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS auth",
        "CREATE TABLE IF NOT EXISTS auth.users (id UUID PRIMARY KEY)",
        "CREATE OR REPLACE FUNCTION auth.uid() RETURNS UUID LANGUAGE sql STABLE AS $$ SELECT NULL::uuid $$",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    for role in ["anon", "authenticated", "service_role"] {
        let _ = sqlx::query(&format!("CREATE ROLE {role} NOLOGIN"))
            .execute(&pool)
            .await;
    }
    hoard_server::cloud::db::run_migrations(&pool)
        .await
        .unwrap();

    let id = uuid::Uuid::new_v4();
    let email = format!("{id}@test.invalid");
    sqlx::query("INSERT INTO auth.users (id) VALUES ($1)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO profiles (user_id, email) VALUES ($1, $2)")
        .bind(id)
        .bind(&email)
        .execute(&pool)
        .await
        .unwrap();

    let base = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    ))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(
        &cfg,
        base.replace(r#"endpoint = """#, r#"endpoint = "http://127.0.0.1:9""#)
            .replace(
                r#"supabase_jwks_url = """#,
                r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
            )
            .replace(r#"access_key_id = """#, r#"access_key_id = "test""#)
            .replace(r#"secret_access_key = """#, r#"secret_access_key = "test""#),
    )
    .unwrap();
    let config = hoard_server::config::Config::load(&cfg).unwrap();
    let r2 = hoard_server::cloud::r2::R2Store::from_config(&config.cloud.as_ref().unwrap().r2)
        .await
        .unwrap();
    let state = CloudState::for_test(pool.clone(), config, std::sync::Arc::new(r2));
    let user = CloudUser {
        user_id: id,
        email,
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };
    for (what, body, day) in steps() {
        let sent = upload(
            State(state.clone()),
            Extension(user.clone()),
            Json(serde_json::from_value(body).unwrap()),
        )
        .await;
        assert!(sent.is_ok(), "{what}");
        let Ok(Json(got)) = aggregate(State(state.clone()), Extension(user.clone())).await else {
            panic!("{what}");
        };
        check(what, day, &serde_json::to_value(got).unwrap());
    }

    // Only the row that belongs to no game may go below zero.
    let game = sqlx::query(
        "INSERT INTO playtime (user_id, device_fp, day, game_slug, secs)
         VALUES ($1, 'x', '2026-12-28', 'rust', -1)",
    )
    .bind(id)
    .execute(&pool)
    .await;
    assert!(game.is_err());
}
