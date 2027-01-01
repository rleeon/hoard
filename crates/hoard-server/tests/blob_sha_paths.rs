//! Every cloud path that reads or writes a `sha256`, against a real Postgres.
//!
//! The cloud module talks to the database through runtime `sqlx::query()`, not
//! the `query!` macro, so **nothing here is checked at compile time**. Bind a
//! `String` where the column is `bytea` and it builds, ships, and fails on the
//! first user who touches that route. `cargo check --features cloud` will not
//! save you, and neither will the unit tests: the whole surface is SQL.
//!
//! So this file exists to be the thing that fails first, on a laptop, when the
//! storage type of a sha changes. It is deliberately about *coverage of the
//! query surface* rather than about behaviour, most of which is already pinned
//! elsewhere. Each test drives a real entry point and asserts something small;
//! the point is that the SQL executed at all.
//!
//! The functions that take a `CloudState` get one pointed at a dead R2
//! endpoint. Object deletion is best-effort by design (a failed delete only
//! leaks a blob for a later sweep, it never fails the request), so the SQL runs
//! to completion and only the network call gives up. That is the half being
//! tested.
//!
//! Skipped unless `HOARD_PG_TEST_URL` is set, like `downgrade_grace`:
//!
//! ```sh
//! docker run -d --name hoard-pg -p 55432:5432 \
//!   -e POSTGRES_PASSWORD=hoard -e POSTGRES_DB=hoard postgres:17
//! export HOARD_PG_TEST_URL=postgres://postgres:hoard@localhost:55432/hoard
//! cargo test -p hoard-server --features cloud --test blob_sha_paths
//! ```
//!
//! **Never point it at production.** It runs migrations on whatever it is given.

#![cfg(feature = "cloud")]

use hoard_server::cloud::state::CloudState;
use sqlx::PgPool;
use uuid::Uuid;

/// Drive the manifest route the way a client does and hand back the `files`
/// array. `zstd` is the client saying whether it can decode compressed blobs.
async fn manifest_files(
    state: &CloudState,
    user: &hoard_server::cloud::auth::CloudUser,
    save_id: &str,
    zstd: bool,
) -> Vec<serde_json::Value> {
    let resp = hoard_server::cloud::routes::saves::version_manifest(
        axum::extract::State(state.clone()),
        axum::Extension(user.clone()),
        axum::extract::Path((save_id.to_string(), 1i64)),
        axum::http::HeaderMap::new(),
        axum::extract::Query(hoard_server::cloud::routes::saves::ManifestQuery {
            encodings: None,
            presign: true,
            zstd,
            patch: false,
        }),
    )
    .await
    .expect("manifest runs");
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    json["files"].as_array().expect("files").clone()
}

/// A sha-shaped string: 64 lowercase hex. `seed` varies the tail so a test can
/// mint several distinct ones without thinking about it.
fn sha(seed: u8) -> String {
    format!("{:02x}{}", seed, "0".repeat(62))
}

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 5)
        .await
        .expect("connect to the test database");
    // Same bootstrap dance as `downgrade_grace`, lock included: taken on one
    // connection rather than the pool, or the unlock lands elsewhere and every
    // later test binary blocks on it forever.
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

/// A `CloudState` whose R2 points nowhere reachable. Building the client does
/// not open a connection, so this is free until something actually calls out.
async fn state_for(pool: PgPool) -> CloudState {
    // The committed example, with the R2 endpoint pointed somewhere dead. It
    // is used as the base instead of a hand-written stub because it is the one
    // file guaranteed to carry every field the loader demands; a stub goes
    // stale the day somebody adds a setting, and it fails as a confusing
    // parse error in an unrelated test.
    //
    // Port 9 is discard, so the best-effort R2 deletes these paths make are
    // refused at once instead of hanging the test on a connect timeout.
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let dir = std::env::temp_dir().join(format!("hoard-sha-test-{}", Uuid::new_v4()));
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
    .expect("r2 client (building one opens no connection)");
    CloudState::for_test(pool, config, std::sync::Arc::new(r2))
}

