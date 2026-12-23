//! The content-addressed upload, end to end (`routes::cas`).
//!
//! It calls the real handlers, the same ones `main.rs` mounts, against a real
//! database and a real store. Axum's extractors are wrappers, so invoking them
//! directly exercises everything that matters (staging, hash verification, placement
//! in the store, the transaction, the accounting) without standing a server up.
//!
//! What is tested is the whole promise: **the second backup of a nearly identical
//! save does not retransmit what the server already has**. That is what separates
//! this from the multipart, and the one thing a unit test cannot show.

use axum::body::Body;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use hoard_core::ids::Sha256 as Sha256Hex;
use hoard_core::wire::{CasCommit, CasCompleteBlob, CasFile, CasInit};
use hoard_server::auth::AuthUser;
use hoard_server::routes::cas;
use hoard_server::routes::health::ServerState;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

const USER: &str = "11111111-2222-4333-8444-555555555555";
const SAVE: &str = "66666666-7777-4888-8999-aaaaaaaaaaaa";

struct Harness {
    state: Arc<ServerState>,
    user: AuthUser,
    _dir: tempfile::TempDir,
}

async fn harness() -> Harness {
    harness_with_part_mb(None).await
}

async fn harness_with_part_mb(part_mb: Option<u64>) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().to_path_buf();
    let db_path = data_dir.join("hoard.db");
    let cfg_path = data_dir.join("config.toml");

    // A minimal but real config: it is loaded with the binary's own `Config::load`,
    // so a field that becomes mandatory breaks here and not in production.
    // `display()` writes the host's separators, and on Windows a `\` inside a
    // TOML basic string is an escape sequence, `C:\Users\...` fails to parse
    // before a single test body runs. Forward slashes are accepted by both
    // Windows APIs and SQLite's URL parser, so normalising here keeps one
    // fixture correct on every platform.
    let toml_path = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
    let part_line = part_mb
        .map(|mb| format!("upload_part_size_mb = {mb}\n"))
        .unwrap_or_default();
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
host = "127.0.0.1"
port = 12421
public_url = "http://localhost:12421"

[storage]
data_dir = "{data}"
max_snapshot_size_mb = 64
upload_timeout_secs = 600
{part_line}
[database]
url = "sqlite://{db}"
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
            data = toml_path(&data_dir),
            db = toml_path(&db_path),
        ),
    )
    .unwrap();

    let config = hoard_server::config::Config::load(&cfg_path).expect("la config de prueba carga");
    let pool = hoard_server::db::connect(&config.database.url, 1)
        .await
        .expect("base de prueba");
    hoard_server::db::run_migrations(&pool)
        .await
        .expect("migraciones");
    seed(&pool).await;
    let store = hoard_server::store::build_store(&config)
        .await
        .expect("local store");

    Harness {
        state: Arc::new(ServerState {
            trusted_proxies: Default::default(),
            pool,
            config,
            start_time: Instant::now(),
            store,
            events: Default::default(),
        }),
        user: AuthUser {
            user_id: Uuid::parse_str(USER).unwrap(),
            username: "jacka".into(),
            is_admin: false,
        },
        _dir: dir,
    }
}

async fn seed(pool: &SqlitePool) {
    sqlx::query(
        "INSERT INTO users (id, username, password_hash, storage_quota_bytes, storage_used_bytes)
         VALUES (?,'jacka','x', 1073741824, 0)",
    )
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
    // The migrations already seed a catalogue; the game may or may not be in it.
    sqlx::query("INSERT OR IGNORE INTO games (slug, display_name) VALUES ('factorio','Factorio')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES (?,?,'factorio','default',0)",
    )
    .bind(SAVE)
    .bind(USER)
    .execute(pool)
    .await
    .unwrap();
}

fn sha_of(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn manifest(files: &[(&str, &[u8])]) -> Vec<CasFile> {
    manifest_at(files, &[])
}

/// Like [`manifest`], with a per-file mtime: `mtimes[i]` is `files[i]`'s. With no
/// mtime every file ties and the history's headline file is picked by size, which is
/// what happens with an older client.
fn manifest_at(files: &[(&str, &[u8])], mtimes: &[i64]) -> Vec<CasFile> {
    files
        .iter()
        .enumerate()
        .map(|(i, (path, bytes))| CasFile {
            relative_path: (*path).into(),
            sha256: Sha256Hex::parse(&sha_of(bytes)).unwrap(),
            size_bytes: bytes.len() as i64,
            modified_at: mtimes.get(i).copied(),
        })
        .collect()
}

/// A full backup: init, upload what is missing, commit. Returns the version, the
/// blobs that had to be transmitted, and the bytes transmitted.
async fn backup(h: &Harness, files: &[(&str, &[u8])], base: Option<i64>) -> (i64, usize, i64) {
    backup_at(h, files, &[], base).await.0
}

/// A backup with declared mtimes, which also returns the whole `Snapshot` so what
/// the history's row will say can be inspected.
async fn backup_at(
    h: &Harness,
    files: &[(&str, &[u8])],
    mtimes: &[i64],
    base: Option<i64>,
) -> ((i64, usize, i64), hoard_core::wire::Snapshot) {
    backup_into(h, SAVE, files, mtimes, base).await
}

async fn backup_into(
    h: &Harness,
    save: &str,
    files: &[(&str, &[u8])],
    mtimes: &[i64],
    base: Option<i64>,
) -> ((i64, usize, i64), hoard_core::wire::Snapshot) {
    let m = manifest_at(files, mtimes);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(save.to_string()),
        Json(CasInit {
            base_version: base,
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    let asked = init.missing.len();
    let asked_bytes = init.missing_bytes;
    for missing in &init.missing {
        let bytes = files
            .iter()
            .find(|(_, b)| sha_of(b) == missing.sha256.as_str())
            .map(|(_, b)| *b)
            .expect("the server only asks for shas from the manifest");
        let code = cas::upload_blob(
            State(h.state.clone()),
            Extension(h.user.clone()),
            Path((init.upload_id.clone(), missing.sha256.as_str().to_string())),
            axum::http::HeaderMap::new(),
            Body::from(bytes.to_vec()),
        )
        .await
        .expect("subida de blob");
        assert_eq!(code, StatusCode::NO_CONTENT);
    }

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(save.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: base,
            device_name: Some("ubserver".into()),
            notes: None,
            files: m,
        }),
    )
    .await
    .expect("commit")
    .1
     .0;

    ((snap.version_num, asked, asked_bytes), snap)
}

async fn used_bytes(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT storage_used_bytes FROM users WHERE id=?")
        .bind(USER)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The case that started it (Aug 2026): a large save where one file changes between
/// backups. The first pays for everything; the second pays only for the file that
/// changed, and the version is still complete.
#[tokio::test]
async fn the_second_backup_only_transmits_what_changed() {
    let h = harness().await;
    let big = vec![7u8; 200_000];
    let level = vec![1u8; 40_000];
    let level_v2 = vec![2u8; 40_000];

    let (v1, asked1, bytes1) =
        backup(&h, &[("mods.zip", &big), ("level.dat", &level)], Some(0)).await;
    assert_eq!(v1, 1);
    assert_eq!(asked1, 2, "la primera copia no tiene nada que reutilizar");
    assert_eq!(bytes1, 240_000);
    assert_eq!(used_bytes(&h.state.pool).await, 240_000);

    let (v2, asked2, bytes2) =
        backup(&h, &[("mods.zip", &big), ("level.dat", &level_v2)], Some(1)).await;
    assert_eq!(v2, 2);
    assert_eq!(asked2, 1, "el zip de mods no vuelve a viajar");
    assert_eq!(bytes2, 40_000);
    assert_eq!(
        used_bytes(&h.state.pool).await,
        280_000,
        "only the new bytes are charged"
    );

    // Version 2 is whole even though half the content never travelled.
    let files: Vec<(String, i64)> = sqlx::query_as(
        "SELECT sf.relative_path, sf.size_bytes FROM snapshot_files sf
           JOIN snapshots s ON s.id = sf.snapshot_id
          WHERE s.save_id=? AND s.version_num=2 ORDER BY sf.relative_path",
    )
    .bind(SAVE)
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(
        files,
        vec![
            ("level.dat".to_string(), 40_000),
            ("mods.zip".to_string(), 200_000),
        ]
    );

    // And the shared blob is referenced by both versions, which is what stops
    // deleting one from taking the other's bytes with it.
    let refcount: i64 =
        sqlx::query_scalar("SELECT refcount FROM blobs WHERE user_id=? AND sha256=?")
            .bind(USER)
            .bind(sha_of(&big))
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(refcount, 2);
}

/// What goes up through CAS has to **come back**. The download route knows nothing
/// about the upload protocol: it rebuilds the tar from `snapshot_files`, so this
/// checks the commit leaves the rows exactly as that route expects them. Without this
/// test, a version uploaded through CAS could be unrecoverable and nobody would find
/// out until somebody tried to restore it.
#[tokio::test]
async fn what_cas_uploads_restores_byte_for_byte() {
    use tokio::io::AsyncReadExt;

    let h = harness().await;
    let a: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
    let b = b"blueprints".to_vec();
    let files: Vec<(&str, &[u8])> = vec![("saves/mundo.zip", &a), ("mods/lista.json", &b)];
    backup(&h, &files, Some(0)).await;

    let resp = hoard_server::routes::snapshots::download(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((SAVE.to_string(), 1)),
    )
    .await
    .expect("descarga");

    let body = axum::body::to_bytes(resp.into_body(), 64 * 1024 * 1024)
        .await
        .expect("cuerpo");
    let reader = async_compression::tokio::bufread::ZstdDecoder::new(std::io::Cursor::new(body));
    let mut archive = tokio_tar::Archive::new(reader);
    let mut entries = archive.entries().unwrap();
    let mut got: Vec<(String, Vec<u8>)> = Vec::new();
    while let Some(entry) = futures::StreamExt::next(&mut entries).await {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().to_string_lossy().to_string();
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).await.unwrap();
        got.push((path, buf));
    }
    got.sort_by(|x, y| x.0.cmp(&y.0));

    assert_eq!(got.len(), 2);
    assert_eq!(got[0].0, "mods/lista.json");
    assert_eq!(got[0].1, b);
    assert_eq!(got[1].0, "saves/mundo.zip");
    assert_eq!(got[1].1, a);
}

/// Bytes that do not hash to what they promise: they are rejected and nothing is
/// left in staging. It is the defence against the silent corruption of Aug 2026,
/// where the game rotates the save between the client hashing it and sending it, and
/// without this the server would store new content under the old one's sha.
#[tokio::test]
async fn bytes_that_dont_match_their_sha_are_refused() {
    let h = harness().await;
    let good = b"el save de verdad".to_vec();
    let m = manifest(&[("save", &good)]);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    let err = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((
            init.upload_id.clone(),
            init.missing[0].sha256.as_str().to_string(),
        )),
        axum::http::HeaderMap::new(),
        Body::from(b"otra partida distinta".to_vec()),
    )
    .await
    .expect_err("el sha no cuadra");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);

    // Y el commit no puede rescatarlo: sin el blob en staging, el manifiesto
    // referencia contenido que el server no tiene.
    let err = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(0),
            device_name: None,
            notes: None,
            files: m,
        }),
    )
    .await
    .expect_err("commit sin bytes");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);

    let versions: i64 = sqlx::query_scalar("SELECT latest_version_num FROM saves WHERE id=?")
        .bind(SAVE)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(versions, 0, "no version was created");
}

