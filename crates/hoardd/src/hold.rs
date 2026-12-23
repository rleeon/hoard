//! The hold on a save while the service itself restores into its folder, for the
//! clients too thin to run a restore of their own. The desktop and the command
//! line take theirs over the socket, with these same timings.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use hoard_core::ipc::HoldState;
use tokio::sync::watch;

use crate::engine::Engine;

/// Short, and renewed well inside it: a restore that dies lets the save go two
/// minutes later, and one that takes an hour keeps it.
const HOLD_SECS: u32 = 120;
const HOLD_RENEW: Duration = Duration::from_secs(30);
const HOLD_POLL: Duration = Duration::from_secs(1);
/// How long a restore waits for an upload already reading the folder. Going in
/// under it makes a version with files of both; past this, one mixed version in
/// the history beats waiting for ever, and the restored folder goes up on top.
const HOLD_WAIT_CAP: Duration = Duration::from_secs(600);

type Answer = Pin<Box<dyn Future<Output = Option<HoldState>> + Send>>;
type Ask = Arc<dyn Fn(u32, Option<i64>) -> Answer + Send + Sync>;

pub struct RestoreHold {
    ask: Ask,
    save_id: String,
    /// The engine's last answer; `None` while it has given none.
    state: watch::Receiver<Option<HoldState>>,
    renew: tokio::task::JoinHandle<()>,
}

impl RestoreHold {
    pub async fn take(engine: &Engine, save_id: &str) -> Self {
        let (engine, id) = (engine.clone(), save_id.to_string());
        // The handle is looked up on every call: an engine that restarts
        // mid-restore is another one, and knows nothing of the hold.
        let ask: Ask = Arc::new(move |secs, adopt_head| {
            let (engine, id) = (engine.clone(), id.clone());
            Box::pin(async move { engine.handle()?.hold_save(id, secs, adopt_head).await.ok() })
        });
        Self::take_with(ask, save_id).await
    }

    async fn take_with(ask: Ask, save_id: &str) -> Self {
        let (tx, state) = watch::channel(ask(HOLD_SECS, None).await);
        let renew = tokio::spawn({
            let ask = ask.clone();
            async move {
                loop {
                    let busy = *tx.borrow() == Some(HoldState::Busy);
                    tokio::time::sleep(if busy { HOLD_POLL } else { HOLD_RENEW }).await;
                    if let Some(state) = ask(HOLD_SECS, None).await {
                        tx.send_replace(Some(state));
                    }
                }
            }
        });
        Self {
            ask,
            save_id: save_id.to_string(),
            state,
            renew,
        }
    }

    /// Returns once the engine has nothing of its own touching the folder.
    pub async fn until_held(&mut self) {
        let settled = self.state.wait_for(|s| *s != Some(HoldState::Busy));
        if tokio::time::timeout(HOLD_WAIT_CAP, settled).await.is_err() {
            tracing::warn!(save_id = %self.save_id, "restore: the save is still syncing; restoring anyway");
        }
    }

    /// Let go. After a restore that went through, `adopt_head` is the newest
    /// version the server holds, and the restored folder goes up on top of it.
    pub async fn release(self, adopt_head: Option<i64>) {
        self.renew.abort();
        let _ = (self.ask)(0, adopt_head).await;
    }
}

impl Drop for RestoreHold {
    fn drop(&mut self) {
        self.renew.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::time::Instant;

    /// When it was asked, for how many seconds, and the head handed over.
    type Calls = Arc<Mutex<Vec<(u64, u32, Option<i64>)>>>;

    /// An engine busy with the save for its first `busy_secs`.
    fn engine(busy_secs: u64) -> (Ask, Calls) {
        let calls = Calls::default();
        let (seen, start) = (calls.clone(), Instant::now());
        let ask: Ask = Arc::new(move |secs, head| {
            let at = start.elapsed().as_secs();
            seen.lock().unwrap().push((at, secs, head));
            let state = match secs {
                0 => HoldState::Released,
                _ if at < busy_secs => HoldState::Busy,
                _ => HoldState::Held,
            };
            Box::pin(async move { Some(state) })
        });
        (ask, calls)
    }

    #[tokio::test(start_paused = true)]
    async fn a_restore_waits_out_a_slow_upload() {
        let (ask, _) = engine(240);
        let start = Instant::now();
        let mut hold = RestoreHold::take_with(ask, "s1").await;
        hold.until_held().await;
        assert!(start.elapsed() >= Duration::from_secs(240));
        assert!(start.elapsed() < Duration::from_secs(245));
    }

    #[tokio::test(start_paused = true)]
    async fn an_upload_that_never_ends_does_not_block_the_restore_for_ever() {
        let (ask, _) = engine(u64::MAX);
        let start = Instant::now();
        let mut hold = RestoreHold::take_with(ask, "s1").await;
        hold.until_held().await;
        assert_eq!(start.elapsed().as_secs(), HOLD_WAIT_CAP.as_secs());
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_restore_keeps_its_hold_and_lets_go_once() {
        let (ask, calls) = engine(0);
        let hold = RestoreHold::take_with(ask, "s1").await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        hold.release(Some(9)).await;
        tokio::time::sleep(Duration::from_secs(300)).await;

        let calls = calls.lock().unwrap();
        let gap = calls.windows(2).map(|w| w[1].0 - w[0].0).max().unwrap();
        assert!(gap < u64::from(HOLD_SECS), "{gap}s without renewing");
        assert_eq!(calls.last(), Some(&(3600, 0, Some(9))));
    }
}