/// One user, one save, `versions` committed versions of `files` files each.
/// Every file of every version points at the same shas, which is the shape that
/// matters here: the manifest repeats, the blobs are shared and refcounted.
async fn seed(pool: &PgPool, versions: i64, files: u8) -> (Uuid, String) {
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
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES ($1, $2, 'test-game', 'default', $3)",
    )
    .bind(&save_id)
    .bind(user)
    .bind(versions)
    .execute(pool)
    .await
    .expect("save");

    for f in 0..files {
        sqlx::query(
            "INSERT INTO cloud_blobs (user_id, sha256, size_bytes, refcount)
             VALUES ($1, decode($2, 'hex'), 1000, $3)",
        )
        .bind(user)
        .bind(sha(f))
        .bind(versions)
        .execute(pool)
        .await
        .expect("blob");
    }

    for v in 1..=versions {
        sqlx::query(
            "INSERT INTO save_versions
               (save_id, version_num, size_bytes, sha256, r2_key, file_count, content_addressed)
             VALUES ($1, $2, $3, 'x', '', $4, TRUE)",
        )
        .bind(&save_id)
        .bind(v)
        .bind(1000 * i64::from(files))
        .bind(i64::from(files))
        .execute(pool)
        .await
        .expect("version");
        for f in 0..files {
            // The interned pair is the manifest: the catalogue entry, then the
            // version's reference to it.
            sqlx::query(
                "WITH e AS (
                     INSERT INTO file_entries (save_id, relative_path, sha256, size_bytes)
                     VALUES ($1, $3, decode($4, 'hex'), 1000)
                     ON CONFLICT (save_id, relative_path, sha256) DO NOTHING
                     RETURNING id
                 )
                 INSERT INTO version_files (version_id, entry_id, modified_at)
                 SELECT v.id, COALESCE((SELECT id FROM e),
                                       (SELECT id FROM file_entries
                                         WHERE save_id = $1 AND relative_path = $3
                                           AND sha256 = decode($4, 'hex'))), 0
                   FROM save_versions v
                  WHERE v.save_id = $1 AND v.version_num = $2
                 ON CONFLICT DO NOTHING",
            )
            .bind(&save_id)
            .bind(v)
            .bind(format!("file{f}.sav"))
            .bind(sha(f))
            .execute(pool)
            .await
            .expect("interned rows");
        }
    }
    (user, save_id)
}

async fn cleanup(pool: &PgPool, user: Uuid) {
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

/// `prune_version_caps` is the widest of these: it selects victims, reads
/// `DISTINCT sha256` off their manifests, and drives the refcount decrement
/// that frees a blob. Three separate sha-typed queries in one call.
#[tokio::test]
async fn version_cap_prune_walks_the_manifest_and_frees_blobs() {
    let Some(pool) = pool().await else { return };
    let (user, _save) = seed(&pool, 5, 3).await;
    sqlx::query("UPDATE profiles SET max_versions = 2 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .expect("cap");

    let state = state_for(pool.clone()).await;
    let pruned = hoard_server::cloud::purge::prune_version_caps(&state, user, None)
        .await
        .expect("prune runs");

    // Five versions, cap of two, and the head is never a victim.
    assert_eq!(pruned, 3, "versions over the cap");
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM save_versions WHERE save_id IN (SELECT id FROM saves WHERE user_id = $1)")
            .bind(user)
            .fetch_one(&pool)
            .await
            .expect("count");
    assert_eq!(left, 2);
    // The manifests went with them, and the refcounts came down by three.
    let refs: i64 = sqlx::query_scalar("SELECT min(refcount) FROM cloud_blobs WHERE user_id = $1")
        .bind(user)
        .fetch_one(&pool)
        .await
        .expect("refcount");
    assert_eq!(refs, 2, "one decrement per pruned version");

    cleanup(&pool, user).await;
}

/// The dry-run half of the same feature, and the one the confirmation dialog
/// shows a number from.
#[tokio::test]
async fn version_cap_preview_counts_without_touching_anything() {
    let Some(pool) = pool().await else { return };
    let (user, _save) = seed(&pool, 4, 2).await;
    let state = state_for(pool.clone()).await;

    let n = hoard_server::cloud::purge::count_version_cap_excess(&state, user, 2, false)
        .await
        .expect("preview runs");
    assert_eq!(n, 2);

    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM save_versions WHERE save_id IN (SELECT id FROM saves WHERE user_id = $1)")
            .bind(user)
            .fetch_one(&pool)
            .await
            .expect("count");
    assert_eq!(left, 4, "a dry run writes nothing");

    cleanup(&pool, user).await;
}

/// `storage_footprint` joins the two sha columns directly
/// (`cloud_blobs.sha256 = file_entries.sha256`). If one side changes
/// storage type and the other does not, this is where Postgres says
/// "operator does not exist".
#[tokio::test]
async fn shared_groups_joins_manifest_against_blobs() {
    let Some(pool) = pool().await else { return };
    let (user, _save) = seed(&pool, 2, 2).await;

    let groups = hoard_server::cloud::archive::storage_footprint(&pool, user)
        .await
        .expect("storage_footprint runs")
        .shared_groups;
    // A single save shares nothing with anybody, so the join must run and come
    // back empty rather than error.
    assert!(groups.is_empty());

    cleanup(&pool, user).await;
}

/// Archiving walks the manifest to work out which blobs to freeze, and
/// reactivating walks it again to re-reference them. Both group by sha.
#[tokio::test]
async fn archive_and_reactivate_round_trip_the_refcounts() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 3, 2).await;
    let state = state_for(pool.clone()).await;

    hoard_server::cloud::archive::archive_save(&state, user, &save_id)
        .await
        .expect("archive runs");
    let frozen: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cloud_blobs WHERE user_id = $1 AND purge_after IS NOT NULL",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .expect("frozen");
    assert_eq!(frozen, 2, "every blob of the only save is frozen");

    hoard_server::cloud::archive::reactivate_save(&state, user, &save_id)
        .await
        .expect("reactivate runs");
    let thawed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cloud_blobs WHERE user_id = $1 AND purge_after IS NULL",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .expect("thawed");
    assert_eq!(thawed, 2, "and thawed again on the way back");

    cleanup(&pool, user).await;
}