/// The other face of the rejection above: a base that does not line up but whose
/// manifest carries the head **whole and then some**. There is nothing to bury, since
/// the head's content travels file by file in the version about to be written, so it
/// passes. It is the way out for a client that lost its place in the account (a
/// pruned history, a rebuilt row) and cannot read the head off the 409: without it,
/// it retries every ten minutes until it gives up.
#[tokio::test]
async fn a_diverged_base_passes_when_the_manifest_carries_the_whole_head() {
    let h = harness().await;
    let old = b"contenido".to_vec();
    backup(&h, &[("save", &old)], Some(0)).await;

    // La cabeza es 1. Subimos con base 0,desfasada, pero llevando el fichero
    // de la cabeza intacto y uno nuevo encima.
    let extra = b"nuevo".to_vec();
    let out = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: manifest(&[("save", &old), ("otro", &extra)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("el manifiesto contiene la cabeza entera")
    .0;
    assert_eq!(
        out.version_num, 2,
        "descendemos de la cabeza real, no de la base"
    );

    // Y quitando el fichero de la cabeza vuelve a ser el entierro de siempre.
    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: manifest(&[("otro", &extra)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("perder el fichero de la cabeza sigue siendo non-fast-forward");
    assert_eq!(err.0, StatusCode::CONFLICT);
    assert_eq!(err.1["code"], "non_fast_forward");
}

/// Another machine pushed while we were uploading. The init would cut it off before
/// moving a byte; the commit checks again because minutes pass between the two.
#[tokio::test]
async fn a_diverged_head_is_refused_before_and_after_the_upload() {
    let h = harness().await;
    let data = b"contenido".to_vec();
    backup(&h, &[("save", &data)], Some(0)).await;

    // Init con una base que ya no es la cabeza.
    let m = manifest(&[("save", &data)]);
    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("non-fast-forward");
    assert_eq!(err.0, StatusCode::CONFLICT);
    // The body has to name the row it rejected against, not just the versions.
    // On Cloud that id can be a row the client has never heard of (its local id
    // resolves by game+label), and a client that can't read it back has no way
    // to find the head it must reconcile with, it looks itself up by the id it
    // knows, finds nothing, and parks the conflict forever.
    assert_eq!(err.1["code"], "non_fast_forward");
    assert_eq!(err.1["head_version"], 1);
    assert_eq!(err.1["base_version"], 0);
    assert_eq!(err.1["save_id"], SAVE);

    // Init correcto, y entre medias otro equipo avanza la cabeza: el commit
    // tiene que negarse igual.
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    sqlx::query("UPDATE saves SET latest_version_num=9 WHERE id=?")
        .bind(SAVE)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let err = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: None,
            notes: None,
            files: m,
        }),
    )
    .await
    .expect_err("non-fast-forward en el commit");
    assert_eq!(err.0, StatusCode::CONFLICT);
    assert_eq!(err.1["head_version"], 9);
    assert_eq!(err.1["save_id"], SAVE);
}

/// A second PC plays the game for the first time and pushes its fresh folder
/// with no base. Against a save with history that is a non-fast-forward at both
/// ends, not version N+1: the PC that made the history would pull it as newer.
#[tokio::test]
async fn a_push_with_no_base_is_refused_against_a_save_with_history() {
    let h = harness().await;
    let months = b"months of progress".to_vec();
    backup(&h, &[("save", &months)], Some(0)).await;

    let fresh = b"a brand new game".to_vec();
    let m = manifest(&[("save", &fresh)]);
    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("no base against a head of 1");
    assert_eq!(err.0, StatusCode::CONFLICT);
    assert_eq!(err.1["code"], "non_fast_forward");
    assert_eq!(err.1["head_version"], 1);
    assert_eq!(err.1["base_version"], 0);

    // The commit holds the same line on its own, for a client whose init
    // carried a base and whose commit does not.
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    assert_eq!(init.missing.len(), 1);
    let code = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha_of(&fresh))),
        axum::http::HeaderMap::new(),
        Body::from(fresh.clone()),
    )
    .await
    .expect("blob upload");
    assert_eq!(code, StatusCode::NO_CONTENT);
    let err = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: None,
            device_name: None,
            notes: None,
            files: m,
        }),
    )
    .await
    .expect_err("no base at the commit either");
    assert_eq!(err.0, StatusCode::CONFLICT);
    assert_eq!(err.1["head_version"], 1);
}

