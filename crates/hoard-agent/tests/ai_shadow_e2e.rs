//! End-to-end tests for the shadow-mode AI triage observer through `logship`
//! against a local Cloud-like HTTP server that enforces the 256 KiB body cap.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use hoard_agent::config::CliConfig;
use hoard_agent::correlation::CorrelationStore;
use hoard_agent::credentials::{self, CloudLease};
use hoard_agent::detection::{Confidence, DetectedGame, DetectionSource};
use hoard_agent::manifest::Os;
use hoard_agent::prefs::Prefs;
use hoard_agent::state::{CliState, SaveState};
use hoard_core::wire::{LogBatch, LogEntry, TELEMETRY_TARGET};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const SERVER_MAX_BATCH_BYTES: usize = 256 * 1024;

struct ProfileDirs;

impl Drop for ProfileDirs {
    fn drop(&mut self) {
        if hoard_agent::config::profile_suffix().is_none() {
            return;
        }
        if let Ok(dirs) = CliConfig::project_dirs() {
            let profile = hoard_agent::config::profile_name("hoard");
            for dir in [
                dirs.config_dir(),
                dirs.data_dir(),
                dirs.data_local_dir(),
                dirs.cache_dir(),
            ] {
                let _ = std::fs::remove_dir_all(dir);
                if let Some(parent) = dir.parent().filter(|p| p.ends_with(&profile)) {
                    let _ = std::fs::remove_dir(parent);
                }
            }
        }
    }
}

struct Seen {
    path: String,
    status: u16,
    body_bytes: usize,
    body: String,
}

fn spawn_stub() -> (String, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let (tx, rx): (Sender<Seen>, Receiver<Seen>) = channel();

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            if serve_one(stream, &tx).is_err() {
                break;
            }
        }
    });

    (format!("http://{addr}"), rx)
}

