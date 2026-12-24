//! The admin panel's functions, over the API.
//!
//! `tools/admin-dashboard.html` used to call them through Supabase's REST layer
//! (`/rest/v1/rpc/...`), which only reaches a database Supabase hosts. This does
//! what that layer did: open a transaction, put the caller's verified JWT
//! claims in the session, call the function. Who may read stays decided inside
//! each function, `auth.uid()` against the admin's id and 42501 otherwise, so
//! nothing here knows who the admin is and no id ends up in public code.

use crate::cloud::{auth::CloudUser, errors::CloudError, state::CloudState};
use axum::{
    extract::{Extension, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

const FUNCTIONS: [&str; 6] = [
    "admin_metrics",
    "admin_metrics_extra",
    "admin_metrics_screen",
    "admin_feedback",
    "admin_product_events",
    "admin_ai",
];

// ---- metrics cache
//
// `admin_metrics()` averaged 4.9 minutes in early December (six calls, the
// longest 10.8), holding one of the pool's six connections and most of the
// machine's one CPU throughout. The panel calls it on every open and again on
// a timeout, so the same numbers were being worked out side by side. Now one
// computation per function and caller runs at a time, and its answer serves
// for a few minutes. Feedback and events are cheap and get acted on, so they
// always come fresh.

const FRESH_FOR: Duration = Duration::from_secs(5 * 60);

type Slot = Arc<tokio::sync::Mutex<Option<(Instant, String)>>>;

/// Keyed by caller as well: a function decides inside who may read it, so an
/// answer only ever goes back to whoever it was computed for.
static RESULTS: LazyLock<Mutex<HashMap<(Uuid, &'static str), Slot>>> =
    LazyLock::new(Default::default);

fn slot(user_id: Uuid, func: &'static str) -> Slot {
    RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((user_id, func))
        .or_default()
        .clone()
}

fn json_response(json: String, age: Duration) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (header::AGE, age.as_secs().to_string()),
        ],
        json,
    )
        .into_response()
}

/// `POST /v1/admin/rpc/{name}`. Errors keep the SQLSTATE in `code` the way the
/// REST layer did, because the panel tells a timeout (57014, worth a retry)
/// from a refusal by reading it.
pub async fn rpc(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Path(name): Path<String>,
) -> Result<Response, CloudError> {
    let Some(&func) = FUNCTIONS.iter().find(|f| **f == name) else {
        return Err(CloudError::NotFound("no such function"));
    };
    let slot = func
        .starts_with("admin_metrics")
        .then(|| slot(user.user_id, func));
    let mut held = match &slot {
        Some(s) => Some(s.lock().await),
        None => None,
    };
    if let Some(Some((at, json))) = held.as_deref() {
        if at.elapsed() < FRESH_FOR {
            return Ok(json_response(json.clone(), at.elapsed()));
        }
    }
    match call_as(&state.pool, user.user_id, func).await {
        Ok(json) => {
            if let Some(held) = held.as_deref_mut() {
                *held = Some((Instant::now(), json.clone()));
            }
            Ok(json_response(json, Duration::ZERO))
        }
        Err(e) => match e.as_database_error().and_then(|d| d.code()).as_deref() {
            Some("42501") => Err(CloudError::Forbidden("not authorized")),
            Some("57014") => Ok((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "statement timeout", "code": "57014" })),
            )
                .into_response()),
            _ => Err(e.into()),
        },
    }
}

/// Call `public.<func>()` as `user_id`. `func` is never taken from a request:
/// the route checks it against [`FUNCTIONS`] first.
#[doc(hidden)]
pub async fn call_as(pool: &PgPool, user_id: Uuid, func: &str) -> Result<String, sqlx::Error> {
    let mut tx = begin_as(pool, user_id).await?;
    let json: String = sqlx::query_scalar(&format!("SELECT public.{func}()::text"))
        .fetch_one(&mut *tx)
        .await?;
    tx.rollback().await?;
    Ok(json)
}

async fn begin_as(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    // `true` makes the setting local to this transaction. The connection goes
    // back to a pool the rest of the server shares, and no other query should
    // ever run as somebody.
    let claims = serde_json::json!({ "sub": user_id, "role": "authenticated" }).to_string();
    sqlx::query("SELECT set_config('request.jwt.claims', $1, true)")
        .bind(&claims)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

// ---- answers about what the local AI models decided

#[derive(serde::Deserialize)]
pub struct AiAnswer {
    pub subject: String,
    /// `None` takes the answer back.
    pub answer: Option<String>,
}

/// `POST /v1/admin/ai/answer`. Written down for the score and for training; it
/// changes nothing on anybody's machine.
pub async fn ai_answer(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Json(req): Json<AiAnswer>,
) -> Result<StatusCode, CloudError> {
    if !matches!(req.answer.as_deref(), None | Some("yes" | "no" | "unsure")) {
        return Err(CloudError::BadRequest("no such answer".into()));
    }
    match answer_as(
        &state.pool,
        user.user_id,
        &req.subject,
        req.answer.as_deref(),
    )
    .await
    {
        Ok(true) => Ok(StatusCode::NO_CONTENT),
        Ok(false) => Err(CloudError::NotFound("no such decision")),
        Err(e) => match e.as_database_error().and_then(|d| d.code()).as_deref() {
            Some("42501") => Err(CloudError::Forbidden("not authorized")),
            _ => Err(e.into()),
        },
    }
}

#[doc(hidden)]
pub async fn answer_as(
    pool: &PgPool,
    user_id: Uuid,
    subject: &str,
    answer: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let mut tx = begin_as(pool, user_id).await?;
    let found: bool = sqlx::query_scalar("SELECT public.admin_ai_answer($1, $2)")
        .bind(subject)
        .bind(answer)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(found)
}