/// Every version deleted leaves the head at its old number with nothing behind
/// it. Refusing there has no way out, since the 409 sends the client to pull a
/// head that is in the trash, so the push starts the history again.
#[tokio::test]
async fn a_save_with_every_version_deleted_takes_any_base() {
    let h = harness().await;
    let old = b"deleted on purpose".to_vec();
    backup(&h, &[("save", &old)], Some(0)).await;
    sqlx::query(
        "UPDATE snapshots SET deleted_at=strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE save_id=?",
    )
    .bind(SAVE)
    .execute(&h.state.pool)
    .await
    .unwrap();

    let new = b"started over".to_vec();
    let (v, _, _) = backup(&h, &[("save", &new)], None).await;
    assert_eq!(v, 2);

    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: manifest(&[("save", &old)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("a live version again closes the door to stale bases");
    assert_eq!(err.1["head_version"], 2);
}

/// A divergent base whose manifest holds the whole head was let through by the
/// init; the commit has to agree, or the push dies after uploading everything.
/// No base counts the same: a new machine whose folder already holds the head.
#[tokio::test]
async fn a_push_that_carries_the_whole_head_commits_with_any_base() {
    let h = harness().await;
    let old = b"contenido".to_vec();
    backup(&h, &[("save", &old)], Some(0)).await;

    let extra = b"nuevo".to_vec();
    let (v, _, _) = backup(&h, &[("save", &old), ("otro", &extra)], Some(0)).await;
    assert_eq!(v, 2);
    let more = b"mas".to_vec();
    let (v, _, _) = backup(
        &h,
        &[("save", &old), ("otro", &extra), ("mas", &more)],
        None,
    )
    .await;
    assert_eq!(v, 3);
}

/// The per-version cap is measured on the save's logical size, and it is now known
/// **before** anything is transmitted. The multipart could only abort mid-upload,
/// which is what left the user with a 413 and no number.
#[tokio::test]
async fn the_snapshot_cap_is_answered_before_any_byte_moves() {
    let h = harness().await;
    // The harness sets the cap at 64 MB; more than that is declared without uploading.
    let files = vec![CasFile {
        relative_path: "enorme.bin".into(),
        sha256: Sha256Hex::parse(&sha_of(b"x")).unwrap(),
        size_bytes: 200 * 1024 * 1024,
        modified_at: None,
    }];
    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files,
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("por encima del tope");
    assert_eq!(err.0, StatusCode::PAYLOAD_TOO_LARGE);
    let body = serde_json::to_value(&err.1 .0).unwrap();
    assert_eq!(body["code"], "snapshot_too_large");
    assert_eq!(body["limit_bytes"], 64 * 1024 * 1024);
    // The real size, which is why it goes in `actual_bytes`: `received_bytes` means
    // "how far the transmission got before it was cut", and nothing has been
    // transmitted here yet. Sending it under that name made the client tell the user
    // "3.6 GB sent before stopping" about an upload that sent not one byte (Aug
    // 2026).
    assert_eq!(body["actual_bytes"], 200 * 1024 * 1024);
    assert!(
        body.get("received_bytes").is_none(),
        "un rechazo antes de mover bytes no puede hablar de bytes recibidos: {body}"
    );
}

/// A quota of 0 is no limit, the way the desktop app and the panel already showed
/// it. Any other figure is still a ceiling.
#[tokio::test]
async fn a_zero_quota_is_no_limit() {
    let h = harness().await;
    let save = vec![3u8; 50_000];
    let set_quota = |bytes: i64| {
        sqlx::query("UPDATE users SET storage_quota_bytes = ? WHERE id = ?")
            .bind(bytes)
            .bind(USER)
            .execute(&h.state.pool)
    };

    set_quota(1).await.unwrap();
    let err = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: manifest(&[("save.dat", &save)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect_err("one byte of quota");
    assert_eq!(err.0, StatusCode::PAYLOAD_TOO_LARGE);

    set_quota(0).await.unwrap();
    let (v1, _, _) = backup(&h, &[("save.dat", &save)], Some(0)).await;
    assert_eq!(v1, 1);
    assert_eq!(used_bytes(&h.state.pool).await, 50_000);
}

/// The staging area belongs to whoever opened it. Somebody else's id allows neither
/// upload nor commit, and answers the same as an invented one.
#[tokio::test]
async fn another_users_upload_area_is_not_reachable() {
    let h = harness().await;
    let data = b"mio".to_vec();
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(0),
            files: manifest(&[("save", &data)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    let intruder = AuthUser {
        user_id: Uuid::new_v4(),
        username: "otro".into(),
        is_admin: false,
    };
    let err = cas::upload_blob(
        State(h.state.clone()),
        Extension(intruder),
        Path((init.upload_id.clone(), sha_of(&data))),
        axum::http::HeaderMap::new(),
        Body::from(data.clone()),
    )
    .await
    .expect_err("no es su subida");
    assert_eq!(err.0, StatusCode::NOT_FOUND);

    // Y un upload_id que no es un UUID no llega ni a tocar el disco.
    let err = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(("../../escape".to_string(), sha_of(&data))),
        axum::http::HeaderMap::new(),
        Body::from(data),
    )
    .await
    .expect_err("invalid id");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);
}

/// What the history's row says about a version.
///
/// With 70 worlds in the same folder, the row has to name the one that was touched
/// and say how much changed; the version number and the date, which is all it used to
/// say, tell no backup apart from the next. It is checked end to end (the mtime the
/// client declares, the stored manifest, the diff against the previous version)
/// because each piece lives somewhere different.
#[tokio::test]
async fn the_history_row_says_which_save_moved() {
    let h = harness().await;
    let world = vec![1u8; 4_000];
    let world_v2 = vec![2u8; 5_000];
    let autosave = vec![3u8; 4_000];

    let (_, first) = backup_at(
        &h,
        &[("adwdaw.zip", &world), ("_autosave1.zip", &autosave)],
        &[1_000, 2_000],
        None,
    )
    .await;
    let i = first
        .insight
        .expect("the first version already carries an insight");
    // Nothing changed because there is no previous version, but the folder already
    // holds two saves and one of them has a name: the autosave cannot be the
    // headline.
    assert_eq!(i.title.as_deref(), Some("adwdaw"));
    assert_eq!(i.entries, 2);
    assert_eq!(i.changed_files, 0);
    assert_eq!(i.delta_bytes, 0);

    let (_, second) = backup_at(
        &h,
        &[("adwdaw.zip", &world_v2), ("_autosave1.zip", &autosave)],
        &[3_000, 2_000],
        Some(1),
    )
    .await;
    let i = second.insight.expect("the second one too");
    assert_eq!(i.title.as_deref(), Some("adwdaw"));
    assert_eq!(i.primary_path.as_deref(), Some("adwdaw.zip"));
    assert_eq!(i.changed_files, 1);
    assert_eq!(i.removed_files, 0);
    assert_eq!(i.delta_bytes, 1_000);
}

/// A blob sent compressed lands raw, and the sha it is filed under is the raw
/// content's.
///
/// This is the pair to the client compressing before it uploads. Getting it
/// wrong does not fail loudly: the server would file zstd bytes under the raw
/// file's sha, dedup would keep matching, and the corruption would only surface
/// as a save that no longer loads, long after the upload that caused it.
#[tokio::test]
async fn a_compressed_blob_is_decoded_before_it_is_stored() {
    let h = harness().await;
    let raw = b"a save that repeats itself, a save that repeats itself, ".repeat(200);
    let sha = sha_of(&raw);

    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: vec![CasFile {
                relative_path: "save.dat".into(),
                sha256: Sha256Hex::parse(&sha).unwrap(),
                size_bytes: raw.len() as i64,
                modified_at: None,
            }],
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    assert_eq!(init.missing.len(), 1, "the server has never seen this blob");

    let squashed = zstd_bytes(&raw).await;
    assert!(squashed.len() < raw.len(), "the fixture has to compress");

    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-hoard-blob-encoding", "zstd".parse().unwrap());
    let code = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        headers,
        Body::from(squashed),
    )
    .await
    .expect("the compressed body is accepted");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id.clone(),
            base_version: None,
            device_name: None,
            notes: None,
            files: vec![CasFile {
                relative_path: "save.dat".into(),
                sha256: Sha256Hex::parse(&sha).unwrap(),
                size_bytes: raw.len() as i64,
                modified_at: None,
            }],
        }),
    )
    .await
    .expect("commit")
    .1
     .0;
    assert_eq!(snap.file_count, 1);
    assert_eq!(
        snap.total_size_bytes,
        raw.len() as i64,
        "the size accounted for is the raw size, not what travelled"
    );
}

