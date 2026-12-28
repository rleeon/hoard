//! A big save that changes a little goes up the second time as a patch, and
//! comes back byte for byte, with the base on this machine and without it.
//!
//! Loopback servers play Cloud (patches stored as such, the manifest hands out
//! each blob with its base) and self-hosted (patches rebuilt on arrival).

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hoard_agent::api::ApiClient;
use hoard_agent::backup::upload_directory;
use hoard_agent::config::CliConfig;
use hoard_agent::restore::{download_snapshot, RestoreOptions};
use hoard_core::kernel::fileclass::RestoreGate;
use hoard_core::wire::VersionOrigin;
use sha2::{Digest, Sha256};

const SAVE: &str = "8a4a2f1e-0000-4000-8000-0000000000aa";

#[derive(Default)]
struct Cloud {
    base: String,
    v2: bool,
    v3: bool,
    objects: HashMap<String, Vec<u8>>,
    /// sha -> (encoding, base) as the commits declared them.
    blobs: HashMap<String, (Option<String>, Option<String>)>,
    versions: Vec<Vec<(String, String, usize)>>,
    pending: Vec<(String, String, usize)>,
    puts: Vec<(String, usize)>,
    last_manifest_query: Option<String>,
    /// Takes the files a restore lacks and links only those.
    pick: bool,
    /// Went back to a version without it after saying it had it.
    rolled_back: bool,
    /// What each of those requests asked for: what Cloud would charge.
    picked: Vec<Vec<String>>,
    /// Written when the first one arrives: the game saving in the middle.
    on_pick: Option<(PathBuf, Vec<u8>)>,
    /// Named by the last init, on a server that names uploads. The commit has to
    /// give it back, and send nothing to one that doesn't.
    upload_id: Option<i64>,
}

struct Req {
    method: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

type Handler<S> = fn(&Req, &mut S) -> (&'static str, Vec<u8>);

/// A loopback HTTP server over `state`, whose own URL `state` is built with.
fn spawn<S: Send + 'static>(
    state: impl FnOnce(String) -> S,
    handle: Handler<S>,
) -> (String, Arc<Mutex<S>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let shared = Arc::new(Mutex::new(state(base.clone())));
    let s = shared.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let s = s.clone();
            std::thread::spawn(move || {
                let _ = serve(stream, &s, handle);
            });
        }
    });
    (base, shared)
}

fn spawn_cloud() -> (String, Arc<Mutex<Cloud>>) {
    spawn(
        |base| Cloud {
            base,
            ..Default::default()
        },
        handle,
    )
}

fn spawn_cloud_v2() -> (String, Arc<Mutex<Cloud>>) {
    spawn(
        |base| Cloud {
            base,
            v2: true,
            ..Default::default()
        },
        handle,
    )
}

fn spawn_cloud_v3() -> (String, Arc<Mutex<Cloud>>) {
    spawn(
        |base| Cloud {
            base,
            v2: true,
            v3: true,
            ..Default::default()
        },
        handle,
    )
}

fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

