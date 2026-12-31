//! The names picked for games, the same on every machine of the account
//! (`hoard_agent::looks`). The pictures are `covers`'s.

use hoard_core::ipc::{GameLookState, LookPick, Payload, Request};
use hoard_core::wire::LookField;
use tauri::State;

use crate::state::AppState;

#[tauri::command]
pub async fn game_looks(state: State<'_, AppState>) -> Result<Vec<GameLookState>, String> {
    match state.daemon.request(Request::GameLooks).await {
        Ok(Payload::GameLooks { looks }) => Ok(looks),
        Ok(_) => Err("unexpected answer about the games' names".to_string()),
        Err(e) => Err(format!("{e:#}")),
    }
}

/// With no `name`, the game goes back to its own.
#[tauri::command]
pub async fn pick_game_name(
    state: State<'_, AppState>,
    slug: String,
    name: Option<String>,
) -> Result<(), String> {
    let request = Request::PickGameLook {
        slug,
        field: LookField::Name,
        pick: name.map_or(LookPick::Default, |value| LookPick::Value { value }),
    };
    let picked = state.daemon.request(request).await;
    picked.map(|_| ()).map_err(|e| format!("{e:#}"))
}

/// The names this window had before they travelled.
#[tauri::command]
pub async fn offer_game_names(
    state: State<'_, AppState>,
    names: Vec<(String, String)>,
) -> Result<(), String> {
    let offered = state
        .daemon
        .request(Request::OfferGameNames { names })
        .await;
    offered.map(|_| ()).map_err(|e| format!("{e:#}"))
}