/// The daily sweep actually drops an abandoned upload: the uncommitted version
/// row and, through the cascade, its manifest, while the version that did
/// commit is left alone.
///
/// Until 2026-09-10 this test only proved the query parsed. It seeded nothing
/// abandoned, so the per-account path never ran, and that is the path that
/// failed in production on every account, every day (`sum()` returns NUMERIC,
/// which does not decode into `i64`). `sweep` also swallows per-account errors
/// into a log line, so its `Ok` proves nothing; hence the checks on the rows.
#[tokio::test]
async fn the_abandoned_sweep_drops_an_abandoned_upload() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 2, 2).await;
    // Version 2 becomes an upload that started a day ago and never committed.
    sqlx::query(
        "UPDATE save_versions SET sha256 = '', created_at = now() - interval '1 day'
          WHERE save_id = $1 AND version_num = 2",
    )
    .bind(&save_id)
    .execute(&pool)
    .await
    .expect("abandon version 2");
    let state = state_for(pool.clone()).await;

    let swept = hoard_server::cloud::abandoned::sweep(&state)
        .await
        .expect("sweep runs");
    assert!(
        swept.versions >= 1,
        "the abandoned version was not swept: {swept:?}"
    );
    assert!(
        swept.manifest_rows >= 2,
        "its manifest was not counted: {swept:?}"
    );

    let left: Vec<(i64,)> = sqlx::query_as(
        "SELECT version_num FROM save_versions WHERE save_id = $1 ORDER BY version_num",
    )
    .bind(&save_id)
    .fetch_all(&pool)
    .await
    .expect("versions left");
    assert_eq!(left, vec![(1,)], "only the committed version survives");

    let manifest: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM manifest_files WHERE save_id = $1 AND version_num = 1",
    )
    .bind(&save_id)
    .fetch_one(&pool)
    .await
    .expect("manifest left");
    assert_eq!(manifest, 2, "the committed version keeps its manifest");

    cleanup(&pool, user).await;
}

/// `record_cloud` diffs a version's manifest against the one before it, which
/// is two manifest reads keyed by sha.
#[tokio::test]
async fn version_insight_diffs_two_manifests() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 2, 2).await;

    let insight = hoard_server::insight::record_cloud(&pool, &save_id, 2)
        .await
        .expect("insight runs");
    // Both versions hold the same shas, so the diff is real but empty of
    // changes. What matters is that it produced one at all.
    assert!(
        insight.is_some(),
        "a manifest of two files yields an insight"
    );

    cleanup(&pool, user).await;
}

