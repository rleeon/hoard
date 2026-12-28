//! What the AI models decided, from a real walk and a real process to the wire:
//! nothing before a yes, whole rows with their listing after it, no name of the
//! person in them, and nothing again after a no.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use hoard_agent::credentials::{self, CloudLease};
use hoard_agent::manifest::Os;
use hoard_agent::prefs::Prefs;
use hoard_agent::state::CliState;
use hoard_core::wire::{LogBatch, LogEntry, AI_TARGET};
use serde_json::Value;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer;

const HEALTH: &str = r#"{"status":"ok","version":"9.9.9","mode":"cloud","log_min_level":"warn","ai_decisions":true}"#;

fn serve(mut stream: TcpStream, tx: &Sender<Vec<LogEntry>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    assert!(length <= 256 * 1024, "over the server's cap: {length}");
    let answer = if first.contains("/v1/health") {
        HEALTH
    } else {
        r#"{"accepted":1}"#
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    )?;
    if first.contains("/v1/cloud/logs") {
        if let Ok(b) = serde_json::from_slice::<LogBatch>(&body) {
            let _ = tx.send(b.entries);
        }
    }
    Ok(())
}

fn server() -> (String, Receiver<Vec<LogEntry>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let _ = serve(s, &tx);
        }
    });
    (url, rx)
}

/// AI rows until `enough` says so or the time is up.
fn ai_rows(
    rx: &Receiver<Vec<LogEntry>>,
    wait: Duration,
    enough: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    let until = Instant::now() + wait;
    let mut rows = Vec::new();
    while Instant::now() < until && !enough(&rows) {
        if let Ok(batch) = rx.recv_timeout(Duration::from_millis(250)) {
            rows.extend(
                batch
                    .into_iter()
                    .filter(|e| e.target.as_deref() == Some(AI_TARGET))
                    .filter_map(|e| e.fields),
            );
        }
    }
    rows
}

fn look_around(rt: &tokio::runtime::Runtime, exe: &Path, pid: u32, saves: &Path) {
    let state = CliState::default();
    let mut report = rt
        .block_on(hoard_agent::detection::detect_all(
            Os::current(),
            &state,
            |_, _| {},
        ))
        .unwrap();
    rt.block_on(hoard_agent::ai_triage::judge::after_detection(
        &mut report,
        &state,
    ));
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let pid = sysinfo::Pid::from_u32(pid);
    let proc = sys.process(pid).expect("the game is running");
    hoard_agent::correlation::looks_like_game_now(&sys, pid, proc, "Celeste", Some(exe));
    hoard_agent::ai::writer::judge(exe, saves, "");
    hoard_agent::ai::process::compare_with_pick(&sys, pid, proc, "Celeste", exe, "celeste");
}

#[test]
fn ai_decisions_travel_only_after_a_yes_and_without_a_name() {
    // Not the system's temp folder: Ariadne never looks for saves in there.
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let home = tmp.path().join("marta");
    let saves = home.join(".local/share/StardewValley/Saves/Marta_999");
    let game = home.join("Games/Celeste");
    for d in [&saves, &game] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(saves.join("Marta_999"), b"<SaveGame>secret</SaveGame>").unwrap();
    std::fs::write(saves.join("SaveGameInfo"), b"x").unwrap();
    std::fs::write(game.join("Celeste.Content.dll"), b"x").unwrap();
    let exe = game.join("Celeste");
    std::fs::copy("/bin/bash", &exe).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();

    std::env::set_var("HOME", &home);
    std::env::set_var("USER", "marta");
    std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
    std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
    std::env::set_var("XDG_CACHE_HOME", home.join(".cache"));
    std::env::set_var("HOARD_PROFILE", format!("ai-report-{}", std::process::id()));

    let prefs = Prefs {
        anonymous_telemetry: true,
        ..Default::default()
    };
    assert!(!prefs.ai_notice_seen);
    let path = Prefs::default_path().unwrap();
    prefs.save(&path).unwrap();

    let (url, rx) = server();
    credentials::set_lent_cloud(Some(CloudLease {
        url,
        token: "jwt".into(),
    }));
    let _ = tracing_subscriber::registry()
        .with(hoard_agent::logship::start())
        .with(
            tracing_subscriber::fmt::layer()
                .with_test_writer()
                .with_filter(tracing_subscriber::filter::LevelFilter::INFO),
        )
        .try_init();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut child = std::process::Command::new(&exe)
        .args(["-c", "read"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));

    look_around(&rt, &exe, child.id(), &saves);
    let before = ai_rows(&rx, Duration::from_secs(4), |_| false);

    Prefs::mark_ai_notice_seen().unwrap();
    let has = |rows: &[Value], what: &str| rows.iter().any(|r| r["what"] == what);
    let mut rows = Vec::new();
    for _ in 0..6 {
        look_around(&rt, &exe, child.id(), &saves);
        rows.extend(ai_rows(&rx, Duration::from_secs(5), |r| {
            ["folder", "process", "writer", "picked"]
                .iter()
                .all(|w| has(r, w))
        }));
        if has(&rows, "folder") && has(&rows, "process") {
            break;
        }
    }
    rows.extend(ai_rows(&rx, Duration::from_secs(6), |_| false));

    Prefs::set_diagnostics(false).unwrap();
    std::fs::create_dir_all(home.join(".local/share/Terraria/Players")).unwrap();
    look_around(&rt, &exe, child.id(), &home.join(".local/share/Terraria"));
    let after = ai_rows(&rx, Duration::from_secs(6), |_| false);
    let _ = child.kill();
    let _ = child.wait();

    assert!(before.is_empty(), "sent before the notice: {before:?}");
    assert!(after.is_empty(), "sent after a no: {after:?}");
    for r in &rows {
        eprintln!("{r}");
    }

    let text = serde_json::to_string(&rows).unwrap();
    assert!(!text.to_lowercase().contains("marta"), "the name travelled");
    assert!(!text.contains("secret"), "a file's content travelled");

    let folder = rows
        .iter()
        .find(|r| {
            r["what"] == "folder"
                && r["path"]
                    .as_str()
                    .is_some_and(|p| p.contains("StardewValley"))
                && r["tree"].is_array()
        })
        .expect("the save folder, with its listing");
    assert_eq!(folder["ai"], "ariadne");
    assert!(folder["tree"].to_string().contains("SaveGameInfo"));
    let process = rows.iter().find(|r| r["what"] == "process").unwrap();
    assert_eq!(process["ai"], "lynceus");
    assert!(process["exe"]
        .as_str()
        .unwrap()
        .ends_with("Celeste/Celeste"));
    // One row per decision, however many times it was asked.
    let same = rows
        .iter()
        .filter(|r| r["what"] == "process" && r["exe"] == process["exe"])
        .count();
    assert_eq!(same, 1);

    let picked: Vec<&Value> = rows.iter().filter(|r| r["what"] == "picked").collect();
    assert_eq!(picked.len(), 1, "once, however often it is seen open");
    assert_eq!(picked[0]["game"], "celeste");
    assert_eq!(picked[0]["exe"], process["exe"]);
    assert_eq!(picked[0]["decision"], process["decision"]);
}
