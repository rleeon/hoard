//! Self-hosted CAS part uploads from `hoard-agent` over real loopback HTTP:
//! blobs over `max_upload_part_bytes` split into bounded parts, smaller blobs
//! stay single-PUT, and transient failures on one part or `complete` retry only
//! that request without re-uploading earlier parts.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use hoard_agent::api::ApiClient;
use hoard_agent::backup::upload_directory;
use hoard_core::wire::VersionOrigin;
use sha2::{Digest, Sha256};

const SAVE: &str = "8a4a2f1e-0000-4000-8000-0000000000bb";

struct Req {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct MockSelfHosted {
    max_part_bytes: u64,
    blobs: HashMap<String, Vec<u8>>,
    parts: HashMap<(String, u32), Vec<u8>>,
    single_puts: Vec<(String, usize)>,
    part_puts: Vec<(String, u32, usize)>,
    complete_calls: Vec<(String, u32, Option<String>)>,
    /// Fail the first upload of this `(sha, part_index)` with 503.
    fail_part_once: Option<(String, u32)>,
    /// Fail the first `complete` of this `sha` with 502 *after* assembling it,
    /// simulating a lost 204 response so the idempotent retry is exercised.
    fail_complete_after_assemble_once: Option<String>,
    versions: i64,
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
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

fn spawn(state: MockSelfHosted) -> (String, Arc<Mutex<MockSelfHosted>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let shared = Arc::new(Mutex::new(state));
    let s = shared.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let s = s.clone();
            std::thread::spawn(move || {
                let _ = serve(stream, &s);
            });
        }
    });
    (base, shared)
}

fn serve(mut stream: TcpStream, state: &Mutex<MockSelfHosted>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let raw_target = parts.next().unwrap_or_default();
    let path = raw_target
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(raw_target)
        .to_string();
    let req = Req {
        method,
        path,
        headers,
        body,
    };
    let (status, out) = handle(&req, &mut state.lock().unwrap());
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        out.len()
    )?;
    stream.write_all(&out)?;
    Ok(())
}

fn handle(r: &Req, s: &mut MockSelfHosted) -> (&'static str, Vec<u8>) {
    let ok = |v: serde_json::Value| ("200 OK", v.to_string().into_bytes());
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/v1/health") => ok(serde_json::json!({
            "status": "ok",
            "version": "test",
            "cas": true,
            "blob_zstd": true,
            "blob_patch": false,
        })),
        ("POST", p) if p.ends_with("/cas/init") => {
            let req: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let missing: Vec<serde_json::Value> = req["files"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| !s.blobs.contains_key(f["sha256"].as_str().unwrap()))
                .map(|f| {
                    serde_json::json!({
                        "sha256": f["sha256"],
                        "size_bytes": f["size_bytes"],
                    })
                })
                .collect();
            ok(serde_json::json!({
                "upload_id": "u1",
                "version_num": s.versions + 1,
                "missing": missing,
                "missing_bytes": 0,
                "bases_ok": [],
                "max_upload_part_bytes": s.max_part_bytes,
            }))
        }
        ("PUT", p) if p.contains("/parts/") => {
            // /v1/cas/blobs/{upload_id}/{sha}/parts/{index}
            let segs: Vec<&str> = p.split('/').collect();
            let sha_in = segs[5].to_string();
            let index: u32 = segs[7].parse().unwrap();
            assert!(
                (r.body.len() as u64) <= s.max_part_bytes,
                "part {index} exceeded limit: {} > {}",
                r.body.len(),
                s.max_part_bytes
            );
            s.part_puts.push((sha_in.clone(), index, r.body.len()));
            if s.fail_part_once.as_ref() == Some(&(sha_in.clone(), index)) {
                s.fail_part_once = None;
                return ("503 Service Unavailable", b"{}".to_vec());
            }
            s.parts.insert((sha_in, index), r.body.clone());
            ("204 No Content", Vec::new())
        }
        ("POST", p) if p.ends_with("/complete") => {
            // /v1/cas/blobs/{upload_id}/{sha}/complete
            let segs: Vec<&str> = p.split('/').collect();
            let sha_in = segs[5].to_string();
            let req: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let count = req["parts"].as_u64().unwrap() as u32;
            let enc = req["encoding"].as_str().map(str::to_string);
            s.complete_calls.push((sha_in.clone(), count, enc.clone()));

            if s.blobs.contains_key(&sha_in) {
                return ("204 No Content", Vec::new());
            }

            let mut joined = Vec::new();
            for i in 0..count {
                let Some(part) = s.parts.remove(&(sha_in.clone(), i)) else {
                    return ("400 Bad Request", b"{\"error\":\"missing part\"}".to_vec());
                };
                joined.extend_from_slice(&part);
            }
            let raw = match enc.as_deref() {
                Some("zstd") => zstd::decode_all(&joined[..]).unwrap(),
                None => joined,
                other => panic!("unexpected encoding {other:?}"),
            };
            if sha(&raw) != sha_in {
                return ("400 Bad Request", b"{\"error\":\"sha mismatch\"}".to_vec());
            }
            s.blobs.insert(sha_in.clone(), raw);
            if s.fail_complete_after_assemble_once.as_deref() == Some(sha_in.as_str()) {
                s.fail_complete_after_assemble_once = None;
                return ("502 Bad Gateway", b"{}".to_vec());
            }
            ("204 No Content", Vec::new())
        }
        ("PUT", p) if p.starts_with("/v1/cas/blobs/") => {
            let sha_in = p.rsplit('/').next().unwrap().to_string();
            assert!(
                (r.body.len() as u64) <= s.max_part_bytes,
                "single PUT exceeded limit: {} > {}",
                r.body.len(),
                s.max_part_bytes
            );
            let enc = r.headers.get("x-hoard-blob-encoding").map(String::as_str);
            s.single_puts.push((sha_in.clone(), r.body.len()));
            let raw = match enc {
                Some("zstd") => zstd::decode_all(&r.body[..]).unwrap(),
                None => r.body.clone(),
                other => panic!("unexpected encoding {other:?}"),
            };
            if sha(&raw) != sha_in {
                return ("400 Bad Request", b"{}".to_vec());
            }
            s.blobs.insert(sha_in, raw);
            ("204 No Content", Vec::new())
        }
        ("POST", p) if p.ends_with("/cas/commit") => {
            s.versions += 1;
            ok(serde_json::json!({
                "id": "v",
                "version_num": s.versions,
                "total_size_bytes": 0,
                "file_count": 1,
                "is_pinned": false,
                "created_at": "2026-12-20T00:00:00Z",
            }))
        }
        _ => ("404 Not Found", b"{}".to_vec()),
    }
}

