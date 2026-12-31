//! Keeps the three on-device models and their switches in step with the signed AI
//! channel. The clock is the channel's own (`check_every_minutes`), so moving it
//! from an hour to a day needs no Hoard release.

use std::time::Duration;

use hoard_agent::ai::channel;
use hoard_agent::supervisor::Finished;

/// How often the loop looks at the clock; the channel says when a check is due.
const TICK: Duration = Duration::from_secs(5 * 60);
/// Detection and the catalogue go first at startup.
const WARMUP: Duration = Duration::from_secs(90);

pub async fn keeper() -> Finished {
    // The cached channel and models, before anything asks the models a question.
    if let Err(e) = tokio::task::spawn_blocking(channel::boot).await {
        tracing::warn!(error = %e, "ai channel: boot task failed");
    }
    tokio::time::sleep(WARMUP).await;
    loop {
        if channel::is_due() {
            match channel::refresh().await {
                Ok(r) => tracing::info!(
                    installed = ?r.installed,
                    failed = ?r.failed,
                    every_minutes = r.every_minutes,
                    saves_mode = r.saves_mode,
                    "ai channel checked"
                ),
                Err(e) => tracing::warn!(
                    error = %format!("{e:#}"),
                    "ai channel check failed; keeping the models in use"
                ),
            }
        }
        tokio::time::sleep(TICK).await;
    }
}