fn serve_one(mut stream: TcpStream, tx: &Sender<Seen>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();

    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (status, status_text, payload) = if path.starts_with("/v1/health") {
        (
            200,
            "OK",
            r#"{"status":"ok","version":"9.9.9","mode":"cloud","log_min_level":"warn"}"#,
        )
    } else if content_length > SERVER_MAX_BATCH_BYTES {
        (413, "Payload Too Large", r#"{"error":"body too large"}"#)
    } else {
        (200, "OK", r#"{"accepted":1}"#)
    };

    let response = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()?;

    let _ = tx.send(Seen {
        path,
        status,
        body_bytes: content_length,
        body: String::from_utf8_lossy(&body).into_owned(),
    });
    Ok(())
}

fn collect_posts(
    rx: &Receiver<Seen>,
    min_entries: usize,
    timeout: Duration,
) -> (Vec<Seen>, Vec<LogEntry>) {
    let deadline = Instant::now() + timeout;
    let mut posts = Vec::new();
    let mut entries = Vec::new();
    while Instant::now() < deadline {
        let wait = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait.min(Duration::from_millis(500))) {
            Ok(seen) => {
                if seen.path == "/v1/cloud/logs" {
                    if seen.status == 200 {
                        if let Ok(batch) = serde_json::from_str::<LogBatch>(&seen.body) {
                            entries.extend(batch.entries);
                        }
                    }
                    posts.push(seen);
                    if entries.len() >= min_entries && min_entries > 0 {
                        while let Ok(more) = rx.recv_timeout(Duration::from_millis(500)) {
                            if more.path == "/v1/cloud/logs" {
                                if more.status == 200 {
                                    if let Ok(b) = serde_json::from_str::<LogBatch>(&more.body) {
                                        entries.extend(b.entries);
                                    }
                                }
                                posts.push(more);
                            }
                        }
                        break;
                    }
                }
            }
            Err(_) => {
                if min_entries == 0 && Instant::now() >= deadline {
                    break;
                }
            }
        }
    }
    (posts, entries)
}

fn contains_steamid64(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 17 {
        return false;
    }
    for w in bytes.windows(17) {
        if w.starts_with(b"7656119") && w.iter().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    false
}

#[test]
fn ai_shadow_respects_diagnostics_toggle_and_chunks_under_server_limit() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let home = tmp.path().join("home");
    let data = tmp.path().join("data");
    let config = tmp.path().join("config");
    let cache = tmp.path().join("cache");
    let xdg_data = home.join(".local/share");
    std::fs::create_dir_all(&xdg_data).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::create_dir_all(&cache).unwrap();

    // `HOARD_PROFILE` isolates prefs and cache on Windows, macOS, and Linux.
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_DATA_HOME", &data);
    std::env::set_var("XDG_CONFIG_HOME", &config);
    std::env::set_var("XDG_CACHE_HOME", &cache);
    std::env::set_var("HOARD_PROFILE", format!("ai-shadow-{}", std::process::id()));
    let _profile = ProfileDirs;

    let (base_url, rx) = spawn_stub();

    // Start with diagnostics OFF.
    let prefs_path = Prefs::default_path().expect("prefs path");
    let mut prefs = Prefs {
        anonymous_telemetry: false,
        ..Default::default()
    };
    prefs.save(&prefs_path).unwrap();

    credentials::set_lent_cloud(Some(CloudLease {
        url: base_url,
        token: "test-jwt".into(),
    }));

    let _ = tracing_subscriber::registry()
        .with(hoard_agent::logship::start())
        .try_init();

    let save_dir = xdg_data.join("openttd").join("save");
    std::fs::create_dir_all(&save_dir).unwrap();
    for i in 0..4 {
        std::fs::write(save_dir.join(format!("slot{i}.sav")), vec![0u8; 16_000]).unwrap();
    }
    let bad_dir = xdg_data.join("openttd").join("save_bak");
    std::fs::create_dir_all(&bad_dir).unwrap();
    for i in 0..115 {
        let d = data.join(format!("studio_{i:03}")).join("Saves");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("data.bin"), vec![0u8; 2048]).unwrap();
    }
    for i in 0..115 {
        let d = config.join(format!("cfg_{i:03}")).join("Saves");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("data.bin"), vec![0u8; 2048]).unwrap();
    }

    let games = vec![DetectedGame {
        slug: "openttd".into(),
        display_name: "OpenTTD".into(),
        found_paths: vec![save_dir.clone()],
        confidence: Confidence::High,
        path_confidences: vec![Confidence::High],
        path_reasons: vec!["exact".into()],
        source: DetectionSource::FilesystemHeuristic,
        steam_app_id: None,
        install_dir: None,
        needs_folder: false,
        steam_cloud: false,
        catalog_exact: vec![save_dir.clone()],
    }];
    let mut saves = HashMap::new();
    saves.insert(
        "s1".to_string(),
        SaveState {
            local_path: save_dir.clone(),
            game_slug: "openttd".into(),
            label: "default".into(),
            last_backup_at: None,
            last_version_num: Some(3),
            paused: false,
            preset: None,
            set_hash: None,
            processes: Vec::new(),
            shared_processes: false,
            allow_device_local: None,
            backup_on_close: None,
        },
    );
    let state = CliState {
        saves,
        ..Default::default()
    };
    let corr = CorrelationStore::default();

    let seen_file = CliConfig::cache_dir().unwrap().join("ai-triage-seen.json");

    // Phase 1: diagnostics OFF -> zero network shipping and zero seen-cache write.
    hoard_agent::ai_triage::observe_detection(Os::Linux, &games, &state, &corr);
    hoard_agent::telemetry::repointed("openttd", &bad_dir, &save_dir);
    let (posts_off, entries_off) = collect_posts(&rx, 0, Duration::from_secs(2));
    assert!(
        posts_off.is_empty(),
        "must not ship anything when diagnostics are off"
    );
    assert!(entries_off.is_empty());
    assert!(!seen_file.exists());

    // Phase 2: turn diagnostics ON -> ships detect + tracked + root_scan + 380 feedback rows,
    // forcing `logship` to split into multiple <= 180 KiB POSTs on every OS.
    prefs.anonymous_telemetry = true;
    prefs.save(&prefs_path).unwrap();

    hoard_agent::ai_triage::observe_detection(Os::Linux, &games, &state, &corr);
    hoard_agent::telemetry::repointed("openttd", &bad_dir, &save_dir);
    for i in 0..380 {
        hoard_agent::ai_triage::observe_feedback("fb_burst", &format!("game-{i}"), &save_dir);
    }

    let min_expected = if cfg!(target_os = "linux") { 630 } else { 384 };
    let (posts_on, entries_on) = collect_posts(&rx, min_expected, Duration::from_secs(25));
    assert!(
        posts_on.len() >= 2,
        "expected burst to split across multiple POSTs, got {}",
        posts_on.len()
    );
    eprintln!(
        "e2e shipped {} POSTs ({:?} bytes), {} total entries",
        posts_on.len(),
        posts_on.iter().map(|p| p.body_bytes).collect::<Vec<_>>(),
        entries_on.len()
    );
    for p in &posts_on {
        assert_eq!(
            p.status, 200,
            "POST exceeded 256 KiB limit ({} bytes)",
            p.body_bytes
        );
        assert!(p.body_bytes <= SERVER_MAX_BATCH_BYTES);
    }

    let shadow_rows: Vec<&LogEntry> = entries_on
        .iter()
        .filter(|e| {
            e.target.as_deref() == Some(TELEMETRY_TARGET)
                && e.fields
                    .as_ref()
                    .and_then(|f| f.get("verdict"))
                    .and_then(|v| v.as_str())
                    == Some("ai_shadow")
        })
        .collect();

    let count_kind = |k: &str| {
        shadow_rows
            .iter()
            .filter(|e| {
                e.fields
                    .as_ref()
                    .and_then(|f| f.get("kind"))
                    .and_then(|v| v.as_str())
                    == Some(k)
            })
            .count()
    };

    assert_eq!(count_kind("detect"), 1);
    assert_eq!(count_kind("tracked"), 1);
    assert_eq!(count_kind("fb_repointed_from"), 1);
    assert_eq!(count_kind("fb_repointed_to"), 1);
    assert_eq!(count_kind("fb_burst"), 380);
    if cfg!(target_os = "linux") {
        assert_eq!(count_kind("root_scan"), 250);
    }

    for row in &shadow_rows {
        let fields = row.fields.as_ref().unwrap();
        assert!(fields.get("slug").is_none());
        assert!(fields.get("game").and_then(|v| v.as_str()).is_some());
        let dv = fields.get("disk_v").and_then(|v| v.as_str()).unwrap();
        assert_eq!(
            dv.split(',').count(),
            hoard_agent::ai_triage::features::DISK_FEATURE_COUNT
        );
    }

    // Phase 3: immediate second sweep for same build_id emits nothing.
    hoard_agent::ai_triage::observe_detection(Os::Linux, &games, &state, &corr);
    let (_, entries_second) = collect_posts(&rx, 0, Duration::from_secs(6));
    let more_shadow = entries_second
        .iter()
        .filter(|e| {
            e.fields
                .as_ref()
                .and_then(|f| f.get("verdict"))
                .and_then(|v| v.as_str())
                == Some("ai_shadow")
        })
        .count();
    assert_eq!(
        more_shadow, 0,
        "second sweep for same build_id must not re-send"
    );
}

