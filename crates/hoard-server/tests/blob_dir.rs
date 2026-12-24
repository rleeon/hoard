//! The Storage Box's side of the blob links, driven the way the app drives an
//! R2 link: PUT with `Content-Length` and the link's headers, a 412 read as
//! "already stored", a plain GET. No Postgres needed. The fallback to R2 runs
//! only when `HOARD_S3_TEST_ENDPOINT` names a bucket (the MinIO recipe in
//! `tests/blob_accounting.rs`).

#![cfg(feature = "cloud")]

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::routing::get;
use axum::Router;
use hoard_server::cloud::blob_dir::{self, BlobDir};
use hoard_server::cloud::r2::{self, PresignedUrl, R2Store};
use hoard_server::cloud::routes::blob_dir as routes;
use hoard_server::cloud::state::CloudState;
use hoard_server::cloud::storage::Storage;
use tower::ServiceExt;
use uuid::Uuid;

struct Rig {
    state: CloudState,
    app: Router,
    root: tempfile::TempDir,
}

async fn rig(s3: bool) -> Rig {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let (endpoint, key, secret, bucket) = if s3 {
        (
            std::env::var("HOARD_S3_TEST_ENDPOINT").unwrap(),
            std::env::var("HOARD_S3_TEST_KEY_ID").unwrap_or_default(),
            std::env::var("HOARD_S3_TEST_SECRET").unwrap_or_default(),
            std::env::var("HOARD_S3_TEST_BUCKET").unwrap_or_else(|_| "hoard-test".into()),
        )
    } else {
        (
            "http://127.0.0.1:9".into(),
            "test".into(),
            "test".into(),
            "hoard-test".into(),
        )
    };
    let cfg_dir = tempfile::tempdir().unwrap();
    let path = cfg_dir.path().join("config.toml");
    std::fs::write(
        &path,
        base.replace(r#"endpoint = """#, &format!(r#"endpoint = "{endpoint}""#))
            .replace(
                r#"bucket = "hoard-snapshots-prod""#,
                &format!(r#"bucket = "{bucket}""#),
            )
            .replace(r#"region = "auto""#, r#"region = "us-east-1""#)
            .replace(
                r#"supabase_jwks_url = """#,
                r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
            )
            .replace(
                r#"access_key_id = """#,
                &format!(r#"access_key_id = "{key}""#),
            )
            .replace(
                r#"secret_access_key = """#,
                &format!(r#"secret_access_key = "{secret}""#),
            ),
    )
    .unwrap();
    let config = hoard_server::config::Config::load(&path).expect("load config");
    let r2 = Arc::new(
        R2Store::from_config(&config.cloud.as_ref().unwrap().r2)
            .await
            .expect("r2 client"),
    );
    // Never connects: these routes do not touch the database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://nobody@127.0.0.1:9/none")
        .unwrap();

    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(blob_dir::MARKER), b"").unwrap();
    let dir = BlobDir::open(
        root.path(),
        "https://box.test",
        "signing-secret",
        Duration::from_secs(3600),
    )
    .unwrap();
    let mut state = CloudState::for_test(pool, config, r2.clone());
    state.storage = Arc::new(Storage::with_dir(r2, dir));
    let app = Router::new()
        .route("/v1/cloud/obj/{token}", get(routes::get).put(routes::put))
        .with_state(state.clone());
    Rig { state, app, root }
}

/// What `hoard-agent`'s `send_put` sends.
fn put_req(link: &PresignedUrl, body: &[u8], declared: Option<usize>) -> Request<Body> {
    let path = link.url.strip_prefix("https://box.test").unwrap();
    let mut req = Request::put(path);
    if let Some(len) = declared {
        req = req.header(header::CONTENT_LENGTH, len);
    }
    for (name, value) in &link.headers {
        req = req.header(name.as_str(), value.as_str());
    }
    req.body(Body::from(body.to_vec())).unwrap()
}

fn get_req(link: &PresignedUrl) -> Request<Body> {
    let path = link.url.strip_prefix("https://box.test").unwrap();
    Request::get(path).body(Body::empty()).unwrap()
}

async fn body_of(resp: axum::response::Response) -> Vec<u8> {
    axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

fn blob_key() -> String {
    let sha = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(
        Uuid::new_v4().as_bytes(),
    ));
    r2::key_for_blob(Uuid::new_v4(), &sha)
}

#[tokio::test]
async fn an_upload_lands_once_and_downloads_whole() {
    let rig = rig(false).await;
    let key = blob_key();
    let storage = &rig.state.storage;

    let link = storage.presign_put(&key, None, true).await.unwrap();
    assert!(link.url.starts_with("https://box.test/v1/cloud/obj/"));
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&link, b"save bytes", Some(10)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(storage.head(&key).await.unwrap(), Some(10));
    assert_eq!(
        std::fs::read(rig.root.path().join(&key)).unwrap(),
        b"save bytes"
    );

    // The same link again: what the app reads as "already stored", and the
    // bytes that were committed stay.
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&link, b"five gigabytes, honestly", Some(24)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PRECONDITION_FAILED);
    assert_eq!(storage.head(&key).await.unwrap(), Some(10));

    let down = storage.presign_get(&key, None).await.unwrap();
    let resp = rig.app.clone().oneshot(get_req(&down)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()[header::CONTENT_LENGTH], "10");
    assert_eq!(body_of(resp).await, b"save bytes");

    // Reads through the storage layer find it too: commit, proxy, export.
    assert_eq!(storage.get_object(&key).await.unwrap(), b"save bytes");
    let user = key.split('/').nth(1).unwrap().parse::<Uuid>().unwrap();
    assert_eq!(storage.blob_sizes(user).await.unwrap().len(), 1);
}

#[tokio::test]
async fn links_only_do_what_they_were_minted_for() {
    let rig = rig(false).await;
    let key = blob_key();
    let storage = &rig.state.storage;
    let up = storage.presign_put(&key, None, false).await.unwrap();
    let down = storage.presign_get(&key, None).await.unwrap();

    // A download link cannot upload, nor an upload link download.
    let as_put = PresignedUrl {
        method: "PUT".into(),
        ..down.clone()
    };
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&as_put, b"x", Some(1)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let resp = rig.app.clone().oneshot(get_req(&up)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let forged = PresignedUrl {
        url: format!("{}x", up.url),
        ..up.clone()
    };
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&forged, b"x", Some(1)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // No length, a lying length: refused, nothing kept.
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&up, b"abc", None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::LENGTH_REQUIRED);
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&up, b"abc", Some(2)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    // The folder alone: with no R2 behind this rig, a miss there would ask it.
    let dir = storage.dir().unwrap();
    assert_eq!(dir.head(&key).await.unwrap(), None);
    let resp = rig
        .app
        .clone()
        .oneshot(put_req(&up, b"abc", Some(5_000_000_000_000)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Without the condition, a second PUT replaces, as an R2 PUT does.
    for body in [&b"one"[..], &b"two!"[..]] {
        let resp = rig
            .app
            .clone()
            .oneshot(put_req(&up, body, Some(body.len())))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
    assert_eq!(storage.head(&key).await.unwrap(), Some(4));

    storage.delete_object(&key).await.ok();
    assert_eq!(dir.head(&key).await.unwrap(), None);
}

#[tokio::test]
async fn a_blob_still_on_r2_streams_through_the_link() {
    if std::env::var("HOARD_S3_TEST_ENDPOINT").is_err() {
        eprintln!("skipped: HOARD_S3_TEST_ENDPOINT is not set");
        return;
    }
    let rig = rig(true).await;
    let key = blob_key();
    let storage = &rig.state.storage;
    storage
        .r2()
        .expect("rig with R2")
        .put_object(&key, b"from before the move".to_vec())
        .await
        .expect("seed R2");

    assert_eq!(storage.head(&key).await.unwrap(), Some(20));
    let down = storage.presign_get(&key, None).await.unwrap();
    assert!(down.url.starts_with("https://box.test/"), "always our link");
    let resp = rig.app.clone().oneshot(get_req(&down)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()[header::CONTENT_LENGTH], "20");
    assert_eq!(body_of(resp).await, b"from before the move");

    // A rewrite lands in the folder and wins from then on.
    storage
        .put_object(&key, b"rewritten".to_vec())
        .await
        .unwrap();
    assert_eq!(storage.get_object(&key).await.unwrap(), b"rewritten");

    let user = key.split('/').nth(1).unwrap().parse::<Uuid>().unwrap();
    let listed = storage.objects_with_age(user).await.unwrap();
    assert_eq!(
        listed.blobs.len(),
        1,
        "one blob, though it is in both places"
    );
    assert_eq!(listed.blobs[0].1, 9, "the folder's copy is the one listed");

    // Deleting takes it out of both.
    storage.delete_object(&key).await.unwrap();
    assert_eq!(storage.r2().unwrap().head(&key).await.unwrap(), None);
    assert_eq!(storage.head(&key).await.unwrap(), None);
}

/// The config with R2 left out, as prod runs once the copy across is done.
fn config_without_r2(blob_root: &std::path::Path, signing_key: &str) -> tempfile::TempDir {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/config.cloud.toml.example"
    );
    let base = std::fs::read_to_string(example).expect("read the cloud config example");
    let dir = tempfile::tempdir().unwrap();
    let body = base.replace(
        r#"supabase_jwks_url = """#,
        r#"supabase_jwks_url = "http://127.0.0.1:9/jwks""#,
    ) + &format!(
        "\n[cloud.blob_dir]\nroot = \"{}\"\npublic_url = \"https://box.test\"\nsigning_key = \"{signing_key}\"\n",
        blob_root.display()
    );
    std::fs::write(dir.path().join("config.toml"), body).unwrap();
    dir
}

#[tokio::test]
async fn without_r2_the_folder_is_the_whole_store() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join(blob_dir::MARKER), b"").unwrap();
    let cfg_dir = config_without_r2(root.path(), "signing-secret");
    let config = hoard_server::config::Config::load(&cfg_dir.path().join("config.toml"))
        .expect("a config with a folder and no R2 loads");
    let cloud = config.cloud.as_ref().unwrap();
    assert!(!cloud.has_r2());
    assert_eq!(cloud.link_secret(), "signing-secret");

    let storage = Storage::from_config(cloud)
        .await
        .expect("storage without R2");
    assert!(storage.r2().is_none());
    assert!(storage.dir().is_some());

    let key = blob_key();
    storage
        .put_object(&key, b"only here".to_vec())
        .await
        .unwrap();
    assert_eq!(storage.head(&key).await.unwrap(), Some(9));
    assert_eq!(storage.get_object(&key).await.unwrap(), b"only here");

    // A miss is a miss, not an error from a bucket that isn't there.
    let missing = blob_key();
    assert_eq!(storage.head(&missing).await.unwrap(), None);
    assert!(storage.get_object(&missing).await.is_err());
    storage.delete_object(&missing).await.unwrap();

    // The sweeps' listings come from the folder alone.
    let user: Uuid = key.split('/').nth(1).unwrap().parse().unwrap();
    assert_eq!(storage.blob_owners().await.unwrap(), vec![user]);
    assert_eq!(storage.objects_with_age(user).await.unwrap().blobs.len(), 1);
    assert_eq!(
        storage.all_blob_keys(user).await.unwrap(),
        vec![key.clone()]
    );
    assert_eq!(storage.blob_sizes(user).await.unwrap().len(), 1);

    // And a link to something the folder doesn't have answers 404, not 502.
    let mut rig = rig(false).await;
    rig.state.storage = Arc::new(storage);
    let app = Router::new()
        .route("/v1/cloud/obj/{token}", get(routes::get).put(routes::put))
        .with_state(rig.state.clone());
    let link = rig.state.storage.presign_get(&missing, None).await.unwrap();
    let resp = app.clone().oneshot(get_req(&link)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let link = rig.state.storage.presign_get(&key, None).await.unwrap();
    let resp = app.oneshot(get_req(&link)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_of(resp).await, b"only here");
}

#[tokio::test]
async fn without_r2_a_broken_folder_or_no_key_stops_the_start() {
    // No marker: the mount is missing. With R2 that is a logged error; with
    // nothing behind it the server must not come up.
    let root = tempfile::tempdir().unwrap();
    let cfg_dir = config_without_r2(root.path(), "signing-secret");
    let config = hoard_server::config::Config::load(&cfg_dir.path().join("config.toml")).unwrap();
    assert!(Storage::from_config(config.cloud.as_ref().unwrap())
        .await
        .is_err());

    // No R2 and no key of its own: every link would be forgeable.
    std::fs::write(root.path().join(blob_dir::MARKER), b"").unwrap();
    let cfg_dir = config_without_r2(root.path(), "");
    let err = hoard_server::config::Config::load(&cfg_dir.path().join("config.toml"))
        .expect_err("an empty link secret is refused");
    assert!(format!("{err:#}").contains("signing_key"), "{err:#}");
}