fn serve<S>(mut stream: TcpStream, state: &Mutex<S>, handle: Handler<S>) -> std::io::Result<()> {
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
    let (path, query) = raw_target
        .split_once('?')
        .map(|(p, q)| (p.to_string(), q.to_string()))
        .unwrap_or_else(|| (raw_target.to_string(), String::new()));
    let req = Req {
        method,
        path,
        query,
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

fn handle(r: &Req, c: &mut Cloud) -> (&'static str, Vec<u8>) {
    let ok = |v: serde_json::Value| ("200 OK", v.to_string().into_bytes());
    let (method, path, body) = (r.method.as_str(), r.path.as_str(), r.body.as_slice());
    match (method, path) {
        ("GET", "/v1/health") => {
            let mut h = serde_json::json!({
                "status": "ok", "version": "test", "mode": "cloud", "blob_zstd": true, "blob_patch": true
            });
            if c.pick {
                h["manifest_pick"] = true.into();
            }
            if c.v3 {
                h["blob_encodings"] = serde_json::json!([
                    "zstd",
                    "zstd-patch",
                    "zstd-patch-inflated",
                    "zstd-patch-inflated-v2",
                    "lepton-jpeg",
                    "hoard-v3",
                    "hoard-patch-v3"
                ]);
            } else if c.v2 {
                h["blob_encodings"] = serde_json::json!([
                    "zstd",
                    "zstd-patch",
                    "zstd-patch-inflated",
                    "zstd-patch-inflated-v2",
                    "lepton-jpeg"
                ]);
            }
            ok(h)
        }
        ("POST", "/v1/cloud/cas/init") => {
            let req: serde_json::Value = serde_json::from_slice(body).unwrap();
            c.pending = req["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    (
                        f["relative_path"].as_str().unwrap().to_string(),
                        f["sha256"].as_str().unwrap().to_string(),
                        f["size_bytes"].as_u64().unwrap() as usize,
                    )
                })
                .collect();
            let patch_from: HashMap<String, String> = req["patch_from"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| {
                            (
                                p["sha256"].as_str().unwrap().to_string(),
                                p["base"].as_str().unwrap().to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let lepton_shas: HashSet<String> = req["lepton_shas"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let v3_shas: HashSet<String> = req["v3_shas"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let put = |key: &str| serde_json::json!({"method": "PUT", "url": format!("{}/put/{key}", c.base)});
            let missing: Vec<serde_json::Value> = c
                .pending
                .iter()
                .filter(|(_, s, _)| !c.blobs.contains_key(s))
                .map(|(_, s, z)| {
                    let mut m = serde_json::json!({"sha256": s, "size_bytes": z, "upload": put(s)});
                    // Offered only against a base held whole, at keys of its own.
                    if let Some(b) = patch_from
                        .get(s)
                        .filter(|b| matches!(c.blobs.get(*b), Some((_, None))))
                    {
                        let mut p = serde_json::json!({
                            "base": b,
                            "upload": put(&format!("{s}.zp.{b}")),
                            "inflated_upload": put(&format!("{s}.zpi.{b}")),
                        });
                        if c.v2 {
                            p["inflated_v2_upload"] = put(&format!("{s}.zpi2.{b}"));
                        }
                        if c.v3 {
                            p["v3_upload"] = put(&format!("{s}.vp3.{b}"));
                        }
                        m["patch"] = p;
                    }
                    if c.v2 && lepton_shas.contains(s) {
                        m["lepton_upload"] = put(&format!("{s}.lep"));
                    }
                    if c.v3 && v3_shas.contains(s) {
                        m["v3_upload"] = put(&format!("{s}.v3"));
                    }
                    m
                })
                .collect();
            let mut out = serde_json::json!({
                "save_id": SAVE, "version_num": c.versions.len() + 1, "missing": missing,
                "quota": {"plan": "pro", "used_bytes": 0, "limit_bytes": 1u64 << 40},
            });
            c.upload_id = c.v2.then_some(7_000 + c.versions.len() as i64);
            if let Some(id) = c.upload_id {
                out["upload_id"] = id.into();
            }
            ok(out)
        }
        ("PUT", p) if p.starts_with("/put/") => {
            let s = p.trim_start_matches("/put/").to_string();
            c.puts.push((s.clone(), body.len()));
            c.objects.insert(s, body.to_vec());
            ("200 OK", Vec::new())
        }
        ("POST", p) if p.ends_with("/cas/commit") => {
            let req: serde_json::Value = serde_json::from_slice(body).unwrap();
            assert_eq!(req["upload_id"].as_i64(), c.upload_id, "upload_id");
            let list = |k: &str| -> HashSet<String> {
                req[k]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let zstd = list("zstd");
            let lepton = list("lepton");
            let v3 = list("v3");
            let patches: HashMap<String, (String, String)> = req["patches"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| {
                            (
                                p["sha256"].as_str().unwrap().to_string(),
                                (
                                    p["base"].as_str().unwrap().to_string(),
                                    p["encoding"].as_str().unwrap().to_string(),
                                ),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            for (_, s, _) in &c.pending {
                if c.blobs.contains_key(s) {
                    continue;
                }
                let entry = match patches.get(s) {
                    Some((b, e)) => (Some(e.clone()), Some(b.clone())),
                    None if lepton.contains(s) => (Some("lepton-jpeg".to_string()), None),
                    None if v3.contains(s) => (Some("hoard-v3".to_string()), None),
                    None if zstd.contains(s) => (Some("zstd".to_string()), None),
                    None => (None, None),
                };
                c.blobs.insert(s.clone(), entry);
            }
            let v = std::mem::take(&mut c.pending);
            c.versions.push(v);
            ok(
                serde_json::json!({"save_id": SAVE, "version_num": c.versions.len(), "committed": true}),
            )
        }
        ("POST", p) if p.ends_with("/manifest") && c.rolled_back => {
            ("405 Method Not Allowed", Vec::new())
        }
        ("GET" | "POST", p) if p.ends_with("/manifest") => {
            c.last_manifest_query = Some(r.query.clone());
            let want: Option<Vec<String>> = (method == "POST").then(|| {
                let req: serde_json::Value = serde_json::from_slice(body).unwrap();
                serde_json::from_value(req["want"].clone()).unwrap()
            });
            if let Some(want) = &want {
                assert!(c.pick, "asked a server that never offered it");
                c.picked.push(want.clone());
                if let Some((path, bytes)) = c.on_pick.take() {
                    std::fs::write(path, bytes).unwrap();
                }
            }
            let links = want.is_some() || r.query.contains("presign=true");
            let v: usize = p.rsplit('/').nth(1).unwrap().parse().unwrap();
            let files: Vec<serde_json::Value> = c.versions[v - 1]
                .iter()
                .filter(|(_, s, _)| want.as_ref().is_none_or(|w| w.contains(s)))
                .map(|(rel, s, z)| {
                    if !links {
                        return serde_json::json!({
                            "relative_path": rel, "sha256": s, "size_bytes": z, "modified_at": 1_700_000_000,
                        });
                    }
                    let (enc, base) = c.blobs[s].clone();
                    let key = match (&enc, &base) {
                        (Some(e), Some(b)) if e == "hoard-patch-v3" => format!("{s}.vp3.{b}"),
                        (Some(e), Some(b)) if e == "zstd-patch-inflated-v2" => {
                            format!("{s}.zpi2.{b}")
                        }
                        (Some(e), Some(b)) if e == "zstd-patch-inflated" => format!("{s}.zpi.{b}"),
                        (_, Some(b)) => format!("{s}.zp.{b}"),
                        (Some(e), None) if e == "lepton-jpeg" => format!("{s}.lep"),
                        (Some(e), None) if e == "hoard-v3" => format!("{s}.v3"),
                        _ => s.clone(),
                    };
                    let mut f = serde_json::json!({
                        "relative_path": rel, "sha256": s, "size_bytes": z, "modified_at": 1_700_000_000,
                        "download": {"method": "GET", "url": format!("{}/get/{key}", c.base)},
                    });
                    if let Some(e) = enc {
                        f["encoding"] = e.into();
                    }
                    if let Some(b) = base {
                        let b_enc = c.blobs[&b].0.as_deref();
                        let b_key = match b_enc {
                            Some("hoard-v3") => format!("{b}.v3"),
                            Some("lepton-jpeg") => format!("{b}.lep"),
                            _ => b.clone(),
                        };
                        f["base_download"] = serde_json::json!({"method": "GET", "url": format!("{}/get/{b_key}", c.base)});
                        if let Some(be) = b_enc {
                            f["base_encoding"] = be.into();
                        }
                        f["base_sha256"] = b.into();
                    }
                    f
                })
                .collect();
            ok(serde_json::json!({"content_addressed": true, "files": files}))
        }
        ("GET", p) if p.starts_with("/get/") => {
            match c.objects.get(p.trim_start_matches("/get/")) {
                Some(b) => ("200 OK", b.clone()),
                None => ("404 Not Found", Vec::new()),
            }
        }
        _ => ("404 Not Found", b"{}".to_vec()),
    }
}

/// Self-hosted: stores what it gets raw, rebuilding patches against the base
/// it holds, as `routes/cas.rs` does.
#[derive(Default)]
struct SelfHosted {
    v2: bool,
    v3: bool,
    blobs: HashMap<String, Vec<u8>>,
    /// (sha, encoding, base, bytes sent) per PUT.
    puts: Vec<(String, Option<String>, Option<String>, usize)>,
    versions: i64,
    /// Answers every patch with `patch_base_gone`, as if the base was purged
    /// between the init and the PUT.
    lost_bases: bool,
}

fn handle_self_hosted(r: &Req, s: &mut SelfHosted) -> (&'static str, Vec<u8>) {
    let ok = |v: serde_json::Value| ("200 OK", v.to_string().into_bytes());
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/v1/health") => {
            let mut h = serde_json::json!({
                "status": "ok", "version": "test", "cas": true, "blob_zstd": true, "blob_patch": true
            });
            if s.v3 {
                h["blob_encodings"] = serde_json::json!([
                    "zstd",
                    "zstd-patch",
                    "zstd-patch-inflated",
                    "zstd-patch-inflated-v2",
                    "lepton-jpeg",
                    "hoard-v3",
                    "hoard-patch-v3"
                ]);
            } else if s.v2 {
                h["blob_encodings"] = serde_json::json!([
                    "zstd",
                    "zstd-patch",
                    "zstd-patch-inflated",
                    "zstd-patch-inflated-v2",
                    "lepton-jpeg"
                ]);
            }
            ok(h)
        }
        ("POST", p) if p.ends_with("/cas/init") => {
            let req: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let missing: Vec<serde_json::Value> = req["files"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| !s.blobs.contains_key(f["sha256"].as_str().unwrap()))
                .map(|f| serde_json::json!({"sha256": f["sha256"], "size_bytes": f["size_bytes"]}))
                .collect();
            let bases_ok: Vec<&str> = req["bases"]
                .as_array()
                .map(|a| a.iter().filter_map(|b| b.as_str()).collect())
                .unwrap_or_default();
            let bases_ok: Vec<&str> = bases_ok
                .into_iter()
                .filter(|b| s.blobs.contains_key(*b))
                .collect();
            ok(serde_json::json!({
                "upload_id": "u1", "version_num": s.versions + 1, "missing": missing,
                "missing_bytes": 0, "bases_ok": bases_ok,
            }))
        }
        ("PUT", p) if p.starts_with("/v1/cas/blobs/") => {
            let sha_in = p.rsplit('/').next().unwrap().to_string();
            let enc = r.headers.get("x-hoard-blob-encoding").cloned();
            let base = r.headers.get("x-hoard-blob-base").cloned();
            s.puts
                .push((sha_in.clone(), enc.clone(), base.clone(), r.body.len()));
            let raw = match enc.as_deref() {
                Some("zstd-patch") => {
                    let base = base.unwrap_or_default();
                    let Some(b) = s.blobs.get(&base).filter(|_| !s.lost_bases) else {
                        let gone = serde_json::json!({
                            "error": "gone", "code": "patch_base_gone", "base": base
                        });
                        return ("409 Conflict", gone.to_string().into_bytes());
                    };
                    rebuild(b, &r.body)
                }
                Some("zstd-patch-inflated") => {
                    let base = base.unwrap_or_default();
                    let b = s.blobs.get(&base).expect("the test keeps its bases");
                    let (streams, frame) = hoard_deflate::unpack(&r.body).unwrap();
                    let mut reference = Vec::new();
                    hoard_deflate::reference(b, &streams, &mut reference).unwrap();
                    let mut raw = Vec::new();
                    hoard_deflate::deflate(&rebuild(&reference, frame), &mut raw).unwrap();
                    raw
                }
                Some("zstd-patch-inflated-v2") => {
                    let base = base.unwrap_or_default();
                    let b = s.blobs.get(&base).expect("the test keeps its bases");
                    let (streams, frame) = hoard_deflate::unpack(&r.body).unwrap();
                    let mut reference = Vec::new();
                    hoard_deflate::reference_v2(
                        b,
                        &streams,
                        hoard_deflate::MAX_INFLATED_V2,
                        &mut reference,
                    )
                    .unwrap();
                    let mut raw = Vec::new();
                    hoard_deflate::deflate(&rebuild(&reference, frame), &mut raw).unwrap();
                    raw
                }
                Some("hoard-patch-v3") => {
                    let base = base.unwrap_or_default();
                    let b = s.blobs.get(&base).expect("the test keeps its bases");
                    hoard_deflate::v3::apply_v3_patch(b, &r.body, 64 << 20).unwrap()
                }
                Some("hoard-v3") => {
                    hoard_deflate::v3::decode_v3_standalone(&r.body, 64 << 20).unwrap()
                }
                Some("lepton-jpeg") => {
                    hoard_deflate::decode_lepton_jpeg(&r.body, 64 << 20).unwrap()
                }
                Some("zstd") => zstd::decode_all(&r.body[..]).unwrap(),
                _ => r.body.clone(),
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
                "id": "v", "version_num": s.versions, "total_size_bytes": 0, "file_count": 1,
                "is_pinned": false, "created_at": "2026-10-18T00:00:00Z",
            }))
        }
        _ => ("404 Not Found", b"{}".to_vec()),
    }
}

fn rebuild(base: &[u8], patch: &[u8]) -> Vec<u8> {
    use zstd::zstd_safe::{get_frame_content_size, DCtx, DParameter};
    let size = get_frame_content_size(patch).unwrap().unwrap() as usize;
    let mut dctx = DCtx::create();
    dctx.set_parameter(DParameter::WindowLogMax(31)).unwrap();
    dctx.ref_prefix(base).unwrap();
    let mut out = vec![0u8; size];
    let n = dctx.decompress(&mut out[..], patch).unwrap();
    out.truncate(n);
    out
}

/// A zip like a Stellaris save: one deflated entry of text, ~1.6 MB.
fn zip_save(text: &[u8]) -> Vec<u8> {
    use hoard_deflate::testing::{deflated, zip_of};
    zip_of(&[(
        "gamestate",
        8,
        deflated(text, 6, 8, hoard_deflate::Wrap::Raw),
    )])
}

fn gamestate(seed: u64) -> Vec<u8> {
    let mut x = seed;
    let mut out = Vec::with_capacity(5 << 20);
    while out.len() < 5 << 20 {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        out.extend_from_slice(
            format!("fleet={} planet={}\n", x >> 40, (x >> 20) & 0xfff).as_bytes(),
        );
    }
    out
}

/// Compressible like a real save, distinct per seed.
fn save_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed;
    (0..len)
        .map(|i| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            if i % 5 == 0 {
                (x >> 33) as u8
            } else {
                (i / 64 % 256) as u8
            }
        })
        .collect()
}

fn options(tmp: &std::path::Path) -> RestoreOptions {
    RestoreOptions {
        skip_verify: false,
        force: true,
        reuse_from: None,
        leave_in_place: false,
        gate: RestoreGate::permissive(),
        backup_root: Some(tmp.join("kept")),
        staging_root: Some(tmp.join("staging")),
        narrow: None,
    }
}

/// The env is per process: the tests run under one lock, each with its own home.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Only Linux reads the XDG variables. On Windows and macOS the folders come
/// from the system and land in the real AppData or Library, so the profile is
/// what keeps one test's cached bases out of the next, and the guard takes it
/// away afterwards.
fn isolate(home: &std::path::Path) -> Profile {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::set_var("XDG_CACHE_HOME", home.join("cache"));
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::set_var("HOARD_PROFILE", format!("patch-{}-{n}", std::process::id()));
    Profile
}

struct Profile;

impl Drop for Profile {
    fn drop(&mut self) {
        let Ok(pd) = CliConfig::project_dirs() else {
            return;
        };
        for dir in [
            pd.cache_dir(),
            pd.config_dir(),
            pd.data_dir(),
            pd.data_local_dir(),
        ] {
            let _ = std::fs::remove_dir_all(dir);
            // `hoard\hoard-patch-*` on Windows, empty by now.
            #[cfg(windows)]
            if let Some(parent) = dir.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }
}

/// What another machine looks like: none of the bases this one kept.
fn forget_bases() {
    let dir = CliConfig::cache_dir().unwrap();
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => panic!("{}: {e}", dir.display()),
    }
}

async fn backup(
    client: &ApiClient,
    root: &std::path::Path,
    base: Option<i64>,
) -> anyhow::Result<()> {
    upload_directory(
        client,
        SAVE,
        "fallout-4",
        "main",
        root,
        base,
        None,
        VersionOrigin::Automatic,
        |_, _| {},
    )
    .await
    .map(|_| ())
}

#[tokio::test]
async fn a_changed_big_save_goes_up_as_a_patch_and_comes_back() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());

    let (base, cloud) = spawn_cloud();
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("slot.fos");
    let v1 = save_bytes(3 << 20, 7);
    std::fs::write(&file, &v1).unwrap();

    backup(&client, &root, None).await.unwrap();
    assert_eq!(
        cloud.lock().unwrap().blobs[&sha(&v1)].0.as_deref(),
        Some("zstd")
    );

    let mut v2 = v1.clone();
    v2[1_500_000..1_500_200].fill(0x42);
    std::fs::write(&file, &v2).unwrap();
    backup(&client, &root, Some(1)).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&v2)],
            (Some("zstd-patch".to_string()), Some(sha(&v1))),
            "the second copy goes as a patch against the first"
        );
        let key = format!("{}.zp.{}", sha(&v2), sha(&v1));
        let (_, sent) = c.puts.iter().find(|(s, _)| *s == key).unwrap();
        assert!(
            *sent * 20 < v2.len(),
            "{sent} bytes sent for a {} byte file",
            v2.len()
        );
        assert!(
            !c.puts.iter().any(|(s, _)| *s == sha(&v2)),
            "never under the whole blob's key"
        );
    }

    // This machine still has the base.
    let here = home.path().join("restore-here");
    std::fs::create_dir_all(&here).unwrap();
    download_snapshot(&client, SAVE, 2, &here, options(home.path()), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(here.join("slot.fos")).unwrap(), v2);

    // Another machine doesn't: it fetches the base and checks it.
    forget_bases();
    let there = home.path().join("restore-there");
    std::fs::create_dir_all(&there).unwrap();
    download_snapshot(&client, SAVE, 2, &there, options(home.path()), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(there.join("slot.fos")).unwrap(), v2);

    // A base that comes back damaged fails the restore instead of landing junk.
    forget_bases();
    cloud
        .lock()
        .unwrap()
        .objects
        .insert(sha(&v1), zstd::encode_all(&b"not the base"[..], 3).unwrap());
    let broken = home.path().join("restore-broken");
    std::fs::create_dir_all(&broken).unwrap();
    let err = download_snapshot(&client, SAVE, 2, &broken, options(home.path()), |_, _| {})
        .await
        .unwrap_err();
    assert!(format!("{err:#}").contains("base"), "{err:#}");
    assert!(!broken.join("slot.fos").exists());
}