/// The same body without the header is what it looks like: zstd bytes that do
/// not hash to the sha they were announced under, and the server has to say so
/// rather than store them.
#[tokio::test]
async fn compressed_bytes_without_the_header_are_rejected() {
    let h = harness().await;
    let raw = b"another save that repeats itself ".repeat(200);
    let sha = sha_of(&raw);

    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: vec![CasFile {
                relative_path: "save.dat".into(),
                sha256: Sha256Hex::parse(&sha).unwrap(),
                size_bytes: raw.len() as i64,
                modified_at: None,
            }],
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    let err = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        axum::http::HeaderMap::new(),
        Body::from(zstd_bytes(&raw).await),
    )
    .await
    .expect_err("undeclared compressed bytes must be refused");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);
}

/// A big file that changes a little goes up as a patch against the copy the
/// server already holds, and what lands is the whole file.
#[tokio::test]
async fn a_patch_is_rebuilt_against_its_base_before_it_is_stored() {
    let h = harness().await;
    let v1: Vec<u8> = (0..2_000_000u32).map(|i| (i * 7 % 253) as u8).collect();
    backup(&h, &[("slot.fos", &v1)], Some(0)).await;

    let mut v2 = v1.clone();
    v2[900_000..900_064].fill(0x42);
    let sha = sha_of(&v2);
    let ghost = sha_of(b"never uploaded");
    let files = vec![CasFile {
        relative_path: "slot.fos".into(),
        sha256: Sha256Hex::parse(&sha).unwrap(),
        size_bytes: v2.len() as i64,
        modified_at: None,
    }];
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: files.clone(),
            bases: vec![
                Sha256Hex::parse(&sha_of(&v1)).unwrap(),
                Sha256Hex::parse(&ghost).unwrap(),
            ],
        }),
    )
    .await
    .expect("init")
    .0;
    let ok: Vec<&str> = init.bases_ok.iter().map(|b| b.as_str()).collect();
    assert_eq!(ok, vec![sha_of(&v1)], "only a base it holds whole");

    let patch = patch_of(&v1, &v2);
    assert!(patch.len() * 100 < v2.len(), "{} byte patch", patch.len());
    let code = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        patch_headers(&sha_of(&v1)),
        Body::from(patch),
    )
    .await
    .expect("the patch is accepted");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: None,
            notes: None,
            files,
        }),
    )
    .await
    .expect("commit")
    .1
     .0;
    assert_eq!(snap.total_size_bytes, v2.len() as i64);
    assert_eq!(std::fs::read(blob_on_disk(&h, &v2)).unwrap(), v2);
}

#[tokio::test]
async fn a_patch_against_a_base_the_server_lacks_is_refused() {
    let h = harness().await;
    let base = b"a base this server never got ".repeat(100);
    let new = b"a base this server never got, changed ".repeat(100);
    let sha = sha_of(&new);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: manifest(&[("slot.fos", &new)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    let err = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id, sha)),
        patch_headers(&sha_of(&base)),
        Body::from(patch_of(&base, &new)),
    )
    .await
    .expect_err("no base, no patch");
    assert_eq!(err.0, StatusCode::CONFLICT);
    assert_eq!(err.1 .0["code"], "patch_base_gone");
}

/// A zip with one deflated entry, the way Stellaris writes its saves.
#[tokio::test]
async fn an_inflated_patch_is_rebuilt_before_it_is_stored() {
    use hoard_deflate::testing::{deflated, zip_of};
    use hoard_deflate::Wrap;
    let h = harness().await;
    let text: Vec<u8> = (0..300_000u32)
        .flat_map(|i| format!("{} ", i % 991).into_bytes())
        .collect();
    let v1 = zip_of(&[("gamestate", 8, deflated(&text, 6, 8, Wrap::Raw))]);
    backup(&h, &[("save.sav", &v1)], Some(0)).await;
    let mut changed = text.clone();
    changed[10_000..10_020].fill(b'z');
    let v2 = zip_of(&[("gamestate", 8, deflated(&changed, 6, 8, Wrap::Raw))]);
    let sha = sha_of(&v2);
    let files = manifest(&[("save.sav", &v2)]);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: files.clone(),
            bases: vec![Sha256Hex::parse(&sha_of(&v1)).unwrap()],
        }),
    )
    .await
    .expect("init")
    .0;

    let streams = hoard_deflate::streams(&v1);
    let mut reference = Vec::new();
    hoard_deflate::reference(&v1, &streams, &mut reference).unwrap();
    let form = hoard_deflate::inflate(&v2).unwrap().unwrap();
    let blob = hoard_deflate::pack(&streams, &patch_of(&reference, &form));
    assert!(blob.len() * 20 < v2.len(), "{} byte patch", blob.len());
    let mut headers = patch_headers(&sha_of(&v1));
    headers.insert(
        "x-hoard-blob-encoding",
        "zstd-patch-inflated".parse().unwrap(),
    );
    let code = cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        headers,
        Body::from(blob),
    )
    .await
    .expect("the patch is accepted");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: None,
            notes: None,
            files,
        }),
    )
    .await
    .expect("commit")
    .1
     .0;
    assert_eq!(snap.total_size_bytes, v2.len() as i64);
    assert_eq!(std::fs::read(blob_on_disk(&h, &v2)).unwrap(), v2);
}

fn patch_of(base: &[u8], new: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut out = Vec::new();
    let mut enc = zstd::stream::write::Encoder::with_ref_prefix(&mut out, 3, base).unwrap();
    enc.set_parameter(zstd::stream::raw::CParameter::WindowLog(27))
        .unwrap();
    enc.set_pledged_src_size(Some(new.len() as u64)).unwrap();
    enc.write_all(new).unwrap();
    enc.finish().unwrap();
    out
}

fn patch_headers(base: &str) -> axum::http::HeaderMap {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-hoard-blob-encoding", "zstd-patch".parse().unwrap());
    headers.insert("x-hoard-blob-base", base.parse().unwrap());
    headers
}

