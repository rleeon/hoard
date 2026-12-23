//! The on-device models as Settings shows them: which builds run here, and a look
//! for new ones when somebody asks. The service holds the models and the channel;
//! this only asks it.

use std::time::Duration;

use hoard_core::ipc::{Payload, Request};
use tauri::State;

use crate::state::AppState;

/// The channel and up to three models, at the channel's own 30 s a download.
const CHECK_LIMIT: Duration = Duration::from_secs(150);

/// `hoard_agent::ai::channel::ChannelStatus`. Nothing when the service is not
/// there or predates the models: Settings then leaves the table out.
#[tauri::command]
pub async fn ai_status(state: State<'_, AppState>) -> Result<Option<serde_json::Value>, String> {
    match state.daemon.request(Request::AiStatus).await {
        Ok(Payload::AiStatus { status }) => Ok(Some(status)),
        Ok(other) => {
            tracing::warn!(?other, "unexpected answer to the ai status");
            Ok(None)
        }
        Err(e) => {
            tracing::info!(error = %format!("{e:#}"), "no ai status from the service");
            Ok(None)
        }
    }
}

/// `hoard_agent::ai::channel::Checked`: what the check put in place, and the state
/// after it. On a connection of its own, since it downloads.
#[tauri::command]
pub async fn ai_check(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    match state
        .daemon
        .request_long(Request::AiCheck, CHECK_LIMIT)
        .await
    {
        Ok(Payload::AiChecked { checked }) => Ok(checked),
        Ok(other) => Err(format!("unexpected answer to the ai check: {other:?}")),
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), "ai check on request failed");
            Err(format!("{e:#}"))
        }
    }
}