#[tokio::test]
async fn self_hosted_rebuilds_the_patch_and_a_lost_base_goes_whole() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());

    let (base, server) = spawn(|_| SelfHosted::default(), handle_self_hosted);
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("slot.fos");
    let last_put = |sha: &str| {
        let s = server.lock().unwrap();
        let (_, enc, base, sent) = s.puts.iter().rev().find(|p| p.0 == sha).unwrap().clone();
        (enc, base, sent)
    };

    let v1 = save_bytes(3 << 20, 7);
    std::fs::write(&file, &v1).unwrap();
    backup(&client, &root, None).await.unwrap();
    assert_eq!(last_put(&sha(&v1)).0.as_deref(), Some("zstd"));

    let mut v2 = v1.clone();
    v2[1_500_000..1_500_200].fill(0x42);
    std::fs::write(&file, &v2).unwrap();
    backup(&client, &root, Some(1)).await.unwrap();
    let (enc, base, sent) = last_put(&sha(&v2));
    assert_eq!(enc.as_deref(), Some("zstd-patch"));
    assert_eq!(base, Some(sha(&v1)));
    assert!(sent * 20 < v2.len(), "{sent} bytes sent");
    assert_eq!(server.lock().unwrap().blobs[&sha(&v2)], v2, "stored whole");

    // The base goes between init and PUT: that copy fails, and the next one
    // sends the file whole instead of offering the same base again.
    let mut v3 = v2.clone();
    v3[100..300].fill(0x17);
    std::fs::write(&file, &v3).unwrap();
    server.lock().unwrap().lost_bases = true;
    let err = backup(&client, &root, Some(2)).await.unwrap_err();
    assert!(format!("{err:#}").contains("base"), "{err:#}");
    server.lock().unwrap().lost_bases = false;
    backup(&client, &root, Some(2)).await.unwrap();
    let (enc, base, _) = last_put(&sha(&v3));
    assert_eq!((enc.as_deref(), base), (Some("zstd"), None));

    // And what went whole is the next base.
    let mut v4 = v3.clone();
    v4[2_000_000..2_000_050].fill(0x99);
    std::fs::write(&file, &v4).unwrap();
    backup(&client, &root, Some(3)).await.unwrap();
    assert_eq!(last_put(&sha(&v4)).1, Some(sha(&v3)));
}