/// zstd-compress in memory, the way the client does before it uploads.
async fn zstd_bytes(raw: &[u8]) -> Vec<u8> {
    use tokio::io::AsyncWriteExt;
    let mut enc = async_compression::tokio::write::ZstdEncoder::new(Vec::new());
    enc.write_all(raw).await.expect("compress");
    enc.shutdown().await.expect("finish");
    enc.into_inner()
}

/// Download a version and read the whole body, the way a client would. `Err` is
/// a download that broke off.
async fn download_body(h: &Harness, version: i64) -> Result<axum::body::Bytes, axum::Error> {
    download_of(h, SAVE, version).await
}

async fn download_of(
    h: &Harness,
    save: &str,
    version: i64,
) -> Result<axum::body::Bytes, axum::Error> {
    let resp = hoard_server::routes::snapshots::download(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((save.to_string(), version)),
    )
    .await
    .expect("descarga");
    axum::body::to_bytes(resp.into_body(), 64 * 1024 * 1024).await
}

fn blob_on_disk(h: &Harness, bytes: &[u8]) -> std::path::PathBuf {
    hoard_server::blobs::blob_path(&h.state.config.storage.data_dir, USER, &sha_of(bytes))
}

/// A stored object that no longer hashes to its name (bit rot, a crash that
/// left it empty) is served to every version that shares it, and nothing on the
/// normal path looked again. Now the download breaks off instead: the client
/// fails, and its save stays as it was.
#[tokio::test]
async fn a_rotten_blob_breaks_the_download_instead_of_being_served() {
    let h = harness().await;
    let good = b"the good bytes of the save".to_vec();
    let other = b"a second file, left intact".to_vec();
    backup(&h, &[("save.dat", &good), ("other.dat", &other)], Some(0)).await;
    assert!(
        download_body(&h, 1).await.is_ok(),
        "an intact version downloads"
    );

    // Same length, other bytes.
    std::fs::write(blob_on_disk(&h, &good), vec![b'X'; good.len()]).unwrap();
    assert!(
        download_body(&h, 1).await.is_err(),
        "rotten bytes were served"
    );

    // Shorter than the version says: what a power cut can leave.
    std::fs::write(blob_on_disk(&h, &good), &good[..5]).unwrap();
    assert!(
        download_body(&h, 1).await.is_err(),
        "a truncated blob was served"
    );
}

/// The tar carries each file's own mtime, which the client's conflict rule
/// compares. It used to carry the blob's, the moment that content was first
/// uploaded by whichever version, and 0 for a chunked file.
#[tokio::test]
async fn the_download_carries_each_files_own_mtime() {
    let h = harness().await;
    let a = b"slot one".to_vec();
    let b = b"slot two, no mtime sent".to_vec();
    backup_at(
        &h,
        &[("a.sav", &a), ("b.sav", &b)],
        &[1_700_000_123],
        Some(0),
    )
    .await;

    let body = download_body(&h, 1).await.expect("cuerpo");
    let reader = async_compression::tokio::bufread::ZstdDecoder::new(std::io::Cursor::new(body));
    let mut archive = tokio_tar::Archive::new(reader);
    let mut entries = archive.entries().unwrap();
    let mut mtimes = Vec::new();
    while let Some(entry) = futures::StreamExt::next(&mut entries).await {
        let entry = entry.unwrap();
        let path = entry.path().unwrap().to_string_lossy().into_owned();
        mtimes.push((path, entry.header().mtime().unwrap()));
    }
    assert_eq!(mtimes[0], ("a.sav".to_string(), 1_700_000_123));
    // Without one, the upload time: never 0, which the client reads as "now".
    assert_eq!(mtimes[1].0, "b.sav");
    assert!(mtimes[1].1 > 1_700_000_000, "{mtimes:?}");
}

/// The trash purge took the last reference to a blob between a client's init
/// (which found it stored, so the client did not send it) and its commit. The
/// commit used to upsert the row back, with no object behind it: a version that
/// committed fine and could never be restored. Now it is refused in a way the
/// client retries, and the retry uploads the blob. Here the row is already gone
/// when the commit first looks; the next test takes it while the commit waits.
#[tokio::test]
async fn a_reused_blob_the_purge_took_is_not_committed_over() {
    let h = harness().await;
    let shared = b"content both versions share".to_vec();
    let v1_only = b"only in version one".to_vec();
    let v2_only = b"new in version two".to_vec();
    backup(
        &h,
        &[("shared.dat", &shared), ("one.dat", &v1_only)],
        Some(0),
    )
    .await;

    let files: Vec<(&str, &[u8])> = vec![("shared.dat", &shared), ("two.dat", &v2_only)];
    let m = manifest(&files);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    assert_eq!(init.missing.len(), 1, "the shared blob is reused, not sent");
    cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha_of(&v2_only))),
        axum::http::HeaderMap::new(),
        Body::from(v2_only.clone()),
    )
    .await
    .expect("subida");

    // What the purge does to a blob whose last reference it frees.
    sqlx::query("DELETE FROM blobs WHERE user_id=? AND sha256=?")
        .bind(USER)
        .bind(sha_of(&shared))
        .execute(&h.state.pool)
        .await
        .unwrap();
    std::fs::remove_file(blob_on_disk(&h, &shared)).unwrap();

    let err = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: None,
            notes: None,
            files: m,
        }),
    )
    .await
    .expect_err("a version over a missing blob");
    assert_eq!(
        err.0,
        StatusCode::BAD_REQUEST,
        "not a 409: it is no conflict"
    );
    assert_eq!(err.1 .0["code"], "blob_gone");
    let row: Option<i64> =
        sqlx::query_scalar("SELECT refcount FROM blobs WHERE user_id=? AND sha256=?")
            .bind(USER)
            .bind(sha_of(&shared))
            .fetch_optional(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(row, None, "no row brought back without its object");

    // The retry: a fresh init asks for it again, and the version restores.
    let (v2, asked, _) = backup(&h, &files, Some(1)).await;
    assert_eq!((v2, asked), (2, 2));
    assert!(download_body(&h, 2).await.is_ok());
}

/// The same race, one step later: the commit had already found the blob stored
/// and was waiting for the user's lock, which the purge held while it took the
/// blob's last reference. After the lock the reuse finds no row to count, and
/// a count that touches no row is refused rather than committed over nothing.
#[tokio::test]
async fn a_blob_the_purge_takes_while_the_commit_waits_is_not_committed_over() {
    let h = harness().await;
    let shared = b"content both versions share".to_vec();
    let v1_only = b"only in version one".to_vec();
    let v2_only = b"new in version two".to_vec();
    backup(
        &h,
        &[("shared.dat", &shared), ("one.dat", &v1_only)],
        Some(0),
    )
    .await;

    let files: Vec<(&str, &[u8])> = vec![("shared.dat", &shared), ("two.dat", &v2_only)];
    let m = manifest(&files);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    cas::upload_blob(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha_of(&v2_only))),
        axum::http::HeaderMap::new(),
        Body::from(v2_only.clone()),
    )
    .await
    .expect("upload");

    let purge = hoard_server::blobs::lock_user(USER).await;
    let commit = tokio::spawn(cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: None,
            notes: None,
            files: m,
        }),
    ));
    // Past its dedup lookup, which found the row, and queued on the lock.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !commit.is_finished(),
        "the commit did not wait for the lock"
    );
    sqlx::query("DELETE FROM blobs WHERE user_id=? AND sha256=?")
        .bind(USER)
        .bind(sha_of(&shared))
        .execute(&h.state.pool)
        .await
        .unwrap();
    std::fs::remove_file(blob_on_disk(&h, &shared)).unwrap();
    drop(purge);

    let err = commit
        .await
        .unwrap()
        .expect_err("a version over a blob taken under it");
    assert_eq!(err.0, StatusCode::BAD_REQUEST);
    assert_eq!(err.1 .0["code"], "blob_gone");
    let row: Option<i64> =
        sqlx::query_scalar("SELECT refcount FROM blobs WHERE user_id=? AND sha256=?")
            .bind(USER)
            .bind(sha_of(&shared))
            .fetch_optional(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(row, None, "no row brought back without its object");
    let (v2, asked, _) = backup(&h, &files, Some(1)).await;
    assert_eq!((v2, asked), (2, 2));
    assert!(download_body(&h, 2).await.is_ok());
}

