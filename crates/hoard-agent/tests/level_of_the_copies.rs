//! Linking a cloud save to the folder found for it, when its copies were taken one
//! level above or below, and what a folder that holds the whole game learns from
//! them. One test, because they share this process's `state.json`.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hoard_agent::api::ApiClient;
use hoard_agent::backup::{upload_directory_checked, BusyFiles};
use hoard_agent::detection::{Confidence, DetectedGame, DetectionSource};
use hoard_agent::learned;
use hoard_agent::library::{adopt, run_auto_track, AdoptArgs};
use hoard_agent::state::CliState;
use hoard_core::wire::VersionOrigin;

/// One save per game, with the files of its only version.
type Saves = Arc<Mutex<Vec<(&'static str, &'static str, Vec<&'static str>)>>>;

fn answer(path: &str, saves: &Saves, asked: &Mutex<Vec<String>>) -> (u16, String) {
    asked.lock().unwrap().push(path.to_string());
    let when = "2026-12-30T10:00:00Z";
    let row = |(id, slug, files): &(&str, &str, Vec<&str>)| {
        serde_json::json!({
            "id": id, "game_slug": slug, "label": "main", "latest_version_num": 1,
            "snapshot_count": 1, "total_size_bytes": files.len(),
            "created_at": when, "updated_at": when,
        })
    };
    let saves = saves.lock().unwrap();
    if path == "/v1/health" {
        return (200, r#"{"status":"ok","version":"test"}"#.into());
    }
    if path == "/v1/saves" {
        let all: Vec<_> = saves.iter().map(row).collect();
        return (200, serde_json::json!(all).to_string());
    }
    let mut parts = path.trim_start_matches("/v1/saves/").split('/');
    let save = parts
        .next()
        .and_then(|id| saves.iter().find(|(known, ..)| *known == id));
    match (save, parts.next(), parts.next()) {
        (Some(save), None, _) => (200, row(save).to_string()),
        (Some((_, _, files)), Some("snapshots"), Some("1")) => {
            let files: Vec<_> = files
                .iter()
                .map(|f| serde_json::json!({ "relative_path": f, "size_bytes": 1, "sha256": "" }))
                .collect();
            let out = serde_json::json!({
                "id": "s", "version_num": 1, "total_size_bytes": 1, "file_count": files.len(),
                "is_pinned": false, "created_at": when, "files": files,
            });
            (200, out.to_string())
        }
        _ => (404, "{}".into()),
    }
}

fn serve(mut stream: TcpStream, saves: &Saves, asked: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 0 && !header.trim_end().is_empty() {
        header.clear();
    }
    let target = line.split_whitespace().nth(1).unwrap_or_default();
    let (status, out) = answer(target.split('?').next().unwrap_or_default(), saves, asked);
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
        out.len()
    )
}

fn tree(root: &Path, files: &[&str]) {
    for f in files {
        let path = root.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, f).unwrap();
    }
}

/// What the detector hands to automatic mode for a folder the model picked.
fn found_by_ai(slug: &str, path: &Path) -> DetectedGame {
    DetectedGame {
        slug: slug.into(),
        display_name: slug.into(),
        found_paths: vec![path.to_path_buf()],
        confidence: Confidence::High,
        path_confidences: vec![Confidence::High],
        path_reasons: vec!["ai: TRACK p=0.996".into()],
        source: DetectionSource::FilesystemHeuristic,
        steam_app_id: None,
        install_dir: None,
        needs_folder: false,
        steam_cloud: false,
        catalog_exact: Vec::new(),
    }
}