#[tokio::test]
async fn a_zip_save_goes_up_inflated_and_comes_back() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());

    let (base, cloud) = spawn_cloud();
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("autosave.sav");
    let text = gamestate(3);
    let v1 = zip_save(&text);
    assert!(v1.len() > 1 << 20, "{} bytes", v1.len());
    std::fs::write(&file, &v1).unwrap();
    backup(&client, &root, None).await.unwrap();
    assert_eq!(
        cloud.lock().unwrap().blobs[&sha(&v1)].0,
        None,
        "a zip goes up raw"
    );

    let mut changed = text.clone();
    changed[2_000_000..2_000_300].fill(b'#');
    let v2 = zip_save(&changed);
    std::fs::write(&file, &v2).unwrap();
    backup(&client, &root, Some(1)).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&v2)],
            (Some("zstd-patch-inflated".to_string()), Some(sha(&v1)))
        );
        let key = format!("{}.zpi.{}", sha(&v2), sha(&v1));
        let (_, sent) = c.puts.iter().find(|(s, _)| *s == key).unwrap();
        assert!(*sent * 20 < v2.len(), "{sent} bytes sent for {}", v2.len());
    }

    for (name, keep_cache) in [("here", true), ("there", false)] {
        if !keep_cache {
            forget_bases();
        }
        let dest = home.path().join(name);
        std::fs::create_dir_all(&dest).unwrap();
        download_snapshot(&client, SAVE, 2, &dest, options(home.path()), |_, _| {})
            .await
            .unwrap();
        assert_eq!(
            std::fs::read(dest.join("autosave.sav")).unwrap(),
            v2,
            "{name}"
        );
    }

    // The restore that fetched the base kept it: this machine patches next.
    let mut again = changed.clone();
    again[4_000_000..4_000_100].fill(b'%');
    let v3 = zip_save(&again);
    let there = home.path().join("there");
    std::fs::write(there.join("autosave.sav"), &v3).unwrap();
    backup(&client, &there, Some(2)).await.unwrap();
    assert_eq!(cloud.lock().unwrap().blobs[&sha(&v3)].1, Some(sha(&v1)));
}