/// Interning is the whole point of the manifest tables: a commit stores each
/// distinct (path, sha) in the catalogue once, however many versions mention
/// it, and spends one narrow reference per file per version.
///
/// The old per-version table is gone, so nothing external can catch a commit
/// that writes the wrong shape any more. This is what does: it drives
/// `cas_init` directly and reads back what landed.
#[tokio::test]
async fn a_commit_interns_each_distinct_content_once() {
    let Some(pool) = pool().await else { return };
    let (user, _existing) = seed(&pool, 1, 2).await;
    let state = state_for(pool.clone()).await;

    // Two versions of the same save: the second repeats one file and changes
    // the other. That is the shape interning exists for, so the catalogue must
    // end up with three entries and not four.
    for (version, second_sha) in [(1u8, sha(10)), (2u8, sha(11))] {
        let body = hoard_server::cloud::routes::saves::CasInit {
            lepton_shas: Vec::new(),
            v3_shas: Vec::new(),
            save_id: Uuid::new_v4().to_string(),
            game_slug: "interned-game".into(),
            label: Some("default".into()),
            device_name: None,
            notes: None,
            backup_only: false,
            base_version: if version == 1 { None } else { Some(1) },
            files: vec![
                hoard_server::cloud::routes::saves::CasFileEntry {
                    relative_path: "steady.sav".into(),
                    sha256: sha(9),
                    size_bytes: 100,
                    modified_at: Some(1),
                },
                hoard_server::cloud::routes::saves::CasFileEntry {
                    relative_path: "changing.sav".into(),
                    sha256: second_sha,
                    size_bytes: 200,
                    modified_at: Some(i64::from(version)),
                },
            ],
            patch_from: Vec::new(),
            conditional_put: false,
            initial_version_cap: None,
        };
        let user_ctx = hoard_server::cloud::auth::CloudUser {
            user_id: user,
            email: format!("{user}@test.invalid"),
            role: "authenticated".into(),
            avatar_url: None,
            display_name: None,
        };
        hoard_server::cloud::routes::saves::cas_init(
            axum::extract::State(state.clone()),
            axum::Extension(user_ctx),
            axum::Json(body),
        )
        .await
        .expect("cas_init runs");

        // `cas_init` opens a *pending* version and clears any previous pending
        // one, so two calls in a row replace each other instead of stacking.
        // A real `cas_commit` would settle the first, but it lists the user's
        // blobs in R2 and this state's R2 points nowhere, so the commit is
        // faked here: the version stops being pending and the head advances.
        // What is under test is the shape `cas_init` writes, not the commit.
        sqlx::query(
            "UPDATE save_versions v SET sha256 = 'committed'
               FROM saves s
              WHERE s.id = v.save_id AND s.user_id = $1
                AND s.game_slug = 'interned-game' AND v.sha256 = ''",
        )
        .bind(user)
        .execute(&pool)
        .await
        .expect("settle the pending version");
        sqlx::query(
            "UPDATE saves SET latest_version_num = $2
              WHERE user_id = $1 AND game_slug = 'interned-game'",
        )
        .bind(user)
        .bind(i64::from(version))
        .execute(&pool)
        .await
        .expect("advance the head");
    }

    // Scoped to this save, because the `seed` fixture writes its own rows.
    let (entries, refs): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*)
                   FROM file_entries e JOIN saves s ON s.id = e.save_id
                  WHERE s.user_id = $1 AND s.game_slug = 'interned-game'),
                (SELECT count(*)
                   FROM version_files vf
                   JOIN save_versions v ON v.id = vf.version_id
                   JOIN saves s ON s.id = v.save_id
                  WHERE s.user_id = $1 AND s.game_slug = 'interned-game')",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .expect("counts");

    // Two versions of two files each: four references, because every version
    // still lists everything it holds. But steady.sav carries the same digest
    // in both, so the catalogue spends three entries, not four, and only the
    // catalogue pays for the path and the digest. That gap is the whole saving,
    // and it widens with every version that changes one file out of a thousand.
    assert_eq!(entries, 3, "the catalogue holds each distinct content once");
    assert_eq!(refs, 4, "each version references every file it holds");

    // Every reference resolves, and to content this save actually owns. A
    // reference into another save's catalogue would be a cross-save leak.
    let dangling: i64 = sqlx::query_scalar(
        "SELECT count(*)
           FROM version_files vf
           JOIN save_versions v ON v.id = vf.version_id
           JOIN saves s ON s.id = v.save_id
           LEFT JOIN file_entries e ON e.id = vf.entry_id AND e.save_id = v.save_id
          WHERE s.user_id = $1 AND s.game_slug = 'interned-game'
            AND e.id IS NULL",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .expect("dangling check");
    assert_eq!(
        dangling, 0,
        "every reference points at this save's catalogue"
    );

    cleanup(&pool, user).await;
}

