//! A second way into Hoard One's blob bucket, for machines that cannot open a
//! connection to R2's S3 endpoint.
//!
//! Some ISPs stop routing the two anycast addresses
//! `*.r2.cloudflarestorage.com` resolves to (172.64.66.1 and 172.64.190.1) for
//! hours at a time, while every other Cloudflare address keeps working. On
//! 22-11-2026, 15 of the 244 users on 1.3.0 had hit it at least once and three
//! of them for days on end; one could neither upload a Factorio autosave nor
//! pull the version another device had pushed. The presigned URL was fine. The
//! route was what was missing.
//!
//! So the same request goes to a Worker on `blobs.hoard.services`, which sits on
//! ordinary Cloudflare addresses, and the Worker forwards it to R2 from inside
//! Cloudflare. R2 checks the signature exactly as if the request had come
//! straight, so the server signs nothing new and its accounting does not move.
//!
//! The relay is the exception, never a second path. It opens only after a
//! direct connect to R2 has failed, stays open for [`WINDOW`] so the rest of that
//! sync doesn't sit through the same dead connect once per file, and then
//! closes, so the next sync tries R2 first again. Worker requests are spent only
//! while R2 is really out of reach.
//!
//! Cloudflare refuses a request body over 100 MB, so a blob bigger than
//! [`PART_BYTES`] goes up in parts: the Worker checks the presigned PUT's
//! signature itself and assembles the object with R2's multipart API. The
//! Worker's source is in `deploy/blob-relay/`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use bytes::Bytes;
use futures::channel::mpsc;
use futures::{SinkExt, Stream, StreamExt};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;

use super::{storage_transport_error, PutOutcome};

/// Only this host is ever relayed. A self-hosted server can presign against
/// its own bucket, R2 included, and those URLs must never reach our Worker.
const R2_ORIGIN: &str = "https://3364c6f8c665ce3d09e18aea67d076b5.r2.cloudflarestorage.com";
const RELAY_ORIGIN: &str = "https://blobs.hoard.services";

pub(super) const WINDOW: Duration = Duration::from_secs(5 * 60);

/// R2 wants every part but the last to be the same size, and Cloudflare cuts
/// a request body at 100 MB.
pub(super) const PART_BYTES: u64 = 64 * 1024 * 1024;

/// The attempt that just failed could not reach R2 and the relay is open now:
/// running it again goes through the Worker. Attached as context so the upload
/// loop can tell this apart from an unreachable endpoint that has nowhere else
/// to go.
#[derive(Debug, Clone, Copy)]
pub struct RelayOpened;

impl std::fmt::Display for RelayOpened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("storage unreachable, the next attempt goes through the relay")
    }
}

/// Did this attempt fail only because it went to R2 before the relay opened?
pub fn relay_opened(e: &anyhow::Error) -> bool {
    // anyhow finds a context value through any contexts added on top of it.
    e.downcast_ref::<RelayOpened>().is_some()
}

/// Where relayed requests go and whether they should right now. Shared by
/// every clone of an `ApiClient`, so one failed connect switches the whole
/// sync over, not just the task that saw it.
#[derive(Debug, Clone)]
pub(super) struct Relay {
    r2_origin: Arc<str>,
    relay_origin: Arc<str>,
    open_until_ms: Arc<AtomicU64>,
}

impl Default for Relay {
    fn default() -> Self {
        Self::new(R2_ORIGIN, RELAY_ORIGIN)
    }
}