#[tokio::test]
async fn self_hosted_rebuilds_an_inflated_patch() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());

    let (base, server) = spawn(|_| SelfHosted::default(), handle_self_hosted);
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("autosave.sav");
    let text = gamestate(5);
    let v1 = zip_save(&text);
    std::fs::write(&file, &v1).unwrap();
    backup(&client, &root, None).await.unwrap();

    let mut changed = text.clone();
    changed[1_000_000..1_000_400].fill(b'@');
    let v2 = zip_save(&changed);
    std::fs::write(&file, &v2).unwrap();
    backup(&client, &root, Some(1)).await.unwrap();
    let s = server.lock().unwrap();
    let (_, enc, base, sent) = s.puts.iter().find(|p| p.0 == sha(&v2)).unwrap();
    assert_eq!(enc.as_deref(), Some("zstd-patch-inflated"));
    assert_eq!(base.as_deref(), Some(sha(&v1).as_str()));
    assert!(sent * 20 < v2.len(), "{sent} bytes sent");
    assert_eq!(s.blobs[&sha(&v2)], v2);
}

fn gzip_save(payload: &[u8]) -> Vec<u8> {
    use hoard_deflate::testing::deflated;
    let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
    out.extend_from_slice(&deflated(payload, 6, 8, hoard_deflate::Wrap::Raw));
    out.extend_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    out
}