/// A push with more missing blobs than `STREAM_MISSING_ABOVE` is answered as
/// a stream, and the stream has to say exactly what the whole answer said:
/// every missing blob once, in sha order, its own link, and the patch offers.
/// The push that brought this in was a Project Zomboid save of 81,279 files.
#[tokio::test]
async fn a_large_init_streams_the_same_answer() {
    use axum::body::HttpBody as _;

    let Some(pool) = pool().await else { return };
    let mut state = state_for(pool.clone()).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .blob_patch = true;
    let (user, _) = seed(&pool, 1, 1).await;
    sqlx::query(
        "INSERT INTO devices (user_id, device_name, fingerprint, last_seen_at, app_version)
         VALUES ($1, 'pc', 'pc', now(), '1.3.0')",
    )
    .bind(user)
    .execute(&pool)
    .await
    .expect("device");
    let base = sha(0);
    let big = |n: usize| format!("{:064x}", 0x10_000 + n);
    let file = |rel: String, s: String| hoard_server::cloud::routes::saves::CasFileEntry {
        relative_path: rel,
        sha256: s,
        size_bytes: 1024,
        modified_at: None,
    };
    let mut files: Vec<_> = (0..1_500)
        .map(|n| file(format!("map/chunk_{n}.bin"), big(n)))
        .collect();
    // The same bytes under two names, and a file the account already holds.
    files.push(file("map/copy_of_7.bin".into(), big(7)));
    files.push(file("held.bin".into(), base.clone()));
    let from = |s: String, b: &str| hoard_server::cloud::routes::saves::PatchFrom {
        sha256: s,
        base: b.into(),
    };
    let body = hoard_server::cloud::routes::saves::CasInit {
        lepton_shas: Vec::new(),
        v3_shas: Vec::new(),
        save_id: Uuid::new_v4().to_string(),
        game_slug: "big-game".into(),
        label: Some("default".into()),
        device_name: None,
        notes: None,
        backup_only: false,
        base_version: None,
        files,
        patch_from: vec![from(big(3), &base), from(big(4), &sha(99))],
        conditional_put: false,
        initial_version_cap: None,
    };
    let ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };
    let resp = hoard_server::cloud::routes::saves::cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx),
        axum::Json(body),
    )
    .await
    .expect("cas_init runs");
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.body().size_hint().exact(), None, "streamed, no length");
    let bytes = axum::body::to_bytes(resp.into_body(), 64 << 20)
        .await
        .expect("body");
    let json: serde_json::Value = serde_json::from_slice(&bytes).expect("one JSON document");

    assert!(json["save_id"].is_string());
    assert_eq!(json["version_num"], 1);
    assert!(json["quota"].is_object());
    let missing = json["missing"].as_array().expect("missing");
    let shas: Vec<&str> = missing
        .iter()
        .map(|m| m["sha256"].as_str().expect("sha"))
        .collect();
    let mut want: Vec<String> = (0..1_500).map(big).collect();
    want.sort();
    assert_eq!(shas, want, "each new blob once, in sha order, nothing held");
    for m in missing {
        let sha = m["sha256"].as_str().unwrap();
        let url = m["upload"]["url"].as_str().expect("url");
        assert!(url.contains(sha) && !url.contains(".zp"), "{url}");
        assert_eq!(m["upload"]["method"], "PUT");
        assert_eq!(m["size_bytes"], 1024);
        assert!(m["r2_key"].as_str().unwrap().ends_with(sha));
    }
    let by_sha = |s: String| missing.iter().find(|m| m["sha256"] == s.as_str()).unwrap();
    let patched = by_sha(big(3));
    assert_eq!(patched["patch"]["base"], base.as_str());
    let link = patched["patch"]["upload"]["url"].as_str().unwrap();
    assert!(link.contains(&format!("{}.zp.{base}", big(3))), "{link}");
    assert!(
        by_sha(big(4)).get("patch").is_none(),
        "no row for that base"
    );
    assert_eq!(
        missing.iter().filter(|m| m.get("patch").is_some()).count(),
        1
    );
    cleanup(&pool, user).await;
}

/// An old build only holds the account back while somebody still uses it: seen
/// six days ago it counts, eight days ago it does not.
#[tokio::test]
async fn an_old_device_stops_holding_codecs_back_after_a_week() {
    let Some(pool) = pool().await else { return };
    let mut state = state_for(pool.clone()).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .blob_patch = true;
    let (user, _) = seed(&pool, 1, 1).await;
    for (name, version, days) in [("new", "2.0.0", 0), ("old", "1.2.1", 6)] {
        sqlx::query(
            "INSERT INTO devices (user_id, device_name, fingerprint, last_seen_at, app_version, codecs)
             VALUES ($1, $2, $2, now() - make_interval(days => $3), $4,
                     CASE WHEN $2 = 'new' THEN ARRAY['zstd', 'zstd-patch'] END)",
        )
        .bind(user)
        .bind(name)
        .bind(days)
        .bind(version)
        .execute(&pool)
        .await
        .expect("device");
    }
    let ok = || hoard_server::cloud::patches::account_ok(&state, user);
    assert!(
        !ok().await.expect("codecs"),
        "the old build is still in use"
    );

    sqlx::query(
        "UPDATE devices SET last_seen_at = now() - interval '8 days'
          WHERE user_id = $1 AND device_name = 'old'",
    )
    .bind(user)
    .execute(&pool)
    .await
    .expect("age");
    assert!(ok().await.expect("codecs"), "nobody has used it for a week");
    cleanup(&pool, user).await;
}