const OTHER_SAVE: &str = "77777777-8888-4999-8aaa-bbbbbbbbbbbb";

/// Two saves of one user that share a file, the first with two versions.
/// Returns the contents: shared, the first save's v1 and v2, the second's own.
async fn two_saves_sharing_a_file(h: &Harness) -> [Vec<u8>; 4] {
    sqlx::query(
        "INSERT INTO saves (id, user_id, game_slug, label, latest_version_num)
         VALUES (?,?,'factorio','second',0)",
    )
    .bind(OTHER_SAVE)
    .bind(USER)
    .execute(&h.state.pool)
    .await
    .unwrap();
    let shared = b"content both saves share".to_vec();
    let v1 = b"the first save, version one".to_vec();
    let v2 = b"the first save, version two, a little longer".to_vec();
    let theirs = b"only the second save has this".to_vec();
    backup(h, &[("shared.dat", &shared), ("a.dat", &v1)], Some(0)).await;
    backup(h, &[("shared.dat", &shared), ("a.dat", &v2)], Some(1)).await;
    backup_into(
        h,
        OTHER_SAVE,
        &[("shared.dat", &shared), ("b.dat", &theirs)],
        &[],
        Some(0),
    )
    .await;
    [shared, v1, v2, theirs]
}

async fn refcount(h: &Harness, bytes: &[u8]) -> Option<i64> {
    sqlx::query_scalar("SELECT refcount FROM blobs WHERE user_id=? AND sha256=?")
        .bind(USER)
        .bind(sha_of(bytes))
        .fetch_optional(&h.state.pool)
        .await
        .unwrap()
}

/// Deleting a save gives back what only it referenced: rows, files and quota.
/// It used to delete the save and let the cascade take its snapshots, and the
/// blobs stayed for ever at the refcount they had, on disk and in the quota.
/// A version already in the trash goes the same way as a live one.
#[tokio::test]
async fn deleting_a_save_frees_what_only_it_referenced() {
    let h = harness().await;
    let [shared, v1, v2, theirs] = two_saves_sharing_a_file(&h).await;
    assert_eq!(refcount(&h, &shared).await, Some(3));
    sqlx::query(
        "UPDATE snapshots SET deleted_at = '2026-01-01T00:00:00Z'
          WHERE save_id = ? AND version_num = 1",
    )
    .bind(SAVE)
    .execute(&h.state.pool)
    .await
    .unwrap();

    let code = hoard_server::routes::saves::delete(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
    )
    .await
    .expect("delete");
    assert_eq!(code, StatusCode::NO_CONTENT);

    assert_eq!(refcount(&h, &shared).await, Some(1), "the other save's");
    assert_eq!(refcount(&h, &theirs).await, Some(1));
    assert_eq!(refcount(&h, &v1).await, None);
    assert_eq!(refcount(&h, &v2).await, None);
    assert!(!blob_on_disk(&h, &v1).exists() && !blob_on_disk(&h, &v2).exists());
    assert!(blob_on_disk(&h, &shared).exists() && blob_on_disk(&h, &theirs).exists());
    assert_eq!(
        used_bytes(&h.state.pool).await,
        (shared.len() + theirs.len()) as i64,
        "the quota holds what is still stored"
    );
    let drift = hoard_server::cleanup::audit_refcounts(&h.state.pool)
        .await
        .unwrap();
    assert!(drift.is_empty(), "{drift:?}");
}