fn folder_of(save_id: &str) -> Option<PathBuf> {
    let (state, _) = CliState::load_default().unwrap();
    state.saves.get(save_id).map(|s| s.local_path.clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_goes_where_the_copies_were_taken() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, dir) in [
        ("HOME", ""),
        ("USERPROFILE", ""),
        ("APPDATA", "roaming"),
        ("LOCALAPPDATA", "local"),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_CACHE_HOME", ".cache"),
    ] {
        std::env::set_var(name, tmp.path().join(dir));
    }
    std::env::set_var("HOARD_PROFILE", "level-test");

    let ids = [
        "8a4a2f1e-0000-4000-8000-000000000001",
        "8a4a2f1e-0000-4000-8000-000000000002",
        "8a4a2f1e-0000-4000-8000-000000000003",
        "8a4a2f1e-0000-4000-8000-000000000004",
    ];
    let saves: Saves = Arc::new(Mutex::new(vec![
        (
            ids[0],
            "anno-1800",
            vec![
                "accounts/7f/1.a7s",
                "accounts/7f/2.a7s",
                "config/engine.ini",
            ],
        ),
        (ids[1], "cuphead", vec!["slot_0.sav", "slot_1.sav"]),
        (
            ids[2],
            "hogwarts-legacy",
            vec!["76561198000000001/a.sav", "76561198000000001/b.sav"],
        ),
        (ids[3], "satisfactory", vec!["blueprints/x.sbp", "1.sav"]),
    ]));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (theirs, log) = (saves.clone(), asked.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = serve(stream, &theirs, &log);
        }
    });
    let client = ApiClient::new(&base, "t").unwrap();

    let docs = tmp.path().join("Games");
    let anno = docs.join("Anno 1800");
    tree(
        &anno,
        &[
            "accounts/7f/1.a7s",
            "accounts/7f/2.a7s",
            "config/engine.ini",
        ],
    );
    let cuphead = docs.join("268910");
    tree(&cuphead, &["remote/slot_0.sav", "remote/slot_1.sav"]);
    let hogwarts = docs.join("Hogwarts/SaveGames");
    tree(
        &hogwarts,
        &[
            "76561198000000001/a.sav",
            "76561198000000001/b.sav",
            "76561198000000002/a.sav",
        ],
    );

    // The AI in charge: its folder is one too far in, one too far out, and one it
    // cannot widen without taking in another account.
    let games = || {
        vec![
            found_by_ai("anno-1800", &anno.join("accounts")),
            found_by_ai("cuphead", &cuphead),
            found_by_ai("hogwarts-legacy", &hogwarts.join("76561198000000001")),
        ]
    };
    let run = run_auto_track(&client, games(), |_, _| {}).await.unwrap();
    assert_eq!(run.tracked, 2);
    assert_eq!(folder_of(ids[0]), Some(anno.clone()));
    assert_eq!(folder_of(ids[1]), Some(cuphead.join("remote")));
    assert_eq!(folder_of(ids[2]), None);
    // The copies vouch for those folders, so they are not the AI's to take back.
    let (state, _) = CliState::load_default().unwrap();
    assert!(!state.is_ai_tracked(&anno) && !state.is_ai_tracked(&anno.join("accounts")));

    // Ten minutes later: nothing moves, and the doubtful one is not asked for again.
    asked.lock().unwrap().clear();
    let run = run_auto_track(&client, games(), |_, _| {}).await.unwrap();
    assert_eq!(run.tracked, 0);
    assert_eq!(folder_of(ids[0]), Some(anno.clone()));
    let again = asked.lock().unwrap().clone();
    assert!(
        !again.iter().any(|p| p.contains("/snapshots/")),
        "{again:?}"
    );

    // By hand, the doubtful one says which folder it is, and that folder works.
    let link = |save_id: &str, slug: &str, at: &Path| AdoptArgs {
        save_id: save_id.into(),
        game_slug: slug.into(),
        label: "main".into(),
        local_path: at.to_string_lossy().into_owned(),
    };
    let one = hogwarts.join("76561198000000001");
    let refused = adopt(&client, link(ids[2], "hogwarts-legacy", &one)).await;
    let why = refused.err().unwrap().to_string();
    assert!(why.contains(&hogwarts.display().to_string()), "{why}");
    let linked = adopt(&client, link(ids[2], "hogwarts-legacy", &hogwarts))
        .await
        .unwrap();
    assert_eq!(linked.watched.local_path, hogwarts);

    // The folder the copies are from is another game's here: that game keeps it.
    let shared = docs.join("Factory");
    tree(&shared, &["blueprints/x.sbp"]);
    let (mut state, path) = CliState::load_default().unwrap();
    let mut row = state.saves[ids[0]].clone();
    row.game_slug = "factory-mod".into();
    row.local_path = shared.clone();
    state.saves.insert("other".into(), row);
    state.save(&path).unwrap();
    let refused = adopt(
        &client,
        link(ids[3], "satisfactory", &shared.join("blueprints")),
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(folder_of("other"), Some(shared));
    assert_eq!(folder_of(ids[3]), None);

    // Anno's own folder has the game's things beside the saves, so only what is
    // known to be a save goes up. This machine never saw the game play.
    tree(
        &anno,
        &["shaders/a.cache", "screenshots/1.png", "stats.dat"],
    );
    learned::ensure(&anno, false, Vec::new).unwrap();
    let kept = || learned::status(&anno, "anno-1800").unwrap().uploaded;
    assert_eq!(kept(), [""; 0]);
    let upload = |to: ApiClient| {
        let anno = anno.clone();
        async move {
            upload_directory_checked(
                &to,
                ids[0],
                "anno-1800",
                "main",
                &anno,
                None,
                None,
                None,
                VersionOrigin::Automatic,
                BusyFiles::Refuse,
                |_, _| {},
                || {},
            )
            .await
        }
    };
    // The list of the newest version can't be read: nothing is uploaded, and it is
    // asked for again the next time.
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let away = ApiClient::new(format!("http://{}", nobody.unwrap()), "t").unwrap();
    assert!(upload(away).await.is_err());
    assert!(learned::needs_copies(&anno));
    // This server takes no uploads, but by then the copies have been read.
    assert!(upload(client).await.is_err());
    assert!(!learned::needs_copies(&anno));
    assert_eq!(
        kept(),
        [
            "accounts/7f/1.a7s",
            "accounts/7f/2.a7s",
            "config/engine.ini"
        ]
    );
}