#[tokio::test]
async fn v2_cloud_uses_inflated_v2_small_patches_simhash_and_lepton() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    hoard_agent::ai::compress::set_enabled(true);

    let (base, cloud) = spawn_cloud_v2();
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();

    // 1. GZIP save (handled by HDF2), 64 KiB save (under old 1 MiB cutoff), and JPEG screenshot.
    let gz_text = gamestate(9)[..400_000].to_vec();
    let gz1 = gzip_save(&gz_text);
    let small1 = save_bytes(64 * 1024, 21);
    let jpg = include_bytes!("fixtures/sample.jpg").to_vec();
    std::fs::write(root.join("world.sav"), &gz1).unwrap();
    std::fs::write(root.join("slot_alpha.dat"), &small1).unwrap();
    std::fs::write(root.join("thumb.jpg"), &jpg).unwrap();

    backup(&client, &root, None).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&jpg)].0.as_deref(),
            Some("lepton-jpeg"),
            "v2 cloud transcodes JPEG via lepton-jpeg"
        );
        let lep_key = format!("{}.lep", sha(&jpg));
        let (_, lep_sent) = c.puts.iter().find(|(k, _)| *k == lep_key).unwrap();
        assert!(*lep_sent < jpg.len(), "lepton blob must shrink JPEG");
    }

    // 2. Mutate GZIP save + mutate and RENAME the 64 KiB save to a totally new extension (SimHash).
    let mut gz_text2 = gz_text.clone();
    gz_text2[120_000..120_256].fill(b'X');
    let gz2 = gzip_save(&gz_text2);
    std::fs::write(root.join("world.sav"), &gz2).unwrap();

    let mut small2 = vec![0x33u8; 256];
    small2.extend_from_slice(&small1);
    small2[20_000..20_128].fill(0x55);
    std::fs::remove_file(root.join("slot_alpha.dat")).unwrap();
    std::fs::write(root.join("uuid_renamed.slot"), &small2).unwrap();

    backup(&client, &root, Some(1)).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&gz2)],
            (Some("zstd-patch-inflated-v2".to_string()), Some(sha(&gz1))),
            "gzip save goes up as HDF2 (.zpi2.)"
        );
        assert_eq!(
            c.blobs[&sha(&small2)],
            (Some("zstd-patch".to_string()), Some(sha(&small1))),
            "64 KiB renamed save matches base via SimHash and patches"
        );
    }

    // 3. Restore on a clean machine (no local BaseStore) and verify bit-exact equality.
    forget_bases();
    let dest = home.path().join("restore-v2");
    std::fs::create_dir_all(&dest).unwrap();
    download_snapshot(&client, SAVE, 2, &dest, options(home.path()), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(dest.join("world.sav")).unwrap(), gz2);
    assert_eq!(
        std::fs::read(dest.join("uuid_renamed.slot")).unwrap(),
        small2
    );
    assert_eq!(std::fs::read(dest.join("thumb.jpg")).unwrap(), jpg);
    let q = cloud
        .lock()
        .unwrap()
        .last_manifest_query
        .clone()
        .unwrap_or_default();
    assert!(
        q.contains("zstd-patch-inflated-v2") && q.contains("lepton-jpeg"),
        "manifest query must advertise v2 codecs: {q}"
    );

    // 4. Remote kill-switch off: new uploads revert to v1/classic while v2 restores still work.
    hoard_agent::ai::compress::set_enabled(false);
    let mut gz_text3 = gz_text2.clone();
    gz_text3[200_000..200_128].fill(b'Y');
    let gz3 = gzip_save(&gz_text3);
    std::fs::write(dest.join("world.sav"), &gz3).unwrap();
    backup(&client, &dest, Some(2)).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_ne!(
            c.blobs[&sha(&gz3)].0.as_deref(),
            Some("zstd-patch-inflated-v2"),
            "kill-switch disables v2 upload"
        );
    }
    forget_bases();
    let dest_v2_after = home.path().join("restore-v2-killswitch-off");
    std::fs::create_dir_all(&dest_v2_after).unwrap();
    download_snapshot(
        &client,
        SAVE,
        2,
        &dest_v2_after,
        options(home.path()),
        |_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(dest_v2_after.join("world.sav")).unwrap(), gz2);
    assert_eq!(std::fs::read(dest_v2_after.join("thumb.jpg")).unwrap(), jpg);
    hoard_agent::ai::compress::set_enabled(true);
}

#[tokio::test]
async fn v2_self_hosted_rebuilds_inflated_v2_and_lepton() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    hoard_agent::ai::compress::set_enabled(true);

    let (base, server) = spawn(
        |_| SelfHosted {
            v2: true,
            ..Default::default()
        },
        handle_self_hosted,
    );
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save");
    std::fs::create_dir_all(&root).unwrap();

    let gz_text = gamestate(13)[..400_000].to_vec();
    let gz1 = gzip_save(&gz_text);
    let jpg = include_bytes!("fixtures/sample.jpg").to_vec();
    std::fs::write(root.join("world.sav"), &gz1).unwrap();
    std::fs::write(root.join("cover.jpg"), &jpg).unwrap();
    backup(&client, &root, None).await.unwrap();

    let mut gz_text2 = gz_text.clone();
    gz_text2[80_000..80_200].fill(b'Z');
    let gz2 = gzip_save(&gz_text2);
    std::fs::write(root.join("world.sav"), &gz2).unwrap();
    backup(&client, &root, Some(1)).await.unwrap();

    let s = server.lock().unwrap();
    let (_, enc_jpg, _, _) = s.puts.iter().find(|p| p.0 == sha(&jpg)).unwrap();
    assert_eq!(enc_jpg.as_deref(), Some("lepton-jpeg"));
    assert_eq!(s.blobs[&sha(&jpg)], jpg);

    let (_, enc_gz, base_gz, sent_gz) = s.puts.iter().find(|p| p.0 == sha(&gz2)).unwrap();
    assert_eq!(enc_gz.as_deref(), Some("zstd-patch-inflated-v2"));
    assert_eq!(base_gz.as_deref(), Some(sha(&gz1).as_str()));
    assert!(*sent_gz * 8 < gz2.len(), "{sent_gz} vs {}", gz2.len());
    assert_eq!(s.blobs[&sha(&gz2)], gz2);
}