/// Where a compressed blob's bytes come from is a routing decision, and it is
/// the client that decides it: one that can decode zstd is sent straight to
/// storage, one that cannot keeps the server's decompressing proxy.
///
/// Getting this backwards is expensive rather than merely wrong. 36 GB of
/// logical content sits behind that proxy today and crosses Fly on every
/// restore, which is the bill this routing exists to stop paying. And the
/// default has to stay on the proxy: every client built before the `zstd`
/// parameter existed omits it, and handing one of those a compressed body would
/// write zstd bytes into somebody's save file.
/// A missing blob the client could patch gets a link per encoding, each at
/// its own key and never the whole blob's, for a base the account holds whole.
#[tokio::test]
async fn the_init_offers_patch_links_only_for_a_base_held_whole() {
    let Some(pool) = pool().await else { return };
    let mut state = state_for(pool.clone()).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .blob_patch = true;
    let (user, _) = seed(&pool, 1, 1).await;
    sqlx::query(
        "INSERT INTO devices (user_id, device_name, fingerprint, last_seen_at, app_version)
         VALUES ($1, 'pc', 'pc', now(), '1.3.0')",
    )
    .bind(user)
    .execute(&pool)
    .await
    .expect("device");
    let base = sha(0);
    let file = |rel: &str, s: String| hoard_server::cloud::routes::saves::CasFileEntry {
        relative_path: rel.into(),
        sha256: s,
        size_bytes: 3 << 20,
        modified_at: None,
    };
    let from = |s: String, b: &str| hoard_server::cloud::routes::saves::PatchFrom {
        sha256: s,
        base: b.into(),
    };
    let body = hoard_server::cloud::routes::saves::CasInit {
        lepton_shas: Vec::new(),
        v3_shas: Vec::new(),
        save_id: Uuid::new_v4().to_string(),
        game_slug: "patch-game".into(),
        label: Some("default".into()),
        device_name: None,
        notes: None,
        backup_only: false,
        base_version: None,
        files: vec![file("a.sav", sha(40)), file("b.sav", sha(41))],
        patch_from: vec![from(sha(40), &base), from(sha(41), &sha(99))],
        conditional_put: false,
        initial_version_cap: None,
    };
    let ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };
    let resp = hoard_server::cloud::routes::saves::cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx),
        axum::Json(body),
    )
    .await
    .expect("cas_init runs");
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    let missing = json["missing"].as_array().expect("missing");
    let by_sha = |s: String| {
        missing
            .iter()
            .find(|m| m["sha256"] == s.as_str())
            .expect("listed")
            .clone()
    };
    let a = by_sha(sha(40));
    assert_eq!(a["patch"]["base"], base.as_str());
    let plain = a["patch"]["upload"]["url"].as_str().unwrap();
    let inflated = a["patch"]["inflated_upload"]["url"].as_str().unwrap();
    assert!(plain.contains(&format!("{}.zp.{base}", sha(40))), "{plain}");
    assert!(
        inflated.contains(&format!("{}.zpi.{base}", sha(40))),
        "{inflated}"
    );
    assert!(!a["upload"]["url"].as_str().unwrap().contains(".zp"));
    assert!(
        by_sha(sha(41)).get("patch").is_none(),
        "no row for that base"
    );
    cleanup(&pool, user).await;
}

#[tokio::test]
async fn a_compressed_blob_goes_direct_only_when_the_client_can_decode_it() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 1, 1).await;
    let state = state_for(pool.clone()).await;

    // What the compression sweep leaves behind: the object now holds zstd.
    sqlx::query("UPDATE cloud_blobs SET encoding = 'zstd', stored_bytes = 400 WHERE user_id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .expect("mark the blob compressed");

    let user_ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };

    let old = manifest_files(&state, &user_ctx, &save_id, false).await;
    let url = old[0]["download"]["url"].as_str().expect("a url");
    assert!(
        url.contains("/v1/cloud/blob/"),
        "a client that cannot decode zstd must keep the proxy, got {url}"
    );
    assert!(
        old[0].get("encoding").is_none() || old[0]["encoding"].is_null(),
        "the proxy serves raw bytes, so there is no encoding to declare"
    );

    let new = manifest_files(&state, &user_ctx, &save_id, true).await;
    let url = new[0]["download"]["url"].as_str().expect("a url");
    assert!(
        !url.contains("/v1/cloud/blob/"),
        "a client that can decode zstd must be sent straight to storage, got {url}"
    );
    assert_eq!(
        new[0]["encoding"].as_str(),
        Some("zstd"),
        "and it has to be told what it is about to receive, or it writes zstd to disk"
    );

    // The raw size is what the client writes, verifies and caps against, so it
    // must keep describing the content and never the transfer.
    assert_eq!(
        new[0]["size_bytes"].as_i64(),
        Some(1000),
        "size_bytes stays the raw size even when 400 bytes travel"
    );

    cleanup(&pool, user).await;
}

