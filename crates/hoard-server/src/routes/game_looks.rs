//! The name and the pictures picked for each game: `/v1/game-looks`.
//!
//! A machine sends what its user picks and the others hear of it at once through
//! `/v1/events`, as a `looks` frame that says only that there is something new.

use std::sync::Arc;

use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::Json,
};
use hoard_core::wire::{
    GameLook, GameLooksIn, GameLooksOut, GameLooksQuery, GAME_LOOKS_MAX, LOOK_SLUG_MAX,
};
use sqlx::Row;

use crate::auth::AuthUser;
use crate::routes::events::Push;
use crate::routes::health::ServerState;
use crate::routes::snapshots::internal_logged;

type ApiError = (StatusCode, Json<serde_json::Value>);

/// Things one user may have picked. Four for each of 3,000 games.
pub const LOOKS_PER_USER: i64 = 12_000;

/// Taken off the cursor when asked: a change stamped just before the last answer can
/// be written just after it.
pub const OVERLAP_MS: i64 = 60_000;

/// The changes worth storing, each as it is kept, the last one when a thing comes
/// twice. Shared with cloud.
pub fn acceptable(looks: Vec<GameLook>) -> Vec<GameLook> {
    let mut kept: Vec<GameLook> = Vec::new();
    for mut look in looks {
        let slug = look.game_slug.trim().to_string();
        if slug.is_empty() || slug.chars().count() > LOOK_SLUG_MAX {
            continue;
        }
        if let Some(value) = &look.value {
            let Some(value) = look.field.accept(value) else {
                continue;
            };
            look.value = Some(value);
        }
        look.game_slug = slug;
        kept.retain(|k| (&k.game_slug, k.field) != (&look.game_slug, look.field));
        kept.push(look);
    }
    kept
}

pub fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

// ---- PUT /v1/game-looks

pub async fn put(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Json(body): Json<GameLooksIn>,
) -> Result<StatusCode, ApiError> {
    if body.looks.len() > GAME_LOOKS_MAX {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "too many changes in one request" })),
        ));
    }
    let user_id = user.user_id.to_string();
    let failed = |e| internal_logged("keeping what was picked for a game", e);
    let mut changed = 0;
    let mut tx = state.pool.begin().await.map_err(failed)?;
    for look in acceptable(body.looks) {
        let done = sqlx::query(
            "INSERT INTO game_looks (user_id, game_slug, field, value, changed_at)
             SELECT ?1, ?2, ?3, ?4, ?5
              WHERE (SELECT COUNT(*) FROM game_looks WHERE user_id = ?1) < ?6
                 OR EXISTS (SELECT 1 FROM game_looks
                             WHERE user_id = ?1 AND game_slug = ?2 AND field = ?3)
             ON CONFLICT(user_id, game_slug, field) DO UPDATE
                SET value = excluded.value, changed_at = excluded.changed_at
              WHERE game_looks.value IS NOT excluded.value",
        )
        .bind(&user_id)
        .bind(&look.game_slug)
        .bind(look.field.as_str())
        .bind(&look.value)
        .bind(now_ms())
        .bind(LOOKS_PER_USER)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        changed += done.rows_affected();
    }
    tx.commit().await.map_err(failed)?;
    if changed > 0 {
        state.events.publish(user.user_id, Push::Looks);
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---- GET /v1/game-looks

pub async fn get(
    State(state): State<Arc<ServerState>>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<GameLooksQuery>,
) -> Result<Json<GameLooksOut>, ApiError> {
    let rows = sqlx::query(
        "SELECT game_slug, field, value, changed_at FROM game_looks
          WHERE user_id = ? AND changed_at >= ? ORDER BY changed_at",
    )
    .bind(user.user_id.to_string())
    .bind(q.since.saturating_sub(OVERLAP_MS))
    .fetch_all(&state.pool)
    .await
    .map_err(|e| internal_logged("listing what was picked for each game", e))?;
    let rows = rows.into_iter().map(|r| {
        (
            r.get("game_slug"),
            r.get("field"),
            r.get("value"),
            r.get("changed_at"),
        )
    });
    Ok(Json(answer(rows, q.since)))
}

/// The answer to `rows`, oldest change first. A field from a newer server than this
/// one is left out. Shared with cloud.
pub fn answer(
    rows: impl Iterator<Item = (String, String, Option<String>, i64)>,
    since: i64,
) -> GameLooksOut {
    let mut out = GameLooksOut {
        looks: Vec::new(),
        cursor: since,
    };
    for (game_slug, field, value, changed_at) in rows {
        out.cursor = out.cursor.max(changed_at);
        if let Ok(field) = serde_json::from_value(field.into()) {
            out.looks.push(GameLook {
                game_slug,
                field,
                value,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoard_core::wire::LookField;

    fn look(slug: &str, field: LookField, value: Option<&str>) -> GameLook {
        GameLook {
            game_slug: slug.into(),
            field,
            value: value.map(Into::into),
        }
    }

    #[test]
    fn only_a_link_is_a_picture_and_the_last_pick_counts() {
        let cover = "https://cdn.example/a.jpg";
        let kept = acceptable(vec![
            look("larp", LookField::Name, Some("GTA V")),
            look(" larp ", LookField::Name, Some(" GTA VI ")),
            look("larp", LookField::Cover, Some(cover)),
            look(
                "larp",
                LookField::Background,
                Some("file:///home/ana/a.jpg"),
            ),
            look("", LookField::Name, Some("nobody")),
            look("hades", LookField::Name, Some("   ")),
            look("hades", LookField::Cover, None),
            look("rust", LookField::App, Some("com.facepunch")),
            look("clash-royale", LookField::App, Some("android-com-clash")),
        ]);
        assert_eq!(
            kept,
            [
                look("larp", LookField::Name, Some("GTA VI")),
                look("larp", LookField::Cover, Some(cover)),
                look("hades", LookField::Cover, None),
                look("clash-royale", LookField::App, Some("android-com-clash")),
            ]
        );
    }

    #[test]
    fn the_cursor_never_goes_back() {
        let row = |at| ("larp".into(), "name".into(), None, at);
        assert_eq!(answer([row(7), row(9)].into_iter(), 0).cursor, 9);
        assert_eq!(answer([row(7)].into_iter(), 9).cursor, 9);
        let newer = ("larp".to_string(), "music".to_string(), None, 12);
        let out = answer([newer].into_iter(), 9);
        assert!(out.looks.is_empty());
        assert_eq!(out.cursor, 12);
    }
}
