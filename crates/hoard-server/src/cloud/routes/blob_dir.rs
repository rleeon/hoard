//! `/v1/cloud/obj/{token}`: the bucket's side of the links
//! [`crate::cloud::blob_dir`] mints. Public, because the token is the whole
//! credential, as a signature is in an R2 link.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::TryStreamExt;
use tokio_util::io::{ReaderStream, StreamReader};

use crate::cloud::blob_dir::{Grant, Method, Write, MAX_PUT_BYTES};
use crate::cloud::state::CloudState;

fn grant(state: &CloudState, token: &str, method: Method) -> Result<Grant, StatusCode> {
    let dir = state.storage.dir().ok_or(StatusCode::NOT_FOUND)?;
    match dir.verify(token) {
        Some(g) if g.method == method => Ok(g),
        _ => Err(StatusCode::FORBIDDEN),
    }
}

pub async fn get(
    State(state): State<CloudState>,
    Path(token): Path<String>,
) -> Result<Response, StatusCode> {
    let g = grant(&state, &token, Method::Get)?;
    let dir = state.storage.dir().ok_or(StatusCode::NOT_FOUND)?;
    let opened = dir.open_object(&g.key).await.map_err(|e| {
        tracing::warn!(error = %e, key = %g.key, "blob dir: open failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if let Some((file, len)) = opened {
        return Ok(octets(
            Body::from_stream(ReaderStream::with_capacity(file, 256 * 1024)),
            len,
        ));
    }
    // Not copied across yet. Streamed from R2 through here rather than sent
    // there by a redirect, which would skip the client's relay for networks
    // that cannot reach R2. Without R2 the folder was the only place to look.
    let Some(r2) = state.storage.r2() else {
        return Err(StatusCode::NOT_FOUND);
    };
    let len = match r2.head(&g.key).await {
        Ok(Some(len)) => len,
        Ok(None) => return Err(StatusCode::NOT_FOUND),
        Err(e) => {
            tracing::warn!(error = %e, key = %g.key, "blob dir: R2 head failed");
            return Err(StatusCode::BAD_GATEWAY);
        }
    };
    let reader = r2.get_reader(&g.key).await.map_err(|e| {
        tracing::warn!(error = %e, key = %g.key, "blob dir: R2 get failed");
        StatusCode::BAD_GATEWAY
    })?;
    Ok(octets(
        Body::from_stream(ReaderStream::new(reader)),
        len.max(0) as u64,
    ))
}

fn octets(body: Body, len: u64) -> Response {
    let mut resp = body.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    resp.headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    resp
}

/// Answers as a bucket would where the client reads the answer: 412 for an
/// object a conditional link may not replace, any other failure as a status
/// the upload loop retries.
pub async fn put(
    State(state): State<CloudState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<StatusCode, StatusCode> {
    let g = grant(&state, &token, Method::Put)?;
    let dir = state.storage.dir().ok_or(StatusCode::NOT_FOUND)?;
    let len: u64 = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or(StatusCode::LENGTH_REQUIRED)?;
    if len > MAX_PUT_BYTES {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let reader = StreamReader::new(body.into_data_stream().map_err(std::io::Error::other));
    match dir.write(&g.key, reader, g.only_if_absent, Some(len)).await {
        Ok(Write::Stored(_)) => Ok(StatusCode::OK),
        Ok(Write::AlreadyThere) => Err(StatusCode::PRECONDITION_FAILED),
        // The client's side broke off, not ours: a 4xx keeps it out of the
        // incident count.
        Ok(Write::WrongLength(_) | Write::ReadFailed(_)) => Err(StatusCode::BAD_REQUEST),
        Err(e) => {
            tracing::warn!(error = %e, key = %g.key, "blob dir: write failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
