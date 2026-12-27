//! The cloud before a game starts: what [`Request::PrepareLaunch`] waits for.
//!
//! The service hears about a new version within a second (the event stream)
//! or a minute (the poll), and brings it down while nobody plays. What that
//! leaves is the game opened right after playing elsewhere, or right after the
//! machine woke up: the version lands when the game closes. Here, the Play
//! button (or Hoard in front of a Steam game) asks for one look at the cloud
//! now and waits for what it brings, a few seconds at most. The engine decides
//! as always: with sync off, or a save with unsent changes, nothing comes down.
//!
//! [`Request::PrepareLaunch`]: hoard_core::ipc::Request::PrepareLaunch

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use hoard_agent::launch::{steam, steam_setup};
use hoard_agent::supervisor::Finished;
use tokio::sync::Notify;

use crate::engine::Engine;

/// A second look this soon after the last one adds nothing: the Play button
/// looks, opens Steam, and Steam starts Hoard in front of the game, which
/// would look again.
const FRESH: Duration = Duration::from_secs(60);
/// Long enough for a save of a few hundred megabytes on a slow line; past it
/// the game starts anyway and the version lands when it closes.
const WAIT: Duration = Duration::from_secs(45);
/// A game opened as the machine starts can beat the engine up.
const ENGINE_UP: Duration = Duration::from_secs(6);

fn last_look() -> &'static Mutex<HashMap<String, Instant>> {
    static LAST: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    LAST.get_or_init(Default::default)
}

/// `checked` when the cloud was looked at and anything newer is down, `skipped`
/// when there was nothing to look for, `offline` when the cloud did not answer.
pub async fn cloud_first(engine: &Engine, slug: &str) -> &'static str {
    let saves: Vec<String> = match hoard_agent::state::CliState::load_default() {
        Ok((state, _)) => state
            .saves
            .iter()
            .filter(|(_, s)| s.game_slug == slug && !s.paused)
            .map(|(id, _)| id.clone())
            .collect(),
        Err(_) => Vec::new(),
    };
    if saves.is_empty() {
        return "skipped";
    }
    let since = Instant::now();
    let handle = loop {
        match engine.handle() {
            Some(h) => break h,
            None if since.elapsed() < ENGINE_UP => {
                tokio::time::sleep(Duration::from_millis(250)).await
            }
            None => return "skipped",
        }
    };
    // Looked at a moment ago (the Play button, then Steam starting Hoard in
    // front of the game): no second look, but a pull still running is waited for.
    let fresh = {
        let mut last = last_look().lock().unwrap_or_else(|p| p.into_inner());
        let fresh = last.get(slug).is_some_and(|at| at.elapsed() < FRESH);
        if !fresh {
            last.insert(slug.to_string(), Instant::now());
        }
        fresh
    };

    let mut answer = "checked";
    if !fresh {
        // The cloud's manifest feeds the engine's cache of heads; a self-hosted
        // server has none, so the game's saves carry their heads to the restore.
        let mut heads: HashMap<String, i64> = HashMap::new();
        if let Some(client) = engine.client() {
            let look = async {
                if client.is_cloud().await {
                    return hoard_agent::cloud_live::look_now(&client, &handle).await;
                }
                for save in client.list_saves(Some(slug)).await? {
                    if let Some(v) = save.latest_version_num {
                        heads.insert(save.id.as_str().to_string(), v);
                    }
                }
                Ok(())
            };
            match tokio::time::timeout(Duration::from_secs(8), look).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    tracing::info!(error = %format!("{e:#}"), slug, "launch: the cloud did not answer");
                    answer = "offline";
                }
                Err(_) => answer = "offline",
            }
        }
        for id in &saves {
            if let Err(e) = handle
                .force_restore_at(id.clone(), heads.get(id).copied())
                .await
            {
                tracing::warn!(error = %format!("{e:#}"), "launch: could not ask for a restore");
            }
        }
    }

    // A pull starts within a tick of being asked; then it is waited for.
    let started = Instant::now();
    let mut seen = false;
    while started.elapsed() < WAIT {
        let busy = saves.iter().any(|id| engine.transferring(id));
        if busy {
            seen = true;
        } else if seen || fresh || started.elapsed() > Duration::from_millis(1500) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tracing::info!(
        slug,
        answer,
        waited_ms = started.elapsed().as_millis() as u64,
        pulled = seen,
        fresh,
        "launch: cloud checked before the game"
    );
    answer
}

// ---- changes that wait for Steam to close

/// How often to look whether Steam has closed, only while something waits.
const STEAM_LOOK: Duration = Duration::from_secs(2);
/// Steam writes its files on the way out; give the last one a moment.
const STEAM_SETTLES: Duration = Duration::from_secs(1);
const STEAM_RETRY: Duration = Duration::from_secs(60);

static WAITS: Notify = Notify::const_new();

/// Something may be waiting for Steam to close now.
pub fn steam_waits() {
    WAITS.notify_one();
}

/// Makes the changes to Steam's settings that were asked for with Steam open
/// (`hoard_agent::launch::steam_setup`), once it closes. At startup too: what
/// waited when the machine was turned off is made before Steam is opened again.
pub async fn steam_keeper() -> Finished {
    loop {
        if !steam_setup::any_waiting() {
            WAITS.notified().await;
            continue;
        }
        if tokio::task::spawn_blocking(steam::running)
            .await
            .unwrap_or(true)
        {
            tokio::time::sleep(STEAM_LOOK).await;
            continue;
        }
        tokio::time::sleep(STEAM_SETTLES).await;
        let failed = tokio::task::spawn_blocking(steam_setup::apply_waiting)
            .await
            .unwrap_or(1);
        if failed > 0 {
            tokio::time::sleep(STEAM_RETRY).await;
        }
    }
}
