//! A Cloud upload that was cut short once its photo was already stored. The next
//! attempt is told "already there" (412) for that object, and has to commit it all
//! the same: the server only looks under the encodings it is told about.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use hoard_agent::api::ApiClient;
use hoard_agent::backup::upload_directory;
use hoard_core::wire::VersionOrigin;
use sha2::{Digest, Sha256};

const SAVE: &str = "8a4a2f1e-0000-4000-8000-0000000000cc";

#[derive(Default)]
struct Cloud {
    /// Objects by key: `plain/<sha>` or `lepton/<sha>`.
    stored: Vec<String>,
    commits: u32,
    /// Refuses this many commits after the bytes are in.
    cut: u32,
}

fn handle(method: &str, path: &str, body: &[u8], base: &str, s: &mut Cloud) -> (u16, String) {
    let json = || serde_json::from_slice::<serde_json::Value>(body).unwrap();
    match (method, path) {
        ("GET", "/v1/health") => (
            200,
            serde_json::json!({
                "status": "ok",
                "version": "test",
                "mode": "cloud",
                "cas": true,
                "blob_zstd": true,
                "blob_encodings": ["zstd", "lepton-jpeg"],
            })
            .to_string(),
        ),
        ("POST", "/v1/cloud/cas/init") => {
            let put = |key: String| {
                serde_json::json!({
                    "method": "PUT",
                    "url": format!("{base}/bucket/{key}"),
                    "headers": { "if-none-match": "*" },
                })
            };
            let missing: Vec<_> = json()["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    let sha = f["sha256"].as_str().unwrap();
                    serde_json::json!({
                        "sha256": sha,
                        "size_bytes": f["size_bytes"],
                        "upload": put(format!("plain/{sha}")),
                        "lepton_upload": put(format!("lepton/{sha}")),
                    })
                })
                .collect();
            let out = serde_json::json!({
                "save_id": SAVE,
                "version_num": 1,
                "upload_id": 7,
                "missing": missing,
                "quota": { "plan": "free", "used_bytes": 0, "limit_bytes": 1u64 << 30 },
            });
            (200, out.to_string())
        }
        ("PUT", p) if p.starts_with("/bucket/") => {
            let key = p.trim_start_matches("/bucket/").to_string();
            if s.stored.contains(&key) {
                return (412, String::new());
            }
            s.stored.push(key);
            (200, String::new())
        }
        ("POST", p) if p.ends_with("/cas/commit") => {
            if s.cut > 0 {
                s.cut -= 1;
                return (400, r#"{"error":"cut"}"#.into());
            }
            let told = json();
            let lepton = told["lepton"].as_array().cloned().unwrap_or_default();
            // As `cas_commit` does: one key looked at per blob, the declared one.
            for key in &s.stored {
                let sha = key.rsplit('/').next().unwrap();
                let kind = if lepton.iter().any(|l| l == sha) {
                    "lepton"
                } else {
                    "plain"
                };
                if !s.stored.contains(&format!("{kind}/{sha}")) {
                    let out =
                        serde_json::json!({ "error": format!("blob {sha} was not uploaded") });
                    return (400, out.to_string());
                }
            }
            s.commits += 1;
            let out = serde_json::json!({ "save_id": SAVE, "version_num": 1, "committed": true });
            (200, out.to_string())
        }
        _ => (404, "{}".into()),
    }
}

fn serve(mut stream: TcpStream, base: &str, state: &Mutex<Cloud>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let path = target.split('?').next().unwrap_or_default();
    let (status, out) = handle(method, path, &body, base, &mut state.lock().unwrap());
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
        out.len()
    )
}

#[tokio::test]
async fn a_photo_stored_by_a_cut_upload_goes_in_on_the_next_one() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::new(Mutex::new(Cloud {
        cut: 1,
        ..Cloud::default()
    }));
    let (at, shared) = (base.clone(), state.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = serve(stream, &at, &shared);
        }
    });

    let photo = include_bytes!("fixtures/sample.jpg");
    let sha = hex::encode(Sha256::digest(photo));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shot.jpg"), photo).unwrap();
    let client = ApiClient::new(&base, "tok").unwrap();
    let upload = || {
        upload_directory(
            &client,
            SAVE,
            "factorio",
            "default",
            dir.path(),
            None,
            None,
            VersionOrigin::Manual,
            |_, _| {},
        )
    };

    upload().await.expect_err("the first attempt is cut");
    assert_eq!(state.lock().unwrap().stored, [format!("lepton/{sha}")]);

    upload().await.expect("the next attempt has to go in");
    assert_eq!(state.lock().unwrap().commits, 1);
}
