//! The name and the pictures picked for each game: `/v1/game-looks`, the same routes
//! and bodies as self-hosted (`crate::routes::game_looks`).

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
    Extension,
};
use hoard_core::wire::{GameLook, GameLooksIn, GameLooksOut, GameLooksQuery, GAME_LOOKS_MAX};
use uuid::Uuid;

use crate::cloud::auth::CloudUser;
use crate::cloud::errors::CloudError;
use crate::cloud::state::CloudState;
use crate::routes::events::Push;
use crate::routes::game_looks::{acceptable, answer, now_ms, LOOKS_PER_USER, OVERLAP_MS};

/// PUT /v1/game-looks
pub async fn put(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Json(body): Json<GameLooksIn>,
) -> Result<StatusCode, CloudError> {
    if body.looks.len() > GAME_LOOKS_MAX {
        return Err(CloudError::BadRequest(
            "too many changes in one request".to_string(),
        ));
    }
    if record(&state.pool, user.user_id, acceptable(body.looks)).await? > 0 {
        state.events.publish(user.user_id, Push::Looks);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// How many of `looks` were news. Public for the tests, which drive it against a real
/// Postgres.
pub async fn record(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    looks: Vec<GameLook>,
) -> Result<u64, sqlx::Error> {
    if looks.is_empty() {
        return Ok(0);
    }
    let slugs: Vec<_> = looks.iter().map(|l| l.game_slug.clone()).collect();
    let fields: Vec<_> = looks.iter().map(|l| l.field.as_str().to_string()).collect();
    let values: Vec<_> = looks.into_iter().map(|l| l.value).collect();
    let done = sqlx::query(
        "INSERT INTO game_looks AS g (user_id, game_slug, field, value, changed_at)
         SELECT $1, r.game_slug, r.field, r.value, $5
           FROM unnest($2::text[], $3::text[], $4::text[]) AS r(game_slug, field, value)
          WHERE (SELECT count(*) FROM game_looks WHERE user_id = $1) < $6
             OR EXISTS (SELECT 1 FROM game_looks o
                         WHERE o.user_id = $1 AND o.game_slug = r.game_slug
                           AND o.field = r.field)
         ON CONFLICT (user_id, game_slug, field) DO UPDATE
            SET value = EXCLUDED.value, changed_at = EXCLUDED.changed_at
          WHERE g.value IS DISTINCT FROM EXCLUDED.value",
    )
    .bind(user_id)
    .bind(slugs)
    .bind(fields)
    .bind(values)
    .bind(now_ms())
    .bind(LOOKS_PER_USER)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// GET /v1/game-looks
pub async fn get(
    State(state): State<CloudState>,
    Extension(user): Extension<CloudUser>,
    Query(q): Query<GameLooksQuery>,
) -> Result<Json<GameLooksOut>, CloudError> {
    Ok(Json(changed(&state.pool, user.user_id, q.since).await?))
}

/// Public for the tests, like [`record`].
pub async fn changed(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    since: i64,
) -> Result<GameLooksOut, sqlx::Error> {
    let rows: Vec<(String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT game_slug, field, value, changed_at FROM game_looks
          WHERE user_id = $1 AND changed_at >= $2 ORDER BY changed_at",
    )
    .bind(user_id)
    .bind(since.saturating_sub(OVERLAP_MS))
    .fetch_all(pool)
    .await?;
    Ok(answer(rows.into_iter(), since))
}