/// Runs the real `detect_all` + `ai_triage` + `logship` stack against the host's
/// real filesystem and prefs (Windows, Linux, or macOS), shipping to a local
/// Cloud-compatible stub enforcing the 256 KiB cap and `CLOUD_MIN_RANK` filter.
/// Isolates all writes under a temporary `HOARD_PROFILE` cleaned up on drop.
#[test]
#[ignore]
fn live_host_smoke() {
    // Read host prefs and newest context before switching to the temp profile.
    let real_state_dir = CliConfig::state_dir().expect("host state_dir");
    let real_prefs = Prefs::load(&real_state_dir.join("prefs.json")).unwrap_or_default();
    let user_name = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
        .to_lowercase();

    let mut state = CliState::default();
    let ctx_dir = real_state_dir.join("contexts");
    if let Ok(read) = std::fs::read_dir(&ctx_dir) {
        let mut newest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
        for e in read.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                if let Ok(mt) = e.metadata().and_then(|m| m.modified()) {
                    if newest.as_ref().is_none_or(|(t, _)| mt > *t) {
                        newest = Some((mt, p));
                    }
                }
            }
        }
        if let Some((_, p)) = newest {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                if let Ok(parsed) = serde_json::from_str::<CliState>(&raw) {
                    state.saves = parsed.saves;
                }
            }
        }
    }

    let tmp_cache = tempfile::tempdir().expect("tempdir");
    std::env::set_var("XDG_CACHE_HOME", tmp_cache.path());
    std::env::set_var("HOARD_PROFILE", format!("ai-smoke-{}", std::process::id()));
    let _profile = ProfileDirs;

    let iso_prefs_path = Prefs::default_path().expect("isolated prefs path");
    real_prefs
        .save(&iso_prefs_path)
        .expect("write isolated prefs");

    let (base_url, rx) = spawn_stub();
    credentials::set_lent_cloud(Some(CloudLease {
        url: base_url,
        token: "local-smoke-jwt".into(),
    }));

    let _ = tracing_subscriber::registry()
        .with(hoard_agent::logship::start())
        .try_init();

    let os = Os::current();
    let t0 = Instant::now();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let report = rt
        .block_on(hoard_agent::detection::detect_all(os, &state, |_, _| {}))
        .expect("detect_all");
    let elapsed_ms = t0.elapsed().as_millis();

    let (posts, entries) = collect_posts(&rx, 1, Duration::from_secs(12));
    let (more_posts, more_entries) = collect_posts(&rx, 0, Duration::from_secs(3));
    let mut all_posts = posts;
    all_posts.extend(more_posts);
    let mut all_entries = entries;
    all_entries.extend(more_entries);

    let mut by_kind: HashMap<String, usize> = HashMap::new();
    let mut root_by_dec: HashMap<String, usize> = HashMap::new();
    let mut detect_lines = Vec::new();
    let mut tracked_lines = Vec::new();
    let mut root_tracks = Vec::new();
    let mut root_samples = Vec::new();
    let mut pii_leaks = 0usize;
    let mut steamid_leaks = 0usize;
    let mut server_rejected = 0usize;

    for e in &all_entries {
        if !hoard_core::wire::ships_at(e, hoard_core::wire::CLOUD_MIN_RANK) {
            server_rejected += 1;
        }
        let Some(f) = &e.fields else { continue };
        if f.get("verdict").and_then(|v| v.as_str()) != Some("ai_shadow") {
            continue;
        }
        let kind = f.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
        *by_kind.entry(kind.to_string()).or_default() += 1;
        let game = f.get("game").and_then(|v| v.as_str()).unwrap_or("");
        let canon = f.get("canon").and_then(|v| v.as_str()).unwrap_or("");
        let ai_dec = f.get("ai_dec").and_then(|v| v.as_str()).unwrap_or("");
        let h_act = f.get("h_act").and_then(|v| v.as_str()).unwrap_or("");
        let h_conf = f.get("h_conf").and_then(|v| v.as_str()).unwrap_or("");
        let p_full = f.get("p_full").and_then(|v| v.as_i64()).unwrap_or(-1);
        let p_route = f.get("p_route").and_then(|v| v.as_i64()).unwrap_or(-1);
        let guard = f.get("guard").and_then(|v| v.as_str()).unwrap_or("");

        if !user_name.is_empty() && canon.to_lowercase().contains(&user_name) {
            pii_leaks += 1;
        }
        if contains_steamid64(canon) {
            steamid_leaks += 1;
        }
        let line = format!(
            "  [{kind:9}] {game:38} | h={h_act:9}/{h_conf:6} ai={ai_dec:6} pf={p_full:4} pr={p_route:4} g={guard:28} | {canon}"
        );
        match kind {
            "detect" => detect_lines.push(line),
            "tracked" => tracked_lines.push(line),
            "root_scan" => {
                *root_by_dec.entry(ai_dec.to_string()).or_default() += 1;
                if ai_dec == "track" {
                    root_tracks.push(line.clone());
                }
                if root_samples.len() < 15 {
                    root_samples.push(line);
                }
            }
            _ => {}
        }
    }

    eprintln!(
        "\n=== LIVE HOST SMOKE ({os:?}) ===\ndetect_all: {} games ({} tracked in context) in {} ms",
        report.games.len(),
        state.saves.len(),
        elapsed_ms
    );
    eprintln!(
        "HTTP POSTs to /v1/cloud/logs: {} ({:?} bytes, statuses={:?})",
        all_posts.len(),
        all_posts.iter().map(|p| p.body_bytes).collect::<Vec<_>>(),
        all_posts.iter().map(|p| p.status).collect::<Vec<_>>()
    );
    eprintln!("ai_shadow counts by kind: {:?}", by_kind);
    eprintln!("root_scan decisions: {:?}", root_by_dec);
    eprintln!(
        "server_rejected_below_rank={server_rejected}, username_leaks={pii_leaks}, steamid_leaks={steamid_leaks}"
    );
    eprintln!("\n-- detect rows ({}):", detect_lines.len());
    for l in &detect_lines {
        eprintln!("{l}");
    }
    eprintln!("\n-- tracked rows ({}):", tracked_lines.len());
    for l in &tracked_lines {
        eprintln!("{l}");
    }
    eprintln!("\n-- root_scan TRACK rows ({}):", root_tracks.len());
    for l in &root_tracks {
        eprintln!("{l}");
    }
    eprintln!("\n-- root_scan sample (first 15):");
    for l in &root_samples {
        eprintln!("{l}");
    }

    // Verify immediate second pass sends 0 more ai_shadow rows.
    let t1 = Instant::now();
    let _ = rt
        .block_on(hoard_agent::detection::detect_all(os, &state, |_, _| {}))
        .expect("second detect_all");
    let (_, second_entries) = collect_posts(&rx, 0, Duration::from_secs(3));
    let second_shadow = second_entries
        .iter()
        .filter(|e| {
            e.fields
                .as_ref()
                .and_then(|f| f.get("verdict"))
                .and_then(|v| v.as_str())
                == Some("ai_shadow")
        })
        .count();
    eprintln!(
        "\n-- second detect_all took {} ms, extra ai_shadow rows={second_shadow}",
        t1.elapsed().as_millis()
    );

    assert!(!all_posts.is_empty());
    assert!(all_posts.iter().all(|p| p.status == 200));
    assert_eq!(server_rejected, 0);
    assert_eq!(pii_leaks, 0);
    assert_eq!(steamid_leaks, 0);
    assert_eq!(second_shadow, 0);
    assert!(by_kind.get("detect").copied().unwrap_or(0) > 0);
}