/// What the audit says about a server that deleted saves the old way: the
/// cascade on its own, no reference given back.
#[tokio::test]
async fn the_audit_counts_what_an_old_delete_left_behind() {
    let h = harness().await;
    let [_, v1, v2, _] = two_saves_sharing_a_file(&h).await;
    assert!(hoard_server::cleanup::audit_refcounts(&h.state.pool)
        .await
        .unwrap()
        .is_empty());

    sqlx::query("DELETE FROM saves WHERE id = ?")
        .bind(SAVE)
        .execute(&h.state.pool)
        .await
        .unwrap();

    let drift = hoard_server::cleanup::audit_refcounts(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(
        drift,
        vec![hoard_server::cleanup::RefcountDrift {
            username: "jacka".into(),
            unreferenced_objects: 2,
            unreferenced_bytes: (v1.len() + v2.len()) as i64,
            marked_objects: 0,
            overcounted_objects: 1,
            undercounted_objects: 0,
        }]
    );
}

/// A server that deleted a save the old way: the cascade on its own.
async fn a_server_with_an_old_leak(h: &Harness) -> [Vec<u8>; 4] {
    let contents = two_saves_sharing_a_file(h).await;
    sqlx::query("DELETE FROM saves WHERE id = ?")
        .bind(SAVE)
        .execute(&h.state.pool)
        .await
        .unwrap();
    contents
}

async fn repair_in(h: &Harness, days: i64) -> hoard_server::cleanup::RepairReport {
    hoard_server::cleanup::repair_refcounts(
        &h.state.pool,
        &h.state.store,
        time::OffsetDateTime::now_utc() + time::Duration::days(days),
    )
    .await
    .expect("repair")
}

/// The repair on a server with an old leak, pass by pass. Counters are put
/// right at once; what nothing uses is first left alone (too young), then
/// dated, then waited for, and only a week after being dated does it go, rows,
/// files and quota. What the surviving save needs is never touched.
#[tokio::test]
async fn the_repair_dates_what_is_unused_and_deletes_it_a_week_later() {
    let h = harness().await;
    let [shared, v1, v2, theirs] = a_server_with_an_old_leak(&h).await;
    let all = (shared.len() + v1.len() + v2.len() + theirs.len()) as i64;
    assert_eq!(used_bytes(&h.state.pool).await, all);

    // Written a moment ago: too young to be dated. The shared blob's counter
    // (3, of which one reference is left) is set right all the same.
    let r = repair_in(&h, 0).await;
    assert_eq!(
        (r.counts_fixed, r.marked_objects, r.freed_objects),
        (1, 0, 0)
    );
    assert_eq!(refcount(&h, &shared).await, Some(1));

    let r = repair_in(&h, 2).await;
    assert_eq!(
        (r.counts_fixed, r.marked_objects, r.freed_objects),
        (0, 2, 0)
    );
    assert_eq!(r.marked_bytes, (v1.len() + v2.len()) as i64);

    // Inside the grace: nothing moves, however many passes run.
    let r = repair_in(&h, 8).await;
    assert_eq!(r, hoard_server::cleanup::RepairReport::default());
    assert!(blob_on_disk(&h, &v1).exists() && blob_on_disk(&h, &v2).exists());
    assert_eq!(used_bytes(&h.state.pool).await, all);

    let r = repair_in(&h, 10).await;
    assert_eq!((r.freed_objects, r.marked_objects), (2, 0));
    assert_eq!(r.freed_bytes, (v1.len() + v2.len()) as i64);
    assert_eq!(refcount(&h, &v1).await, None);
    assert_eq!(refcount(&h, &v2).await, None);
    assert!(!blob_on_disk(&h, &v1).exists() && !blob_on_disk(&h, &v2).exists());
    assert!(blob_on_disk(&h, &shared).exists() && blob_on_disk(&h, &theirs).exists());
    assert_eq!(
        used_bytes(&h.state.pool).await,
        (shared.len() + theirs.len()) as i64
    );
    assert!(download_of(&h, OTHER_SAVE, 1).await.is_ok());
    assert!(hoard_server::cleanup::audit_refcounts(&h.state.pool)
        .await
        .unwrap()
        .is_empty());

    // And a server with nothing wrong is left exactly as it is.
    let r = repair_in(&h, 30).await;
    assert_eq!(r, hoard_server::cleanup::RepairReport::default());
}

/// An unused object that an upload reuses during the grace is a used object:
/// its date is cleared, its counter set right, and it outlives the week.
#[tokio::test]
async fn what_a_version_uses_again_during_the_grace_is_kept() {
    let h = harness().await;
    let [shared, v1, v2, theirs] = a_server_with_an_old_leak(&h).await;
    repair_in(&h, 0).await;
    assert_eq!(repair_in(&h, 2).await.marked_objects, 2);

    // The surviving save gains a file with the very bytes of `v1`. The server
    // holds them, so the client is not asked to send them.
    let ((version, asked, _), _) = backup_into(
        &h,
        OTHER_SAVE,
        &[("shared.dat", &shared), ("b.dat", &theirs), ("a.dat", &v1)],
        &[],
        Some(1),
    )
    .await;
    assert_eq!((version, asked), (2, 0));

    let r = repair_in(&h, 10).await;
    assert_eq!((r.marks_cleared, r.freed_objects), (1, 1));
    assert_eq!(refcount(&h, &v1).await, Some(1));
    assert!(blob_on_disk(&h, &v1).exists());
    assert!(!blob_on_disk(&h, &v2).exists());
    assert!(download_of(&h, OTHER_SAVE, 2).await.is_ok());
}

/// A counter that is too low is raised, and one that runs out while versions
/// still use the object does not take the object with it: neither the trash
/// purge nor deleting a save deletes on a counter alone.
#[tokio::test]
async fn a_counter_that_runs_out_never_takes_a_used_object() {
    let h = harness().await;
    let [shared, _, _, _] = two_saves_sharing_a_file(&h).await;
    let set_count = |n: i64| {
        let (pool, sha) = (h.state.pool.clone(), sha_of(&shared));
        async move {
            sqlx::query("UPDATE blobs SET refcount = ? WHERE user_id = ? AND sha256 = ?")
                .bind(n)
                .bind(USER)
                .bind(sha)
                .execute(&pool)
                .await
                .unwrap();
        }
    };

    // Three versions use it; the counter says one. The repair raises it.
    set_count(1).await;
    assert_eq!(repair_in(&h, 0).await.counts_fixed, 1);
    assert_eq!(refcount(&h, &shared).await, Some(3));

    // Wrong again, and version 1 of the first save is purged from the trash:
    // 1 - 1 = 0, with two versions still using it.
    set_count(1).await;
    sqlx::query(
        "UPDATE snapshots SET deleted_at = '2020-01-01T00:00:00Z'
          WHERE save_id = ? AND version_num = 1",
    )
    .bind(SAVE)
    .execute(&h.state.pool)
    .await
    .unwrap();
    hoard_server::cleanup::run_once(
        &h.state.pool,
        &h.state.config.storage.data_dir,
        &h.state.store,
        24,
        30,
        None,
    )
    .await
    .expect("cleanup");
    assert_eq!(refcount(&h, &shared).await, Some(2), "kept, and recounted");
    assert!(blob_on_disk(&h, &shared).exists());

    // Wrong a third time, and the whole first save is deleted.
    set_count(1).await;
    hoard_server::routes::saves::delete(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
    )
    .await
    .expect("delete");
    assert_eq!(refcount(&h, &shared).await, Some(1), "the other save's");
    assert!(blob_on_disk(&h, &shared).exists());
    assert!(download_of(&h, OTHER_SAVE, 1).await.is_ok());
}

fn pseudo_random(len: usize, mut seed: u64) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for b in &mut out {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *b = (seed >> 33) as u8;
    }
    out
}

/// Blobs larger than `storage.upload_part_size_mb` can be uploaded in parts
/// (raw or zstd), survive idempotent retries of both a part and `complete`, and
/// land identically to single-PUT blobs.
#[tokio::test]
async fn part_uploads_raw_and_zstd_roundtrip() {
    let h = harness_with_part_mb(Some(1)).await;
    let raw_bytes = pseudo_random(2 * 1024 * 1024 + 321_000, 7);
    let comp_bytes = b"hoard save payload repeated for compression\n".repeat(40_000);
    let m = manifest(&[("raw.bin", &raw_bytes), ("comp.txt", &comp_bytes)]);

    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: m.clone(),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    assert_eq!(init.max_upload_part_bytes, Some(1024 * 1024));

    // Upload the raw blob in 3 parts of at most 1 MiB, retrying part 1.
    let raw_sha = sha_of(&raw_bytes);
    let raw_parts: Vec<&[u8]> = raw_bytes.chunks(1024 * 1024).collect();
    assert_eq!(raw_parts.len(), 3);
    for (i, chunk) in raw_parts.iter().enumerate() {
        let code = cas::upload_blob_part(
            State(h.state.clone()),
            Extension(h.user.clone()),
            Path((init.upload_id.clone(), raw_sha.clone(), i as u32)),
            Body::from(chunk.to_vec()),
        )
        .await
        .expect("upload raw part");
        assert_eq!(code, StatusCode::NO_CONTENT);
    }
    // Retry part 1 idempotently.
    let code = cas::upload_blob_part(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), raw_sha.clone(), 1)),
        Body::from(raw_parts[1].to_vec()),
    )
    .await
    .expect("retry raw part");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let complete_req = CasCompleteBlob {
        parts: raw_parts.len() as u32,
        encoding: None,
        base: None,
    };
    let code = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), raw_sha.clone())),
        Json(complete_req.clone()),
    )
    .await
    .expect("complete raw");
    assert_eq!(code, StatusCode::NO_CONTENT);

    // Repeating complete after the parts directory is gone stays 204.
    let code = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), raw_sha.clone())),
        Json(complete_req),
    )
    .await
    .expect("idempotent complete");
    assert_eq!(code, StatusCode::NO_CONTENT);

    // Upload the compressible blob as a multi-part zstd stream.
    let comp_sha = sha_of(&comp_bytes);
    let zstd_body = zstd::bulk::compress(&comp_bytes, 3).unwrap();
    let split = (zstd_body.len() / 2).max(1);
    let zstd_parts = [&zstd_body[..split], &zstd_body[split..]];
    for (i, chunk) in zstd_parts.iter().enumerate() {
        let code = cas::upload_blob_part(
            State(h.state.clone()),
            Extension(h.user.clone()),
            Path((init.upload_id.clone(), comp_sha.clone(), i as u32)),
            Body::from(chunk.to_vec()),
        )
        .await
        .expect("upload zstd part");
        assert_eq!(code, StatusCode::NO_CONTENT);
    }
    let code = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), comp_sha.clone())),
        Json(CasCompleteBlob {
            parts: zstd_parts.len() as u32,
            encoding: Some("zstd".to_string()),
            base: None,
        }),
    )
    .await
    .expect("complete zstd");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: None,
            device_name: Some("test-box".into()),
            notes: None,
            files: m,
        }),
    )
    .await
    .expect("commit")
    .1
     .0;
    assert_eq!(snap.version_num, 1);
    assert_eq!(
        std::fs::read(blob_on_disk(&h, &raw_bytes)).unwrap(),
        raw_bytes
    );
    assert_eq!(
        std::fs::read(blob_on_disk(&h, &comp_bytes)).unwrap(),
        comp_bytes
    );
    assert!(download_of(&h, SAVE, 1).await.is_ok());
}

