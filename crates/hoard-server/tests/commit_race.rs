//! Two devices uploading the same save at once, against a real Postgres and a
//! bucket this file serves.
//!
//! `cas_init` replaces a pending version with its own under the same number, and
//! `cas_commit` spends most of its time asking the bucket before it opens a
//! transaction. Three production versions were closed in that gap with one
//! device's files and the other's blob references. Skipped unless
//! `HOARD_PG_TEST_URL` is set, like `blob_accounting`.

#![cfg(feature = "cloud")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Extension, Path, State};
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use hoard_server::cloud::auth::CloudUser;
use hoard_server::cloud::integrity;
use hoard_server::cloud::r2;
use hoard_server::cloud::routes::saves;
use hoard_server::cloud::state::CloudState;
use sqlx::PgPool;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use uuid::Uuid;

/// An S3 endpoint with just enough to probe and delete. The first request for
/// `hold` reads its answer, then keeps it until `go`.
#[derive(Clone, Default)]
struct Bucket {
    objects: Arc<Mutex<HashMap<String, usize>>>,
    hold: Arc<Mutex<Option<String>>>,
    reached: Arc<Notify>,
    go: Arc<Notify>,
}

async fn serve(State(b): State<Bucket>, method: Method, uri: Uri) -> Response {
    let key = uri
        .path()
        .trim_start_matches('/')
        .split_once('/')
        .map(|(_, k)| k.to_string())
        .unwrap_or_default();
    match method {
        Method::DELETE => {
            b.objects.lock().unwrap().remove(&key);
            StatusCode::NO_CONTENT.into_response()
        }
        _ => {
            let size = b.objects.lock().unwrap().get(&key).copied();
            let held = {
                let mut hold = b.hold.lock().unwrap();
                let hit = hold.as_deref() == Some(key.as_str());
                if hit {
                    *hold = None;
                }
                hit
            };
            if held {
                b.reached.notify_one();
                b.go.notified().await;
            }
            match size {
                Some(n) => (StatusCode::OK, vec![0u8; n]).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
    }
}

async fn pool() -> Option<PgPool> {
    let url = std::env::var("HOARD_PG_TEST_URL").ok()?;
    let pool = hoard_server::cloud::db::connect(&url, 8)
        .await
        .expect("connect");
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
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS auth",
        "CREATE TABLE IF NOT EXISTS auth.users (id UUID PRIMARY KEY)",
        "CREATE OR REPLACE FUNCTION auth.uid() RETURNS UUID LANGUAGE sql STABLE AS $$ SELECT NULL::uuid $$",
    ] {
        sqlx::query(sql).execute(&pool).await.expect("bootstrap");
    }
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

struct Rig {
    state: CloudState,
    bucket: Bucket,
    user: CloudUser,
    save: String,
}

async fn rig() -> Option<Rig> {
    let pool = pool().await?;
    let bucket = Bucket::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().fallback(serve).with_state(bucket.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let base = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    ))
    .unwrap();
    let dir = std::env::temp_dir().join(format!("hoard-race-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(
        &path,
        base.replace(
            r#"endpoint = """#,
            &format!(r#"endpoint = "http://{addr}""#),
        )
        .replace(
            r#"supabase_jwks_url = """#,
            r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
        )
        .replace(r#"access_key_id = """#, r#"access_key_id = "test""#)
        .replace(r#"secret_access_key = """#, r#"secret_access_key = "test""#),
    )
    .unwrap();
    let config = hoard_server::config::Config::load(&path).expect("config");
    let store = r2::R2Store::from_config(&config.cloud.as_ref().unwrap().r2)
        .await
        .expect("r2");
    let state = CloudState::for_test(pool.clone(), config, Arc::new(store));

    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO auth.users (id) VALUES ($1)")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO profiles (user_id, email, plan, storage_bytes) VALUES ($1, $2, 'free', 0)",
    )
    .bind(id)
    .bind(format!("{id}@test.invalid"))
    .execute(&pool)
    .await
    .unwrap();
    Some(Rig {
        state,
        bucket,
        user: CloudUser {
            user_id: id,
            email: format!("{id}@test.invalid"),
            role: "authenticated".into(),
            avatar_url: None,
            display_name: None,
        },
        save: Uuid::new_v4().to_string(),
    })
}

fn sha(seed: u16) -> String {
    format!("{seed:04x}{}", "b".repeat(60))
}

/// Status, and the body's `code`, `head_version` and `upload_id`.
#[derive(Debug, PartialEq)]
struct Answer {
    status: StatusCode,
    code: Option<String>,
    head: Option<i64>,
    upload_id: Option<i64>,
}

impl Answer {
    async fn read<E: IntoResponse>(r: Result<Response, E>) -> Self {
        let r = r.unwrap_or_else(|e| e.into_response());
        let status = r.status();
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        Self {
            status,
            code: v["code"].as_str().map(str::to_string),
            head: v["head_version"].as_i64(),
            upload_id: v["upload_id"].as_i64(),
        }
    }

    fn ok(&self) -> bool {
        self.status == StatusCode::OK
    }

    fn refused(&self, code: &str) -> bool {
        self.status == StatusCode::CONFLICT && self.code.as_deref() == Some(code)
    }
}

impl Rig {
    fn key(&self, seed: u16) -> String {
        r2::key_for_blob(self.user.user_id, &sha(seed))
    }

    /// Declare a version on top of `base`. The last digit of a seed is its slot.
    async fn init(&self, base: i64, seeds: &[u16]) -> Answer {
        let files: Vec<_> = seeds.iter().map(|s| (*s, 100)).collect();
        self.init_sized(base, &files).await
    }

    async fn init_sized(&self, base: i64, files: &[(u16, i64)]) -> Answer {
        let files: Vec<_> = files
            .iter()
            .map(|(s, size)| {
                serde_json::json!({
                    "relative_path": format!("slot{}.sav", s % 10),
                    "sha256": sha(*s),
                    "size_bytes": size,
                    "modified_at": 0,
                })
            })
            .collect();
        let body = serde_json::from_value(serde_json::json!({
            "save_id": self.save,
            "game_slug": "race",
            "label": "main",
            "base_version": base,
            "files": files,
            "conditional_put": true,
        }))
        .expect("init body");
        Answer::read(
            saves::cas_init(
                State(self.state.clone()),
                Extension(self.user.clone()),
                Json(body),
            )
            .await,
        )
        .await
    }

    fn upload(&self, seeds: &[u16]) {
        let mut objects = self.bucket.objects.lock().unwrap();
        for s in seeds {
            objects.insert(self.key(*s), 100);
        }
    }

    async fn commit(&self, version: i64, upload_id: Option<i64>) -> Answer {
        let body = upload_id.map(|id| {
            Json(serde_json::from_value(serde_json::json!({ "upload_id": id })).unwrap())
        });
        Answer::read(
            saves::cas_commit(
                State(self.state.clone()),
                Extension(self.user.clone()),
                Path((self.save.clone(), version)),
                body,
            )
            .await,
        )
        .await
    }

    /// Commit `version` in the background, stopped while the bucket answers for
    /// `seed`.
    async fn commit_held_at(self: &Arc<Self>, seed: u16, version: i64) -> JoinHandle<Answer> {
        *self.bucket.hold.lock().unwrap() = Some(self.key(seed));
        let rig = self.clone();
        let task = tokio::spawn(async move { rig.commit(version, None).await });
        tokio::time::timeout(Duration::from_secs(10), self.bucket.reached.notified())
            .await
            .expect("the commit never asked for the blob");
        // The other probes of that commit go in parallel; let them finish.
        tokio::time::sleep(Duration::from_millis(200)).await;
        task
    }

    /// The seeds a version lists. Every one has to have its row and its bytes.
    async fn files(&self, version: i64) -> Vec<u16> {
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "SELECT encode(m.sha256, 'hex'),
                    EXISTS (SELECT 1 FROM cloud_blobs b
                             WHERE b.user_id = $3 AND b.sha256 = m.sha256 AND b.refcount > 0)
               FROM manifest_files m WHERE m.save_id = $1 AND m.version_num = $2
              ORDER BY 1",
        )
        .bind(&self.save)
        .bind(version)
        .bind(self.user.user_id)
        .fetch_all(&self.state.pool)
        .await
        .unwrap();
        let objects = self.bucket.objects.lock().unwrap();
        rows.into_iter()
            .map(|(s, row)| {
                assert!(row, "v{version}: no row for {s}");
                let key = r2::key_for_blob(self.user.user_id, &s);
                assert!(objects.contains_key(&key), "v{version}: no bytes for {s}");
                u16::from_str_radix(&s[..4], 16).unwrap()
            })
            .collect()
    }

    async fn declared_size(&self, version: i64, seed: u16) -> i64 {
        sqlx::query_scalar(
            "SELECT size_bytes FROM manifest_files
              WHERE save_id = $1 AND version_num = $2 AND encode(sha256, 'hex') = $3",
        )
        .bind(&self.save)
        .bind(version)
        .bind(sha(seed))
        .fetch_one(&self.state.pool)
        .await
        .unwrap()
    }

    async fn assert_clean(&self) {
        let report = integrity::audit(&self.state.pool, Some(&[self.user.user_id]))
            .await
            .unwrap();
        assert!(report.is_clean(), "{report:?}");
    }

    /// Version 1, the one both devices start from.
    async fn seed_first_version(&self) {
        assert!(self.init(0, &[1, 2]).await.ok());
        self.upload(&[1, 2]);
        assert!(self.commit(1, None).await.ok());
        self.assert_clean().await;
    }
}

/// B starts uploading while the bucket is still answering A's commit. Neither
/// client sends an `upload_id`: this half has to hold for the apps already out.
#[tokio::test]
async fn an_init_during_a_commit_does_not_mix_two_uploads() {
    let Some(rig) = rig().await.map(Arc::new) else {
        return;
    };
    rig.seed_first_version().await;

    assert!(rig.init(1, &[11, 2]).await.ok());
    rig.upload(&[11]);
    let a = rig.commit_held_at(11, 2).await;
    assert!(rig.init(1, &[21, 2]).await.ok());
    rig.bucket.go.notify_one();
    let a = a.await.unwrap();
    assert!(a.refused("upload_replaced"), "{a:?}");
    rig.assert_clean().await;

    rig.upload(&[21]);
    assert!(rig.commit(2, None).await.ok());
    assert_eq!(rig.files(2).await, [2, 21]);
    rig.assert_clean().await;

    // A comes back and finds out it is behind.
    let again = rig.init(1, &[11, 2]).await;
    assert!(again.refused("non_fast_forward"), "{again:?}");
    assert_eq!(again.head, Some(2));
}

/// Both bring the same new file. B's init clears the copy the old attempt left
/// at that key, which is the one A's commit has just seen there.
#[tokio::test]
async fn a_commit_does_not_keep_bytes_an_init_took() {
    let Some(rig) = rig().await.map(Arc::new) else {
        return;
    };
    rig.seed_first_version().await;

    assert!(rig.init(1, &[11, 32]).await.ok());
    rig.upload(&[11, 32]);
    let a = rig.commit_held_at(11, 2).await;
    assert!(rig.init(1, &[21, 32]).await.ok());
    rig.bucket.go.notify_one();
    assert!(!a.await.unwrap().ok());

    // B never finishes. The next upload with that file has to be asked for it.
    assert!(rig.init(1, &[1, 32]).await.ok());
    let early = rig.commit(2, None).await;
    assert_eq!(early.status, StatusCode::BAD_REQUEST, "{early:?}");
    rig.upload(&[32]);
    assert!(rig.commit(2, None).await.ok());
    assert_eq!(rig.files(2).await, [1, 32]);
    rig.assert_clean().await;
}

/// The two don't overlap: B has replaced A and uploaded everything by the time
/// A commits, so the version is whole and nothing looks wrong but the owner.
#[tokio::test]
async fn a_replaced_upload_is_not_told_it_landed() {
    let Some(rig) = rig().await else {
        return;
    };
    rig.seed_first_version().await;

    let a = rig.init(1, &[11, 2]).await.upload_id;
    rig.upload(&[11]);
    let b = rig.init(1, &[21, 2]).await.upload_id;
    rig.upload(&[21]);
    assert!(a.is_some() && b.is_some() && a != b);

    let early = rig.commit(2, a).await;
    assert!(early.refused("upload_replaced"), "{early:?}");
    assert!(rig.commit(2, b).await.ok());
    assert_eq!(rig.files(2).await, [2, 21]);

    // Once B is in, A is an ordinary device that fell behind.
    let late = rig.commit(2, a).await;
    assert!(late.refused("non_fast_forward"), "{late:?}");
    assert_eq!(late.head, Some(2));
    // And B asking twice (a lost answer) still gets its yes.
    assert!(rig.commit(2, b).await.ok());
    rig.assert_clean().await;
}

/// 1.3.1 declared the size Windows still had for a file the game held open. The
/// app that replaced it declares the real one, and has to be believed.
#[tokio::test]
async fn a_wrong_size_does_not_outlive_the_upload_that_declared_it() {
    let Some(rig) = rig().await else {
        return;
    };
    rig.seed_first_version().await;

    assert!(rig.init_sized(1, &[(1, 100), (12, 60)]).await.ok());
    rig.upload(&[12]);
    let stale = rig.commit(2, None).await;
    assert_eq!(stale.status, StatusCode::BAD_REQUEST, "{stale:?}");

    assert!(rig.init_sized(1, &[(1, 100), (12, 100)]).await.ok());
    rig.upload(&[12]);
    let fixed = rig.commit(2, None).await;
    assert!(fixed.ok(), "{fixed:?}");
    assert_eq!(rig.declared_size(2, 12).await, 100);
    rig.assert_clean().await;
}

/// The other way round: an app still getting it wrong can't rewrite the size of a
/// file some finished version already holds.
#[tokio::test]
async fn a_finished_version_keeps_the_sizes_it_was_closed_with() {
    let Some(rig) = rig().await else {
        return;
    };
    rig.seed_first_version().await;

    assert!(rig.init_sized(1, &[(1, 60), (12, 100)]).await.ok());
    assert_eq!(rig.declared_size(1, 1).await, 100);
    rig.upload(&[12]);
    assert!(rig.commit(2, None).await.ok());
    assert_eq!(rig.declared_size(1, 1).await, 100);
    assert_eq!(rig.declared_size(2, 1).await, 100);
    rig.assert_clean().await;
}

/// Nobody held back. Init takes the save row and then the version; a commit that
/// took them the other way round would deadlock against it, which answers 500.
/// Each device retries the way the agent does, waiting longer every time:
/// without the wait they keep taking the version from each other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_devices_racing_both_land_whole() {
    const UPLOADS: u16 = 15;
    let Some(rig) = rig().await.map(Arc::new) else {
        return;
    };
    rig.seed_first_version().await;

    let device = |tens: u16| {
        let rig = rig.clone();
        tokio::spawn(async move {
            let (mut base, mut refused, mut landed) = (1, 0u32, Vec::new());
            while landed.len() < usize::from(UPLOADS) {
                let mine = [(landed.len() as u16 + 1) * 100 + tens, 2];
                let init = rig.init(base, &mine).await;
                if let Some(head) = init.head {
                    base = head;
                    continue;
                }
                assert!(init.ok(), "{init:?}");
                rig.upload(&mine);
                let commit = rig.commit(base + 1, init.upload_id).await;
                if commit.ok() {
                    base += 1;
                    refused = 0;
                    landed.push((base, mine));
                } else {
                    assert_eq!(commit.status, StatusCode::CONFLICT, "{commit:?}");
                    refused += 1;
                    tokio::time::sleep(Duration::from_millis(5 << refused.min(6))).await;
                }
            }
            landed
        })
    };
    let both = async { tokio::join!(device(10), device(20)) };
    let (a, b) = tokio::time::timeout(Duration::from_secs(60), both)
        .await
        .expect("the two devices never let each other finish");
    for (version, mut mine) in a.unwrap().into_iter().chain(b.unwrap()) {
        mine.sort_unstable();
        assert_eq!(rig.files(version).await, mine);
    }
    rig.assert_clean().await;
}
