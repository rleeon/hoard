//! Where each machine keeps each save: `/v1/device-saves`.
//!
//! The agent of a machine reports its folders and the version it holds; the game's
//! page on another machine asks for them. Outside `/v1/devices/` because that tree
//! has a parameter in the same place and axum 0.7 panics on the clash.

use axum::{
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    response::Json,
};
use hoard_core::wire::{
    SavePlace, SavePlaceOut, SavePlacesIn, SavePlacesOut, SavePlacesQuery, SAVE_PLACES_MAX,
    SAVE_PLACE_PATH_MAX,
};
use sqlx::Row;
use std::sync::Arc;

use crate::auth::AuthUser;
use crate::routes::devices::{header, register};
use crate::routes::health::ServerState;
use crate::routes::snapshots::internal_logged;

type ApiError = (StatusCode, Json<serde_json::Value>);

/// Is it something to store? Shared with cloud.
pub fn acceptable(place: &SavePlace) -> bool {
    !place.path.trim().is_empty() && place.path.chars().count() <= SAVE_PLACE_PATH_MAX
}

// ---- PUT /v1/device-saves

pub async fn report(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Json(body): Json<SavePlacesIn>,
) -> Result<StatusCode, ApiError> {
    let Some(fp) = header(&headers, "x-hoard-device-fp") else {
        return Ok(StatusCode::NO_CONTENT);
    };
    if body.saves.len() > SAVE_PLACES_MAX || body.gone.len() > SAVE_PLACES_MAX {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "too many saves in one report" })),
        ));
    }
    let user_id = user.user_id.to_string();
    let failed = |e| internal_logged("recording where a device keeps its saves", e);

    // The first report can arrive before the first heartbeat.
    register(&state.pool, &user_id, &headers)
        .await
        .map_err(failed)?;
    // Read before the transaction, which has to open with a write: one that reads
    // first is refused, not queued, when another machine writes in between.
    let device_id: String =
        sqlx::query_scalar("SELECT id FROM devices WHERE user_id = ? AND fingerprint = ?")
            .bind(&user_id)
            .bind(fp)
            .fetch_one(&state.pool)
            .await
            .map_err(failed)?;
    let mut tx = state.pool.begin().await.map_err(failed)?;

    if body.reset {
        sqlx::query("DELETE FROM device_saves WHERE device_id = ?")
            .bind(&device_id)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    for id in &body.gone {
        sqlx::query("DELETE FROM device_saves WHERE device_id = ? AND save_id = ?")
            .bind(&device_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    for place in body.saves.iter().filter(|p| acceptable(p)) {
        // A save the server has never seen matches nothing and is left for the
        // report that follows its first upload.
        sqlx::query(
            "INSERT INTO device_saves (device_id, save_id, path, version_num)
             SELECT ?, id, ?, ? FROM saves
              WHERE user_id = ? AND (id = ? OR (game_slug = ? AND label = ?))
              ORDER BY id = ? DESC LIMIT 1
             ON CONFLICT(device_id, save_id) DO UPDATE SET
                 path = excluded.path, version_num = excluded.version_num",
        )
        .bind(&device_id)
        .bind(&place.path)
        .bind(place.version_num)
        .bind(&user_id)
        .bind(&place.save_id)
        .bind(&place.game_slug)
        .bind(&place.label)
        .bind(&place.save_id)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    }
    tx.commit().await.map_err(failed)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- GET /v1/device-saves

pub async fn others(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Query(q): Query<SavePlacesQuery>,
) -> Result<Json<SavePlacesOut>, ApiError> {
    let rows = sqlx::query(
        "SELECT d.id, d.device_name, d.device_kind, d.os, p.path, p.version_num,
                v.created_at AS version_at
           FROM device_saves p
           JOIN devices d ON d.id = p.device_id
           LEFT JOIN snapshots v ON v.save_id = p.save_id AND v.version_num = p.version_num
          WHERE d.user_id = ?1 AND d.fingerprint <> ?2
            AND p.save_id = (SELECT id FROM saves
                              WHERE user_id = ?1
                                AND (id = ?3 OR (game_slug = ?4 AND label = ?5))
                              ORDER BY id = ?3 DESC LIMIT 1)
          ORDER BY p.version_num DESC NULLS LAST, d.device_name",
    )
    .bind(user.user_id.to_string())
    .bind(header(&headers, "x-hoard-device-fp").unwrap_or(""))
    .bind(&q.save_id)
    .bind(&q.game_slug)
    .bind(&q.label)
    .fetch_all(&state.pool)
    .await
    .map_err(|e| internal_logged("listing where a save is kept", e))?;

    let places = rows
        .into_iter()
        .map(|r| SavePlaceOut {
            device_id: r.get("id"),
            device_name: r.get("device_name"),
            device_kind: r.get("device_kind"),
            os: r.get("os"),
            path: r.get("path"),
            version_num: r.get("version_num"),
            version_at: r.get("version_at"),
        })
        .collect();
    Ok(Json(SavePlacesOut { places }))
}