#[tokio::test]
async fn agent_splits_raw_blob_keeps_small_single_put_and_retries_part() {
    let raw_big = pseudo_random(180 * 1024, 123);
    let small = pseudo_random(20 * 1024, 456);
    let raw_sha = sha(&raw_big);
    let small_sha = sha(&small);

    let (base, state) = spawn(MockSelfHosted {
        max_part_bytes: 64 * 1024,
        blobs: HashMap::new(),
        parts: HashMap::new(),
        single_puts: Vec::new(),
        part_puts: Vec::new(),
        complete_calls: Vec::new(),
        fail_part_once: Some((raw_sha.clone(), 1)),
        fail_complete_after_assemble_once: Some(raw_sha.clone()),
        versions: 0,
    });

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("big.bin"), &raw_big).unwrap();
    std::fs::write(dir.path().join("small.bin"), &small).unwrap();

    let client = ApiClient::new(&base, "tok").unwrap();
    let seen_progress = Arc::new(Mutex::new(Vec::<(u64, u64)>::new()));
    let prog_ref = seen_progress.clone();
    let out = upload_directory(
        &client,
        SAVE,
        "factorio",
        "default",
        dir.path(),
        None,
        None,
        VersionOrigin::Manual,
        move |done, total| {
            prog_ref.lock().unwrap().push((done, total));
        },
    )
    .await
    .expect("chunked upload should succeed");
    assert_eq!(out.snapshot.version_num, 1);

    let st = state.lock().unwrap();
    assert_eq!(st.blobs.get(&raw_sha), Some(&raw_big));
    assert_eq!(st.blobs.get(&small_sha), Some(&small));

    // Small file stayed on the single-PUT path.
    assert_eq!(st.single_puts.len(), 1);
    assert_eq!(st.single_puts[0].0, small_sha);

    // Big file sent 3 parts, retrying only part 1 (never part 0 or 2).
    let indices: Vec<u32> = st
        .part_puts
        .iter()
        .filter(|(s, _, _)| s == &raw_sha)
        .map(|(_, idx, _)| *idx)
        .collect();
    assert_eq!(indices, vec![0, 1, 1, 2]);

    // `complete` was retried after the simulated lost 204 and succeeded.
    assert_eq!(st.complete_calls.len(), 2);
    assert_eq!(st.complete_calls[0], (raw_sha.clone(), 3, None));

    let prog = seen_progress.lock().unwrap();
    let last = *prog.last().unwrap();
    assert_eq!(last.0, last.1);
}

#[tokio::test]
async fn agent_splits_zstd_payload_when_compressed_size_exceeds_part_limit() {
    // Mix structured + noisy blocks so zstd shrinks it enough to be chosen, yet
    // the compressed stream still spans multiple 32 KiB parts.
    let mut mixed = Vec::new();
    for i in 0u64..8 {
        mixed.extend_from_slice(&b"structured-save-header-repeat\n".repeat(400));
        mixed.extend_from_slice(&pseudo_random(12 * 1024, 1000 + i));
    }
    let expected_sha = sha(&mixed);

    let (base, state) = spawn(MockSelfHosted {
        max_part_bytes: 32 * 1024,
        blobs: HashMap::new(),
        parts: HashMap::new(),
        single_puts: Vec::new(),
        part_puts: Vec::new(),
        complete_calls: Vec::new(),
        fail_part_once: None,
        fail_complete_after_assemble_once: None,
        versions: 0,
    });

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("world.sav"), &mixed).unwrap();

    let client = ApiClient::new(&base, "tok").unwrap();
    let out = upload_directory(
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
    .await
    .expect("compressed chunked upload should succeed");
    assert_eq!(out.snapshot.version_num, 1);

    let st = state.lock().unwrap();
    assert_eq!(st.blobs.get(&expected_sha), Some(&mixed));
    assert!(st.single_puts.is_empty());
    assert!(st.part_puts.len() >= 2, "expected multiple zstd parts");
    assert_eq!(st.complete_calls.len(), 1);
    assert_eq!(st.complete_calls[0].2.as_deref(), Some("zstd"));
}