/// Oversized parts, empty parts, missing parts, corrupt assemblies, and
/// `upload_part_size_mb = 0` disabling the advertised limit.
#[tokio::test]
async fn part_uploads_validation_and_disable() {
    let disabled = harness_with_part_mb(Some(0)).await;
    let payload = b"small payload";
    let init = cas::init(
        State(disabled.state.clone()),
        Extension(disabled.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: manifest(&[("a.bin", payload)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;
    assert_eq!(init.max_upload_part_bytes, None);

    let h = harness_with_part_mb(Some(1)).await;
    let blob = pseudo_random(128 * 1024, 99);
    let sha = sha_of(&blob);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: None,
            files: manifest(&[("f.bin", &blob)]),
            bases: Vec::new(),
        }),
    )
    .await
    .expect("init")
    .0;

    // Empty part rejected.
    let (status, _) = cas::upload_blob_part(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone(), 0)),
        Body::empty(),
    )
    .await
    .unwrap_err();
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Oversized part (> 1 MiB) rejected with 413.
    let (status, _) = cas::upload_blob_part(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone(), 0)),
        Body::from(vec![0u8; 1024 * 1024 + 1]),
    )
    .await
    .unwrap_err();
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    // Upload part 0, skip part 1: complete rejects missing part, then succeeds
    // once part 1 arrives.
    let mid = blob.len() / 2;
    cas::upload_blob_part(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone(), 0)),
        Body::from(blob[..mid].to_vec()),
    )
    .await
    .unwrap();
    let (status, _) = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        Json(CasCompleteBlob {
            parts: 2,
            encoding: None,
            base: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Corrupt part 1 -> complete rejects sha mismatch.
    let mut bad_part = blob[mid..].to_vec();
    bad_part[0] ^= 0xff;
    cas::upload_blob_part(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone(), 1)),
        Body::from(bad_part),
    )
    .await
    .unwrap();
    let (status, _) = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), sha.clone())),
        Json(CasCompleteBlob {
            parts: 2,
            encoding: None,
            base: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// A `zstd-patch` split into parts rebuilds against its base on `complete`.
#[tokio::test]
async fn part_uploads_patch_roundtrip() {
    let h = harness_with_part_mb(Some(1)).await;
    let base = pseudo_random(256 * 1024, 42);
    backup(&h, &[("save.bin", &base)], None).await;

    let mut next = base.clone();
    next[10_000..10_256].fill(0xab);
    let base_sha = sha_of(&base);
    let next_sha = sha_of(&next);

    let mut cctx = zstd::zstd_safe::CCtx::create();
    cctx.ref_prefix(&base).unwrap();
    let mut patch = Vec::with_capacity(zstd::zstd_safe::compress_bound(next.len()));
    cctx.compress2(&mut patch, &next).unwrap();

    let m = manifest(&[("save.bin", &next)]);
    let init = cas::init(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasInit {
            base_version: Some(1),
            files: m.clone(),
            bases: vec![Sha256Hex::parse(&base_sha).unwrap()],
        }),
    )
    .await
    .expect("init v2")
    .0;
    assert_eq!(init.bases_ok.len(), 1);

    let split = (patch.len() / 2).max(1);
    for (i, chunk) in [&patch[..split], &patch[split..]].iter().enumerate() {
        cas::upload_blob_part(
            State(h.state.clone()),
            Extension(h.user.clone()),
            Path((init.upload_id.clone(), next_sha.clone(), i as u32)),
            Body::from(chunk.to_vec()),
        )
        .await
        .expect("upload patch part");
    }

    let code = cas::complete_blob_parts(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((init.upload_id.clone(), next_sha.clone())),
        Json(CasCompleteBlob {
            parts: 2,
            encoding: Some("zstd-patch".to_string()),
            base: Some(Sha256Hex::parse(&base_sha).unwrap()),
        }),
    )
    .await
    .expect("complete patch");
    assert_eq!(code, StatusCode::NO_CONTENT);

    let snap = cas::commit(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path(SAVE.to_string()),
        Json(CasCommit {
            upload_id: init.upload_id,
            base_version: Some(1),
            device_name: Some("test-box".into()),
            notes: None,
            files: m,
        }),
    )
    .await
    .expect("commit v2")
    .1
     .0;
    assert_eq!(snap.version_num, 2);
    assert_eq!(std::fs::read(blob_on_disk(&h, &next)).unwrap(), next);
}

async fn mark(h: &Harness, version: i64, marks: hoard_core::wire::VersionMarks) -> StatusCode {
    match hoard_server::routes::snapshots::mark(
        State(h.state.clone()),
        Extension(h.user.clone()),
        Path((SAVE.to_string(), version)),
        Json(marks),
    )
    .await
    {
        Ok(code) => code,
        Err((code, _)) => code,
    }
}

/// `(version, secured, place at the top, name)`, live ones only.
async fn marks_of(h: &Harness) -> Vec<(i64, bool, Option<i64>, Option<String>)> {
    sqlx::query_as(
        "SELECT version_num, is_pinned <> 0, pin_order, name FROM snapshots
          WHERE save_id = ? AND deleted_at IS NULL ORDER BY version_num",
    )
    .bind(SAVE)
    .fetch_all(&h.state.pool)
    .await
    .unwrap()
}

/// Securing, keeping at the top and naming are three separate things: each one
/// leaves the other two alone, and only the first one stops a cleanup.
#[tokio::test]
async fn a_secured_version_outlives_the_cap_and_a_top_one_does_not() {
    use hoard_core::wire::VersionMarks;
    let h = harness().await;
    for n in 1..=4u8 {
        backup(&h, &[("save.dat", &[n; 100])], Some(i64::from(n) - 1)).await;
    }

    let secure = VersionMarks {
        is_pinned: Some(true),
        name: Some(" First day ".into()),
        ..Default::default()
    };
    assert_eq!(mark(&h, 1, secure).await, StatusCode::NO_CONTENT);
    let place = |n| VersionMarks {
        pin_order: Some(n),
        ..Default::default()
    };
    assert_eq!(mark(&h, 2, place(1)).await, StatusCode::NO_CONTENT);
    assert_eq!(mark(&h, 4, place(1)).await, StatusCode::NO_CONTENT);
    assert_eq!(
        marks_of(&h).await,
        [
            (1, true, None, Some("First day".into())),
            (2, false, Some(2), None),
            (3, false, None, None),
            (4, false, Some(1), None),
        ]
    );
    assert_eq!(mark(&h, 9, place(1)).await, StatusCode::NOT_FOUND);

    // The next upload runs the cap.
    sqlx::query("UPDATE users SET max_versions = 1 WHERE id = ?")
        .bind(USER)
        .execute(&h.state.pool)
        .await
        .unwrap();
    backup(&h, &[("save.dat", &[5; 100])], Some(4)).await;
    let mut live = marks_of(&h).await;
    for _ in 0..50 {
        if live.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        live = marks_of(&h).await;
    }
    assert_eq!(
        live,
        [
            (1, true, None, Some("First day".into())),
            (5, false, None, None),
        ]
    );

    let undo = VersionMarks {
        is_pinned: Some(false),
        name: Some("  ".into()),
        ..Default::default()
    };
    assert_eq!(mark(&h, 1, undo).await, StatusCode::NO_CONTENT);
    assert_eq!(marks_of(&h).await[0], (1, false, None, None));
}
