//! Where each machine keeps each save: `/v1/device-saves`, the same routes and
//! bodies as self-hosted (`crate::routes::device_saves`).

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    Extension,
};
use hoard_core::wire::{
    SavePlaceOut, SavePlacesIn, SavePlacesOut, SavePlacesQuery, SAVE_PLACES_MAX,
};
use uuid::Uuid;

use crate::cloud::auth::CloudUser;
use crate::cloud::errors::CloudError;
use crate::cloud::state::CloudState;
use crate::routes::device_saves::acceptable;

fn fingerprint(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-hoard-device-fp")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// PUT /v1/device-saves. A machine that is not linked to the account is refused
/// so that it tries again later: linking it is `GET /v1/me`'s business, plan
/// allowance included.
pub async fn report(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    headers: HeaderMap,
    Json(body): Json<SavePlacesIn>,
) -> Result<StatusCode, CloudError> {
    if body.saves.len() > SAVE_PLACES_MAX || body.gone.len() > SAVE_PLACES_MAX {
        return Err(CloudError::BadRequest(
            "too many saves in one report".to_string(),
        ));
    }
    if let Some(fp) = fingerprint(&headers) {
        if !record(&state.pool, user.user_id, fp, &body).await? {
            return Err(CloudError::NotFound("this device is not linked"));
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

/// False when the account has no such machine. Public for the tests, which drive
/// it against a real Postgres.
pub async fn record(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    fingerprint: &str,
    body: &SavePlacesIn,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let device: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM devices WHERE user_id = $1 AND fingerprint = $2")
            .bind(user_id)
            .bind(fingerprint)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(device) = device else {
        return Ok(false);
    };

    if body.reset {
        sqlx::query("DELETE FROM device_saves WHERE device_id = $1")
            .bind(device)
            .execute(&mut *tx)
            .await?;
    } else if !body.gone.is_empty() {
        sqlx::query("DELETE FROM device_saves WHERE device_id = $1 AND save_id = ANY($2)")
            .bind(device)
            .bind(&body.gone)
            .execute(&mut *tx)
            .await?;
    }

    let places: Vec<_> = body.saves.iter().filter(|p| acceptable(p)).collect();
    if !places.is_empty() {
        let column = |f: fn(&hoard_core::wire::SavePlace) -> &str| -> Vec<String> {
            places.iter().map(|p| f(p).to_string()).collect()
        };
        // One statement for the whole report. Each save is found by its id or, if
        // the server never saw that id, by its game and label; one it has never
        // seen at all matches nothing and waits for the report after its first
        // upload. `DISTINCT ON` because two rows of a report can land on the same
        // save, which `ON CONFLICT` refuses to touch twice.
        sqlx::query(
            "INSERT INTO device_saves AS d (device_id, save_id, path, version_num)
             SELECT DISTINCT ON (s.id) $1, s.id, r.path, r.version_num
               FROM unnest($3::text[], $4::text[], $5::text[], $6::text[], $7::bigint[])
                    AS r(save_id, game_slug, label, path, version_num)
               CROSS JOIN LATERAL (
                   SELECT id FROM saves
                    WHERE user_id = $2
                      AND (id = r.save_id OR (game_slug = r.game_slug AND label = r.label))
                    ORDER BY id = r.save_id DESC LIMIT 1
               ) s
              ORDER BY s.id, s.id = r.save_id DESC
             ON CONFLICT (device_id, save_id) DO UPDATE
                SET path = EXCLUDED.path, version_num = EXCLUDED.version_num
              WHERE (d.path, d.version_num)
                    IS DISTINCT FROM (EXCLUDED.path, EXCLUDED.version_num)",
        )
        .bind(device)
        .bind(user_id)
        .bind(column(|p| &p.save_id))
        .bind(column(|p| &p.game_slug))
        .bind(column(|p| &p.label))
        .bind(column(|p| &p.path))
        .bind(places.iter().map(|p| p.version_num).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// GET /v1/device-saves: the account's other machines that keep this save.
pub async fn others(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    headers: HeaderMap,
    Query(q): Query<SavePlacesQuery>,
) -> Result<Json<SavePlacesOut>, CloudError> {
    let fp = fingerprint(&headers).unwrap_or("");
    let places = kept_elsewhere(&state.pool, user.user_id, fp, &q).await?;
    Ok(Json(SavePlacesOut { places }))
}

/// Public for the tests, like [`record`].
pub async fn kept_elsewhere(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    fingerprint: &str,
    q: &SavePlacesQuery,
) -> Result<Vec<SavePlaceOut>, sqlx::Error> {
    type Row = (
        Uuid,
        String,
        Option<String>,
        Option<String>,
        String,
        Option<i64>,
        Option<time::OffsetDateTime>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.id, d.device_name, d.device_kind, d.os, p.path, p.version_num, v.created_at
           FROM device_saves p
           JOIN devices d ON d.id = p.device_id
           LEFT JOIN save_versions v
                  ON v.save_id = p.save_id AND v.version_num = p.version_num
          WHERE d.user_id = $1 AND d.fingerprint <> $2
            AND p.save_id = (SELECT id FROM saves
                              WHERE user_id = $1
                                AND (id = $3 OR (game_slug = $4 AND label = $5))
                              ORDER BY id = $3 DESC LIMIT 1)
          ORDER BY p.version_num DESC NULLS LAST, d.device_name",
    )
    .bind(user_id)
    .bind(fingerprint)
    .bind(&q.save_id)
    .bind(&q.game_slug)
    .bind(&q.label)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, device_name, device_kind, os, path, version_num, at)| SavePlaceOut {
                device_id: id.to_string(),
                device_name,
                device_kind,
                os,
                path,
                version_num,
                version_at: at.and_then(|t| {
                    t.format(&time::format_description::well_known::Rfc3339)
                        .ok()
                }),
            },
        )
        .collect())
}