fn make_test_png(width: u32, height: u32, extra_chunk: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut scanlines = Vec::with_capacity(h * (w * 4 + 1));
    let mut s = 0x9e37_79b9u32;
    for y in 0..h {
        // Filter 0 (None) with realistic correlated RGB texture + constant alpha.
        scanlines.push(0);
        for x in 0..w {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((s >> 24) & 7) as u8;
            let g = (((x * 2 + y * 3) & 0xff) as u8).wrapping_add(noise);
            let r = g.wrapping_add(12).wrapping_add(((s >> 16) & 3) as u8);
            let b = g.wrapping_sub(8).wrapping_add(((s >> 8) & 3) as u8);
            scanlines.extend_from_slice(&[r, g, b, 255]);
        }
    }
    let idat = hoard_deflate::testing::deflated(&scanlines, 6, 8, hoard_deflate::Wrap::Zlib);
    fn push_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(ctype);
        out.extend_from_slice(body);
        out.extend_from_slice(&0u32.to_be_bytes());
    }
    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    push_chunk(&mut png, b"IHDR", &ihdr);
    if !extra_chunk.is_empty() {
        push_chunk(&mut png, b"faTh", extra_chunk);
    }
    push_chunk(&mut png, b"IDAT", &idat);
    push_chunk(&mut png, b"IEND", &[]);
    png
}

fn make_struct_save(seed: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(64 * 1024);
    for r in 0u32..2048 {
        data.extend_from_slice(&(seed.wrapping_add(r * 7)).to_le_bytes());
        data.extend_from_slice(&((r as i16).wrapping_mul(3)).to_le_bytes());
        data.extend_from_slice(&[0x10, 0x20]);
        data.extend_from_slice(&((r as u64).wrapping_mul(13)).to_le_bytes());
        data.extend_from_slice(&[0xaa; 16]);
    }
    data
}

#[tokio::test]
async fn v3_cloud_and_self_hosted_roundtrip() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    hoard_agent::ai::compress::set_enabled(true);
    hoard_agent::ai::compress::set_game_active(false);

    let (base, cloud) = spawn_cloud_v3();
    let client = ApiClient::new(&base, "token").unwrap();
    let root = home.path().join("save-v3");
    std::fs::create_dir_all(&root).unwrap();

    // 1. Standalone v3: PNG with ancillary chunk, StructBin table, and dense random blob.
    let extra1 = gamestate(1)[..2_048].to_vec();
    let png1 = make_test_png(160, 120, &extra1);
    let sb1 = make_struct_save(1000);
    let mut x = 0x1122_3344_5566_7788u64;
    let rand1: Vec<u8> = (0..65_536)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            (x >> 33) as u8
        })
        .collect();
    std::fs::write(root.join("card.png"), &png1).unwrap();
    std::fs::write(root.join("table.bin"), &sb1).unwrap();
    std::fs::write(root.join("dense.dat"), &rand1).unwrap();

    backup(&client, &root, None).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&png1)].0.as_deref(),
            Some("hoard-v3"),
            "PNG goes up standalone as hoard-v3"
        );
        assert_eq!(
            c.blobs[&sha(&sb1)].0.as_deref(),
            Some("hoard-v3"),
            "StructBin table goes up standalone as hoard-v3"
        );
    }

    // 2. Mutate all three: PNG ancillary edit, StructBin tweak, and every-5th-byte WholeAdd edit.
    let mut extra2 = extra1.clone();
    extra2[500..600].fill(b'Q');
    let png2 = make_test_png(160, 120, &extra2);
    let mut sb2 = sb1.clone();
    sb2[4096..4128].fill(0x33);
    let mut rand2 = rand1.clone();
    for i in (0..rand2.len()).step_by(5) {
        rand2[i] = rand2[i].wrapping_add(1);
    }
    std::fs::write(root.join("card.png"), &png2).unwrap();
    std::fs::write(root.join("table.bin"), &sb2).unwrap();
    std::fs::write(root.join("dense.dat"), &rand2).unwrap();

    backup(&client, &root, Some(1)).await.unwrap();
    {
        let c = cloud.lock().unwrap();
        assert_eq!(
            c.blobs[&sha(&png2)],
            (Some("hoard-patch-v3".to_string()), Some(sha(&png1))),
            "mutated PNG patches via hoard-patch-v3 against hoard-v3 base"
        );
        assert_eq!(
            c.blobs[&sha(&sb2)],
            (Some("hoard-patch-v3".to_string()), Some(sha(&sb1))),
            "mutated StructBin patches via hoard-patch-v3 against hoard-v3 base"
        );
        assert_eq!(
            c.blobs[&sha(&rand2)],
            (Some("hoard-patch-v3".to_string()), Some(sha(&rand1))),
            "dense every-5th-byte edit patches via hoard-patch-v3 (WholeAdd)"
        );
        let rand_key = format!("{}.vp3.{}", sha(&rand2), sha(&rand1));
        let (_, rand_sent) = c.puts.iter().find(|(k, _)| *k == rand_key).unwrap();
        assert!(
            *rand_sent < 2048,
            "WholeAdd patch for 64 KiB dense tweak should be tiny, got {rand_sent}"
        );
    }

    // 3. Clean-machine restore (empty BaseStore) verifies decoding hoard-v3 bases + hoard-patch-v3.
    forget_bases();
    let dest = home.path().join("restore-v3");
    std::fs::create_dir_all(&dest).unwrap();
    download_snapshot(&client, SAVE, 2, &dest, options(home.path()), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(dest.join("card.png")).unwrap(), png2);
    assert_eq!(std::fs::read(dest.join("table.bin")).unwrap(), sb2);
    assert_eq!(std::fs::read(dest.join("dense.dat")).unwrap(), rand2);

    // Also restore v1 standalone hoard-v3 blobs on a clean machine.
    forget_bases();
    let dest_v1 = home.path().join("restore-v3-v1");
    std::fs::create_dir_all(&dest_v1).unwrap();
    download_snapshot(&client, SAVE, 1, &dest_v1, options(home.path()), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(dest_v1.join("card.png")).unwrap(), png1);
    assert_eq!(std::fs::read(dest_v1.join("table.bin")).unwrap(), sb1);

    // 4. Self-hosted v3 rebuilds both hoard-v3 standalone and hoard-patch-v3 on arrival.
    forget_bases();
    let (sh_base, sh) = spawn(
        |_| SelfHosted {
            v2: true,
            v3: true,
            ..Default::default()
        },
        handle_self_hosted,
    );
    let sh_client = ApiClient::new(&sh_base, "token").unwrap();
    let sh_root = home.path().join("sh-v3");
    std::fs::create_dir_all(&sh_root).unwrap();
    std::fs::write(sh_root.join("card.png"), &png1).unwrap();
    backup(&sh_client, &sh_root, None).await.unwrap();
    std::fs::write(sh_root.join("card.png"), &png2).unwrap();
    backup(&sh_client, &sh_root, Some(1)).await.unwrap();
    let s = sh.lock().unwrap();
    assert_eq!(s.blobs[&sha(&png1)], png1);
    assert_eq!(s.blobs[&sha(&png2)], png2);
    let (_, enc1, _, _) = s.puts.iter().find(|p| p.0 == sha(&png1)).unwrap();
    assert_eq!(enc1.as_deref(), Some("hoard-v3"));
    let (_, enc2, base2, _) = s.puts.iter().find(|p| p.0 == sha(&png2)).unwrap();
    assert_eq!(enc2.as_deref(), Some("hoard-patch-v3"));
    assert_eq!(base2.as_deref(), Some(sha(&png1).as_str()));
}