fn now_ms() -> u64 {
    static BASE: OnceLock<Instant> = OnceLock::new();
    // +1 so that a window stored as 0 is closed even in the first millisecond.
    BASE.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

impl Relay {
    pub(super) fn new(r2_origin: &str, relay_origin: &str) -> Self {
        Self {
            r2_origin: r2_origin.into(),
            relay_origin: relay_origin.into(),
            open_until_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    /// The same URL pointed at the Worker, byte for byte past the origin,
    /// because the signature covers the path and the query exactly as they
    /// are. `None` for anything that isn't Hoard One's bucket.
    pub(super) fn url_for(&self, url: &str) -> Option<String> {
        let rest = url.strip_prefix(&*self.r2_origin)?;
        rest.starts_with('/')
            .then(|| format!("{}{rest}", self.relay_origin))
    }

    pub(super) fn is_open(&self) -> bool {
        now_ms() < self.open_until_ms.load(Ordering::Relaxed)
    }

    /// Opens the window if this error says R2 couldn't be reached. Logs the
    /// switch once per window rather than once per blob.
    pub(super) fn open_on(&self, e: &anyhow::Error) -> bool {
        let Some((host, reason)) = e.chain().find_map(|c| match c.downcast_ref() {
            Some(super::ApiError::StorageUnreachable { host, reason }) => Some((host, reason)),
            _ => None,
        }) else {
            return false;
        };
        let was_open = self.is_open();
        self.open_until_ms
            .store(now_ms() + WINDOW.as_millis() as u64, Ordering::Relaxed);
        if !was_open {
            tracing::warn!(
                %host,
                %reason,
                window_secs = WINDOW.as_secs(),
                "storage: R2 unreachable, relaying blobs through blobs.hoard.services"
            );
        }
        true
    }

    #[cfg(test)]
    pub(super) fn close(&self) {
        self.open_until_ms.store(0, Ordering::Relaxed);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    upload_id: String,
}

#[derive(Deserialize)]
struct UploadedPart {
    etag: String,
}

fn op_url(base: &Url, pairs: &[(&str, &str)]) -> Url {
    let mut url = base.clone();
    {
        let mut q = url.query_pairs_mut();
        for (k, v) in pairs {
            q.append_pair(k, v);
        }
    }
    url
}

async fn ok_or_bail(what: &str, resp: reqwest::Response) -> Result<reqwest::Response> {
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let text: String = text.chars().take(300).collect();
    bail!("relay {what} failed ({status}): {text}")
}

/// Upload a body bigger than one request can carry through Cloudflare, as
/// consecutive parts of `part_bytes` through the Worker's multipart operations.
///
/// The body is never held whole, nor a whole part: each part streams from the
/// same source through a small channel, so the hashing wrapper the caller put
/// around the file still sees every byte in order.
pub(super) async fn put_in_parts<S>(
    http: &Client,
    relay_url: &str,
    signed: &BTreeMap<String, String>,
    body: S,
    len: u64,
    part_bytes: u64,
) -> Result<PutOutcome>
where
    S: Stream<Item = std::io::Result<Bytes>> + Send + 'static,
{
    let base = Url::parse(relay_url).context("relay url")?;
    // The Worker checks the link's signature on every operation, and the
    // headers signed into it are part of that signature.
    let send = |mut req: reqwest::RequestBuilder| async move {
        for (name, value) in signed {
            req = req.header(name.as_str(), value.as_str());
        }
        req.send()
            .await
            .map_err(|e| storage_transport_error(relay_url, e))
    };
    let already_there = |resp: &reqwest::Response| {
        !signed.is_empty() && resp.status() == StatusCode::PRECONDITION_FAILED
    };

    let resp = send(http.post(op_url(&base, &[("relay-mpu", "create")]))).await?;
    if already_there(&resp) {
        return Ok(PutOutcome::AlreadyStored);
    }
    let created: Created = ok_or_bail("create", resp)
        .await?
        .json()
        .await
        .context("relay create: bad answer")?;
    let upload_id = created.upload_id;

    let uploaded = async {
        let mut src = Box::pin(body);
        let mut carry: Option<Bytes> = None;
        let mut parts = Vec::new();
        let mut sent = 0u64;
        let mut number = 1u32;
        while sent < len {
            let this_part = part_bytes.min(len - sent);
            let url = op_url(
                &base,
                &[
                    ("relay-mpu", "part"),
                    ("uploadId", &upload_id),
                    ("partNumber", &number.to_string()),
                ],
            );
            let (tx, rx) = mpsc::channel::<std::io::Result<Bytes>>(4);
            let request = send(
                http.put(url)
                    .header(reqwest::header::CONTENT_LENGTH, this_part)
                    .body(reqwest::Body::wrap_stream(rx)),
            );
            let (resp, pumped) = futures::join!(request, pump(&mut src, &mut carry, this_part, tx));
            // A source that failed (unreadable file, a sha that stopped
            // matching) explains the failed request better than the request
            // does.
            pumped?;
            let part: UploadedPart = ok_or_bail("part", resp?)
                .await?
                .json()
                .await
                .context("relay part: bad answer")?;
            parts.push(serde_json::json!({ "partNumber": number, "etag": part.etag }));
            sent += this_part;
            number += 1;
        }
        let resp = send(
            http.post(op_url(
                &base,
                &[("relay-mpu", "complete"), ("uploadId", &upload_id)],
            ))
            .json(&serde_json::json!({ "parts": parts })),
        )
        .await?;
        // Another upload got there while ours was in parts; the Worker has
        // already dropped ours.
        if already_there(&resp) {
            return Ok(PutOutcome::AlreadyStored);
        }
        ok_or_bail("complete", resp).await?;
        Ok::<_, anyhow::Error>(PutOutcome::Stored)
    }
    .await;

    if uploaded.is_err() {
        // Best effort: R2 also drops unfinished uploads on its own after a week.
        let _ = send(http.delete(op_url(
            &base,
            &[("relay-mpu", "abort"), ("uploadId", &upload_id)],
        )))
        .await;
    }
    uploaded
}

/// Move exactly `want` bytes from `src` into one part's channel, splitting the
/// chunk that straddles the boundary and keeping its tail for the next part.
async fn pump<S>(
    src: &mut S,
    carry: &mut Option<Bytes>,
    mut want: u64,
    mut tx: mpsc::Sender<std::io::Result<Bytes>>,
) -> Result<()>
where
    S: Stream<Item = std::io::Result<Bytes>> + Unpin,
{
    while want > 0 {
        let mut chunk = match carry.take() {
            Some(c) => c,
            None => match src.next().await {
                Some(Ok(c)) => c,
                Some(Err(e)) => {
                    let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                    return Err(anyhow!(e).context("reading the blob for the relay"));
                }
                None => {
                    let _ = tx
                        .send(Err(std::io::Error::other("blob ended early")))
                        .await;
                    bail!("blob ended {want} bytes short of its length");
                }
            },
        };
        if chunk.is_empty() {
            continue;
        }
        let take = (chunk.len() as u64).min(want) as usize;
        if take < chunk.len() {
            *carry = Some(chunk.split_off(take));
        }
        want -= take as u64;
        if tx.send(Ok(chunk)).await.is_err() {
            // The request gave up first; its error is the one worth reporting.
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const R2: &str = "https://3364c6f8c665ce3d09e18aea67d076b5.r2.cloudflarestorage.com";

    #[test]
    fn only_hoard_ones_bucket_is_relayed() {
        let relay = Relay::default();
        let url = format!(
            "{R2}/hoard/blobs/u/ab/abc.zp.def?x-id=PutObject&X-Amz-Signature=f%2B0"
        );
        assert_eq!(
            relay.url_for(&url).as_deref(),
            Some(
                "https://blobs.hoard.services/hoard/blobs/u/ab/abc.zp.def\
                 ?x-id=PutObject&X-Amz-Signature=f%2B0"
            )
        );
        for other in [
            "http://3364c6f8c665ce3d09e18aea67d076b5.r2.cloudflarestorage.com/b/k",
            "https://3364c6f8c665ce3d09e18aea67d076b5.r2.cloudflarestorage.com.evil.net/b/k",
            "https://3364c6f8c665ce3d09e18aea67d076b5.r2.cloudflarestorage.com:443/b/k",
            "https://0000.r2.cloudflarestorage.com/b/k",
            "https://api.hoard.services/v1/cloud/blob/token",
            "https://minio.home.lan/bucket/key",
        ] {
            assert_eq!(relay.url_for(other), None, "{other}");
        }
    }

    #[test]
    fn window_opens_only_on_unreachable_and_is_shared() {
        let relay = Relay::default();
        let clone = relay.clone();
        assert!(!relay.open_on(&anyhow!("storage upload failed (403)")));
        assert!(!clone.is_open());
        let unreachable = anyhow!(super::super::ApiError::StorageUnreachable {
            host: "r2".into(),
            reason: "timed out".into(),
        })
        .context("uploading save.zip");
        assert!(relay.open_on(&unreachable));
        assert!(clone.is_open());
        clone.close();
        assert!(!relay.is_open());
    }

    async fn split(input: &[u8], chunk: usize, part: u64) -> Result<Vec<Vec<u8>>> {
        let chunks: Vec<std::io::Result<Bytes>> = input
            .chunks(chunk)
            .map(|c| Ok(Bytes::copy_from_slice(c)))
            .collect();
        let mut src = futures::stream::iter(chunks);
        let mut carry = None;
        let mut parts = Vec::new();
        let mut left = input.len() as u64;
        while left > 0 {
            let want = part.min(left);
            let (tx, rx) = mpsc::channel(4);
            let collect = rx
                .map(|r: std::io::Result<Bytes>| r.map(|b| b.to_vec()))
                .collect::<Vec<_>>();
            let (got, pumped) = futures::join!(collect, pump(&mut src, &mut carry, want, tx));
            pumped?;
            let bytes: Vec<u8> = got
                .into_iter()
                .collect::<std::io::Result<Vec<_>>>()?
                .concat();
            assert_eq!(bytes.len() as u64, want);
            parts.push(bytes);
            left -= want;
        }
        Ok(parts)
    }

    #[tokio::test]
    async fn parts_split_on_exact_boundaries() {
        let input: Vec<u8> = (0..100u8).collect();
        let parts = split(&input, 7, 30).await.unwrap();
        let sizes: Vec<usize> = parts.iter().map(Vec::len).collect();
        assert_eq!(sizes, [30, 30, 30, 10]);
        assert_eq!(parts.concat(), input);

        let parts = split(&input, 50, 50).await.unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts.concat(), input);
    }

    #[tokio::test]
    async fn a_short_source_fails_the_part() {
        let mut src = futures::stream::iter(vec![Ok(Bytes::from_static(b"abc"))]);
        let mut carry = None;
        let (tx, rx) = mpsc::channel(4);
        let collect = rx.collect::<Vec<_>>();
        let (got, pumped) = futures::join!(collect, pump(&mut src, &mut carry, 10, tx));
        assert!(pumped.is_err());
        assert!(got.last().is_some_and(|r| r.is_err()));
    }

    #[test]
    fn the_marker_survives_the_callers_context() {
        let e = anyhow!("connect")
            .context(RelayOpened)
            .context("uploading a.sav");
        assert!(relay_opened(&e));
        assert!(!relay_opened(
            &anyhow!("connect").context("uploading a.sav")
        ));
    }

    // ---- against a fake relay

    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[derive(Debug, Clone)]
    struct Seen {
        method: String,
        target: String,
        head: String,
        body: Vec<u8>,
    }

    type Log = Arc<Mutex<Vec<Seen>>>;

    /// A one-request-per-connection HTTP/1.1 server, enough for reqwest with a
    /// known Content-Length.
    async fn fake_relay(
        respond: impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static,
    ) -> (String, Log) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let log: Log = Arc::default();
        let respond = Arc::new(respond);
        let seen_log = log.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let (log, respond) = (seen_log.clone(), respond.clone());
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 8192];
                    let head_end = loop {
                        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break i + 4;
                        }
                        match sock.read(&mut tmp).await {
                            Ok(n) if n > 0 => buf.extend_from_slice(&tmp[..n]),
                            _ => return,
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                    let mut lines = head.lines();
                    let mut first = lines.next().unwrap_or_default().split(' ');
                    let method = first.next().unwrap_or_default().to_string();
                    let target = first.next().unwrap_or_default().to_string();
                    let len = lines
                        .filter_map(|l| l.split_once(':'))
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    let mut body = buf[head_end..].to_vec();
                    while body.len() < len {
                        match sock.read(&mut tmp).await {
                            Ok(n) if n > 0 => body.extend_from_slice(&tmp[..n]),
                            _ => break,
                        }
                    }
                    let seen = Seen {
                        method,
                        target,
                        head: head.to_ascii_lowercase(),
                        body,
                    };
                    let (status, text) = respond(&seen);
                    log.lock().unwrap().push(seen);
                    let resp = format!(
                        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                        text.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.shutdown().await;
                });
            }
        });
        (origin, log)
    }

    /// An origin nothing listens on: connecting is refused straight away.
    async fn dead_origin() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        origin
    }

    fn client_between(dead: &str, relay: &str) -> super::super::ApiClient {
        let mut client = super::super::ApiClient::new("http://127.0.0.1:9", "t").unwrap();
        client.relay = Relay::new(dead, relay);
        client
    }

    fn presigned(method: &str, url: String) -> super::super::PresignedUrl {
        super::super::PresignedUrl {
            method: method.into(),
            url,
            expires_in_secs: 3600,
            headers: Default::default(),
        }
    }

    fn body_of(bytes: &'static [u8]) -> impl Stream<Item = std::io::Result<Bytes>> + Send {
        futures::stream::iter(bytes.chunks(3).map(|c| Ok(Bytes::from_static(c))))
    }

    #[tokio::test]
    async fn a_get_that_cant_connect_goes_through_the_relay_at_once() {
        let dead = dead_origin().await;
        let (relay, log) = fake_relay(|_| (200, "blob".into())).await;
        let client = client_between(&dead, &relay);

        let url = presigned(
            "GET",
            format!("{dead}/bucket/blobs/u/ab/abc?X-Amz-Signature=s%2B1"),
        );
        let resp = client.get_presigned(&url).await.unwrap();
        assert_eq!(resp.text().await.unwrap(), "blob");
        assert!(client.relay.is_open());
        let seen = log.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, "GET");
        assert_eq!(
            seen[0].target,
            "/bucket/blobs/u/ab/abc?X-Amz-Signature=s%2B1"
        );

        // A clone, as another task of the same sync would hold, skips R2.
        let resp = client.clone().get_presigned(&url).await.unwrap();
        assert_eq!(resp.text().await.unwrap(), "blob");
        assert_eq!(log.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_put_that_cant_connect_asks_for_a_retry_that_is_relayed() {
        let dead = dead_origin().await;
        let (relay, log) = fake_relay(|_| (200, String::new())).await;
        let client = client_between(&dead, &relay);
        let url = presigned("PUT", format!("{dead}/bucket/key?sig=1"));

        let first = client.put_presigned(&url, body_of(b"save bytes"), 10).await;
        let err = first.unwrap_err();
        assert!(relay_opened(&err), "{err:#}");
        assert!(log.lock().unwrap().is_empty());

        client
            .put_presigned(&url, body_of(b"save bytes"), 10)
            .await
            .unwrap();
        let seen = log.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            (seen[0].method.as_str(), seen[0].body.as_slice()),
            ("PUT", &b"save bytes"[..])
        );
    }

    #[tokio::test]
    async fn a_put_outside_the_bucket_is_never_relayed() {
        let dead = dead_origin().await;
        let (relay, log) = fake_relay(|_| (200, String::new())).await;
        let client = client_between("https://r2.invalid", &relay);
        let url = presigned("PUT", format!("{dead}/bucket/key?sig=1"));

        let err = client
            .put_presigned(&url, body_of(b"x"), 1)
            .await
            .unwrap_err();
        assert!(!relay_opened(&err));
        assert!(!client.relay.is_open());
        assert!(log.lock().unwrap().is_empty());
    }

    fn multipart_answers(fail_part: Option<&'static str>) -> impl Fn(&Seen) -> (u16, String) {
        move |s: &Seen| {
            let q = s.target.split_once('?').map(|(_, q)| q).unwrap_or_default();
            let param = |k: &str| {
                q.split('&')
                    .filter_map(|kv| kv.split_once('='))
                    .find(|(name, _)| *name == k)
                    .map(|(_, v)| v.to_string())
            };
            match param("relay-mpu").as_deref() {
                Some("create") => (200, r#"{"uploadId":"up 1"}"#.into()),
                Some("part") => {
                    let n = param("partNumber").unwrap_or_default();
                    if Some(n.as_str()) == fail_part {
                        (500, "boom".into())
                    } else {
                        (200, format!(r#"{{"etag":"e{n}"}}"#))
                    }
                }
                Some("complete") => (200, "{}".into()),
                Some("abort") => (204, String::new()),
                _ => (400, "unexpected".into()),
            }
        }
    }

    #[tokio::test]
    async fn a_big_blob_goes_up_in_parts() {
        let (relay, log) = fake_relay(multipart_answers(None)).await;
        let http = Client::new();
        let data: &'static [u8] = b"0123456789abcdefghijKLMNO";
        let unsigned = BTreeMap::new();
        let url = format!("{relay}/bucket/key?sig=1");
        let outcome = put_in_parts(&http, &url, &unsigned, body_of(data), 25, 10)
            .await
            .unwrap();
        assert_eq!(outcome, PutOutcome::Stored);

        let seen = log.lock().unwrap().clone();
        let ops: Vec<(&str, usize)> = seen
            .iter()
            .map(|s| (s.method.as_str(), s.body.len()))
            .collect();
        assert_eq!(ops[0], ("POST", 0));
        assert_eq!(&ops[1..4], &[("PUT", 10), ("PUT", 10), ("PUT", 5)]);
        assert_eq!(ops[4].0, "POST");
        let parts: Vec<u8> = seen[1..4].iter().flat_map(|s| s.body.clone()).collect();
        assert_eq!(parts, data);
        assert!(seen[1]
            .target
            .starts_with("/bucket/key?sig=1&relay-mpu=part&uploadId=up+1"));
        let done: serde_json::Value = serde_json::from_slice(&seen[4].body).unwrap();
        assert_eq!(
            done,
            serde_json::json!({ "parts": [
                { "partNumber": 1, "etag": "e1" },
                { "partNumber": 2, "etag": "e2" },
                { "partNumber": 3, "etag": "e3" },
            ]})
        );
    }

    #[tokio::test]
    async fn a_failed_part_aborts_the_upload() {
        let (relay, log) = fake_relay(multipart_answers(Some("2"))).await;
        let http = Client::new();
        let err = put_in_parts(
            &http,
            &format!("{relay}/bucket/key?sig=1"),
            &BTreeMap::new(),
            body_of(b"0123456789abcdefghijKLMNO"),
            25,
            10,
        )
        .await
        .unwrap_err();
        assert!(format!("{err:#}").contains("500"), "{err:#}");
        let last = log.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last.method, "DELETE");
        assert!(last.target.contains("relay-mpu=abort"));
    }

    fn conditional() -> BTreeMap<String, String> {
        BTreeMap::from([("if-none-match".to_string(), "*".to_string())])
    }

    #[tokio::test]
    async fn a_relayed_conditional_put_carries_its_headers_and_reads_412_as_stored() {
        let (relay, log) = fake_relay(|_| (412, String::new())).await;
        let client = client_between("https://r2.invalid", &relay);
        client
            .relay
            .open_until_ms
            .store(u64::MAX, Ordering::Relaxed);
        let mut url = presigned("PUT", "https://r2.invalid/bucket/key?sig=1".into());
        url.headers = conditional();

        let outcome = client
            .put_presigned(&url, body_of(b"abc"), 3)
            .await
            .unwrap();
        assert_eq!(outcome, PutOutcome::AlreadyStored);
        assert!(log.lock().unwrap()[0].head.contains("if-none-match: *"));
    }

    #[tokio::test]
    async fn signed_headers_ride_every_part_and_a_taken_key_stops_at_create() {
        let (relay, log) = fake_relay(multipart_answers(None)).await;
        let http = Client::new();
        let data: &'static [u8] = b"0123456789abcdefghijKLMNO";
        let url = format!("{relay}/bucket/key?sig=1");
        put_in_parts(&http, &url, &conditional(), body_of(data), 25, 10)
            .await
            .unwrap();
        let seen = log.lock().unwrap().clone();
        assert_eq!(seen.len(), 5);
        assert!(seen.iter().all(|s| s.head.contains("if-none-match: *")));

        let (relay, log) = fake_relay(|_| (412, String::new())).await;
        let url = format!("{relay}/bucket/key?sig=1");
        let outcome = put_in_parts(&http, &url, &conditional(), body_of(data), 25, 10)
            .await
            .unwrap();
        assert_eq!(outcome, PutOutcome::AlreadyStored);
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_source_that_refuses_its_last_bytes_fails_the_upload() {
        let (relay, log) = fake_relay(multipart_answers(None)).await;
        let http = Client::new();
        let body = futures::stream::iter(vec![
            Ok(Bytes::from_static(b"0123456789")),
            Ok(Bytes::from_static(b"abcde")),
            Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the file changed while it was being uploaded",
            )),
        ]);
        let url = format!("{relay}/bucket/key?sig=1");
        let err = put_in_parts(&http, &url, &BTreeMap::new(), body, 25, 10)
            .await
            .unwrap_err();
        assert!(format!("{err:#}").contains("the file changed"), "{err:#}");
        let seen = log.lock().unwrap().clone();
        assert!(!seen.iter().any(|s| s.target.contains("relay-mpu=complete")));
        assert!(seen.last().unwrap().target.contains("relay-mpu=abort"));
    }

    /// A route that is down rather than refused: the connect has to give up on
    /// its own. Needs a network that drops packets to TEST-NET-1, so it is run
    /// by hand.
    #[tokio::test]
    #[ignore]
    async fn a_silent_route_gives_up_after_the_connect_timeout() {
        let client = client_between("http://192.0.2.1", "http://127.0.0.1:9");
        let started = Instant::now();
        let err = client
            .get_presigned(&presigned("GET", "http://192.0.2.1/b/k".into()))
            .await
            .unwrap_err();
        assert!(
            err.chain().any(|c| matches!(
                c.downcast_ref(),
                Some(super::super::ApiError::StorageUnreachable { .. })
            )),
            "{err:#}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "{:?}",
            started.elapsed()
        );
    }
}