/// Deleting one version by hand reads its shas off the manifest to release
/// them. The manifest has served them as bytea since 0054, and reading one into
/// a `String` turned every manual delete into a 500 from 2026-09-06 to
/// 2026-09-15.
#[tokio::test]
async fn deleting_a_version_releases_its_blobs() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 2, 2).await;
    let state = state_for(pool.clone()).await;
    let user_ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };

    let resp = hoard_server::cloud::routes::saves::delete_version(
        axum::extract::State(state.clone()),
        axum::Extension(user_ctx),
        axum::extract::Path((save_id.clone(), 1i64)),
    )
    .await
    .expect("delete_version runs");
    assert_eq!(resp.status(), axum::http::StatusCode::NO_CONTENT);

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM save_versions WHERE save_id = $1")
        .bind(&save_id)
        .fetch_one(&pool)
        .await
        .expect("versions left");
    assert_eq!(left, 1, "only version 2 is left");

    // Both versions point at the same two blobs, so each goes from 2 to 1.
    let refs: Vec<i64> = sqlx::query_scalar(
        "SELECT refcount::bigint FROM cloud_blobs WHERE user_id = $1 ORDER BY sha256",
    )
    .bind(user)
    .fetch_all(&pool)
    .await
    .expect("refcounts");
    assert_eq!(refs, vec![1, 1], "one reference released per blob");

    cleanup(&pool, user).await;
}

/// The repeat-download brake needs how long ago the last download was, and
/// `extract(epoch ...)` has returned numeric since Postgres 14. Decoded into an
/// `f64` it failed, the brake fails open, and so it served every download
/// without ever pacing one.
#[tokio::test]
async fn the_repeat_download_brake_can_fire() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 1, 1).await;
    let state = state_for(pool.clone()).await;
    for _ in 0..8 {
        sqlx::query(
            "INSERT INTO sync_log (user_id, save_id, version_num, kind) VALUES ($1, $2, 1, 'download')",
        )
        .bind(user)
        .bind(&save_id)
        .execute(&pool)
        .await
        .expect("download row");
    }

    let pace = hoard_server::cloud::loopguard::download_brake(&state, user, &save_id, 1).await;
    assert!(
        pace.is_some(),
        "8 downloads of one version inside a day have to be paced"
    );

    cleanup(&pool, user).await;
}

/// A save on `cloud.blocked_saves` is refused at `cas_init` before anything is
/// written or minted, with the code the shipped clients settle quietly on, and
/// the same save pushing a folder of save size goes through untouched.
#[tokio::test]
async fn a_blocked_install_is_refused_before_anything_is_minted() {
    use axum::response::IntoResponse;
    use hoard_server::cloud::errors::CloudError;
    use hoard_server::cloud::routes::saves::{cas_init, CasFileEntry, CasInit};

    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 0, 0).await;
    let mut state = state_for(pool.clone()).await;
    state
        .config
        .cloud
        .as_mut()
        .expect("cloud section")
        .blocked_saves = format!("{}, {save_id}", Uuid::new_v4());

    let push = |n: u32| CasInit {
        lepton_shas: Vec::new(),
        v3_shas: Vec::new(),
        save_id: save_id.clone(),
        game_slug: "test-game".into(),
        label: Some("default".into()),
        device_name: None,
        notes: None,
        backup_only: false,
        base_version: None,
        files: (0..n)
            .map(|i| CasFileEntry {
                relative_path: format!("Data/{i}.xml"),
                sha256: format!("{:064x}", u64::from(i) + 1),
                size_bytes: 10,
                modified_at: None,
            })
            .collect(),
        patch_from: Vec::new(),
        conditional_put: false,
        initial_version_cap: None,
    };
    let ctx = || hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };
    let pending = || async {
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM save_versions WHERE save_id = $1")
            .bind(&save_id)
            .fetch_one(&pool)
            .await
            .expect("count versions");
        n
    };

    let refused = cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx()),
        axum::Json(push(1_000)),
    )
    .await
    .expect_err("an install on the list is refused");
    assert!(
        matches!(
            refused,
            CloudError::ForbiddenCode {
                code: "save_archived",
                ..
            }
        ),
        "the refusal clients settle quietly on: {refused:?}"
    );
    assert_eq!(
        refused.into_response().status(),
        axum::http::StatusCode::FORBIDDEN
    );
    assert_eq!(
        pending().await,
        0,
        "nothing was written for the refused push"
    );

    cas_init(
        axum::extract::State(state.clone()),
        axum::Extension(ctx()),
        axum::Json(push(3)),
    )
    .await
    .expect("a folder of save size on the same save goes through");
    assert_eq!(pending().await, 1, "and opens its pending version");

    cleanup(&pool, user).await;
}