/// Two versions of a folder of saves, the second with one file changed, and a
/// folder still holding the first.
async fn rotated(
    home: &std::path::Path,
    pick: bool,
) -> (ApiClient, Arc<Mutex<Cloud>>, PathBuf, [Vec<u8>; 4]) {
    let (base, cloud) = spawn_cloud();
    cloud.lock().unwrap().pick = pick;
    let client = ApiClient::new(&base, "token").unwrap();
    let [a, b, old, new] = [1, 2, 3, 4].map(|seed| save_bytes(40_000, seed));
    let src = home.join("source");
    let dest = home.join("dest");
    for dir in [&src, &dest] {
        std::fs::create_dir_all(dir).unwrap();
        for (name, bytes) in [("a.zip", &a), ("b.zip", &b), ("auto.zip", &old)] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
    backup(&client, &src, None).await.unwrap();
    std::fs::write(src.join("auto.zip"), &new).unwrap();
    backup(&client, &src, Some(1)).await.unwrap();
    (client, cloud, dest, [a, b, old, new])
}

async fn pull(client: &ApiClient, dest: &std::path::Path, home: &std::path::Path) {
    let options = RestoreOptions {
        reuse_from: Some(dest.to_path_buf()),
        ..options(home)
    };
    download_snapshot(client, SAVE, 2, dest, options, |_, _| {})
        .await
        .unwrap();
}

/// Cloud charges every link it hands out, so a restore asks only for the file
/// that changed, not for the two it already has.
#[tokio::test]
async fn a_restore_asks_only_for_what_it_lacks() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    let (client, cloud, dest, [a, b, _, new]) = rotated(home.path(), true).await;

    pull(&client, &dest, home.path()).await;
    assert_eq!(cloud.lock().unwrap().picked, [vec![sha(&new)]]);
    for (name, bytes) in [("a.zip", &a), ("b.zip", &b), ("auto.zip", &new)] {
        assert_eq!(&std::fs::read(dest.join(name)).unwrap(), bytes, "{name}");
    }

    // With everything already here it still says so: the server's brake on a
    // looping restore counts these.
    pull(&client, &dest, home.path()).await;
    assert_eq!(cloud.lock().unwrap().picked[1..], [Vec::<String>::new()]);
}

/// The game saves between the look at the folder and the copy: what was going
/// to come from disk is asked for after all, and nothing else.
#[tokio::test]
async fn a_local_copy_gone_bad_is_asked_for_after() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    let (client, cloud, dest, [a, b, _, new]) = rotated(home.path(), true).await;
    let played = save_bytes(40_000, 9);
    cloud.lock().unwrap().on_pick = Some((dest.join("a.zip"), played));

    pull(&client, &dest, home.path()).await;
    assert_eq!(
        cloud.lock().unwrap().picked,
        [vec![sha(&new)], vec![sha(&a)]]
    );
    for (name, bytes) in [("a.zip", &a), ("b.zip", &b), ("auto.zip", &new)] {
        assert_eq!(&std::fs::read(dest.join(name)).unwrap(), bytes, "{name}");
    }
}

/// A server that doesn't offer it is asked the way it always was.
#[tokio::test]
async fn an_older_cloud_is_asked_for_every_link() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    let (client, cloud, dest, [_, _, _, new]) = rotated(home.path(), false).await;

    pull(&client, &dest, home.path()).await;
    let c = cloud.lock().unwrap();
    assert!(c.picked.is_empty());
    assert!(c
        .last_manifest_query
        .as_ref()
        .unwrap()
        .contains("presign=true"));
    drop(c);
    assert_eq!(std::fs::read(dest.join("auto.zip")).unwrap(), new);
}

/// The server is put back to an older version with the client already running,
/// which remembers what the newer one offered. Saves keep arriving.
#[tokio::test]
async fn a_cloud_put_back_to_an_older_version_still_restores() {
    let _env = ENV.lock().await;
    let home = tempfile::tempdir().unwrap();
    let _profile = isolate(home.path());
    let (client, cloud, dest, [a, b, _, new]) = rotated(home.path(), true).await;
    assert!(client.picks_from_manifest().await);
    cloud.lock().unwrap().rolled_back = true;

    pull(&client, &dest, home.path()).await;
    assert!(cloud.lock().unwrap().picked.is_empty());
    for (name, bytes) in [("a.zip", &a), ("b.zip", &b), ("auto.zip", &new)] {
        assert_eq!(&std::fs::read(dest.join(name)).unwrap(), bytes, "{name}");
    }
}