// `/v1/me` runs on every app start and refresh. For a profile that already
// holds what the token says, it must not write the row at all; `xmin` moves on
// any write, a no-op update included.
#[tokio::test]
async fn me_writes_the_profile_only_when_it_changes() {
    let Some(pool) = pool().await else { return };
    let state = state_for(pool.clone()).await;
    let (user, _) = seed(&pool, 1, 0).await;
    let call = |avatar: Option<&str>| {
        let state = state.clone();
        let avatar = avatar.map(str::to_string);
        async move {
            hoard_server::cloud::routes::me::get_me(
                axum::extract::State(state),
                axum::Extension(hoard_server::cloud::auth::CloudUser {
                    user_id: user,
                    email: format!("{user}@test.invalid"),
                    role: "authenticated".into(),
                    avatar_url: avatar,
                    display_name: None,
                }),
                None,
                axum::http::HeaderMap::new(),
            )
            .await
            .expect("get_me runs")
        }
    };
    let xmin = || async {
        sqlx::query_scalar::<_, String>("SELECT xmin::text FROM profiles WHERE user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .expect("profile row")
    };

    let _ = call(None).await;
    let settled = xmin().await;
    let _ = call(None).await;
    assert_eq!(settled, xmin().await, "an unchanged profile was rewritten");

    let me = call(Some("https://example.invalid/a.png")).await;
    assert_ne!(settled, xmin().await, "a new avatar was not written");
    assert_eq!(
        me.0.avatar_url.as_deref(),
        Some("https://example.invalid/a.png")
    );

    // A token without the avatar keeps the one on the row, as before.
    let kept = xmin().await;
    let me = call(None).await;
    assert_eq!(kept, xmin().await);
    assert_eq!(
        me.0.avatar_url.as_deref(),
        Some("https://example.invalid/a.png")
    );

    cleanup(&pool, user).await;
}

/// `POST` on the manifest: what is charged is what was asked for. Before it
/// existed, a machine missing one file of a big save was charged for all of it,
/// and a game saving every minute ran the window dry.
#[tokio::test]
async fn picking_from_a_manifest_charges_only_what_it_links() {
    let Some(pool) = pool().await else { return };
    let (user, save_id) = seed(&pool, 1, 3).await;
    let state = state_for(pool.clone()).await;
    let user_ctx = hoard_server::cloud::auth::CloudUser {
        user_id: user,
        email: format!("{user}@test.invalid"),
        role: "authenticated".into(),
        avatar_url: None,
        display_name: None,
    };
    let charged = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT coalesce(sum(bytes_used), 0)::bigint FROM bandwidth_usage WHERE user_id = $1),
                    (SELECT coalesce(sum(bytes), 0)::bigint FROM sync_log
                      WHERE user_id = $1 AND kind = 'download')",
        )
        .bind(user)
        .fetch_one(&pool)
        .await
        .expect("the charge")
    };
    let pick = |want: Vec<String>| {
        let (state, user_ctx, save_id) = (state.clone(), user_ctx.clone(), save_id.clone());
        async move {
            let resp = hoard_server::cloud::routes::saves::pick_from_manifest(
                axum::extract::State(state),
                axum::Extension(user_ctx),
                axum::extract::Path((save_id, 1i64)),
                axum::http::HeaderMap::new(),
                axum::extract::Query(hoard_server::cloud::routes::saves::ManifestQuery {
                    encodings: None,
                    presign: false,
                    zstd: true,
                    patch: false,
                }),
                axum::Json(hoard_server::cloud::routes::saves::ManifestPickIn { want }),
            )
            .await
            .expect("pick runs");
            assert_eq!(resp.status(), 200);
            let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
                .await
                .expect("body");
            let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            json["files"].as_array().expect("files").clone()
        }
    };

    let all: Vec<(String, i64)> = sqlx::query_as(
        "SELECT encode(sha256, 'hex'), size_bytes FROM manifest_files
          WHERE save_id = $1 AND version_num = 1 ORDER BY relative_path",
    )
    .bind(&save_id)
    .fetch_all(&pool)
    .await
    .expect("the version");
    assert_eq!(all.len(), 3);

    // Nothing missing: no links and no charge, but the restore is on the log.
    assert!(pick(Vec::new()).await.is_empty());
    assert_eq!(charged().await, (0, 0));
    let (rows,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM sync_log WHERE user_id = $1 AND kind = 'download'")
            .bind(user)
            .fetch_one(&pool)
            .await
            .expect("the log");
    assert_eq!(rows, 1, "the brake on a looping restore counts these");

    // One of the three, and one that isn't in this version.
    let (sha_wanted, size) = all[1].clone();
    let files = pick(vec![sha_wanted.clone(), sha(250)]).await;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["sha256"], sha_wanted.as_str());
    assert!(files[0]["download"]["url"].is_string());
    assert_eq!(charged().await, (size, size));

    // The old request still charges the whole version.
    assert_eq!(
        manifest_files(&state, &user_ctx, &save_id, true)
            .await
            .len(),
        3
    );
    let whole: i64 = all.iter().map(|(_, z)| z).sum();
    assert_eq!(charged().await, (size + whole, size + whole));
    cleanup(&pool, user).await;
}
