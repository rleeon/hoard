//! Long-running "live agent" that watches tracked saves and backs them up.
//!
//! Three independent loops cooperate inside one Tokio task:
//!
//! 1. Filesystem watcher: `notify-debouncer-mini` aggregates raw inotify
//!    events into a debounced stream. When a save folder settles for
//!    `debounce_secs`, we enqueue a backup.
//! 2. Process watcher: a periodic `sysinfo` poll asks "is any tracked
//!    game's executable running?" and emits `GameStarted` / `GameStopped`
//!    transitions. On stop we also enqueue an immediate backup, since the
//!    user just finished playing.
//! 3. Backup scheduler: drains the queue, runs `upload_directory` per
//!    entry, and applies exponential backoff (`2 ** retry` seconds, capped)
//!    on failure up to `max_retries`.
//!
//! Everything outside the agent talks to it through two channels:
//! - `AgentCommand` (mpsc, in): add or remove watched saves, shut down.
//! - `AgentEvent` (mpsc, out): fire-and-forget notifications the desktop UI
//!   surfaces as Tauri events.
//!
//! The agent never panics on a missing path or a failed upload; those become
//! events the UI can show. Loss-of-network is the common case and we want it
//! to look like "we'll retry in a bit", not a crash.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use hoard_core::ipc::HoldState;
use hoard_core::kernel;
use hoard_core::kernel::correlation::accept_correlation_signals;
use hoard_core::wire::VersionOrigin;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};
use serde::{Deserialize, Serialize};
use sysinfo::{
    Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, RefreshKind, System, UpdateKind,
};
use time::OffsetDateTime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant as TokioInstant;

use crate::api::{ApiClient, ApiError};
use crate::backup::{upload_directory_checked, BackupResult, ServerHead};

/// Configuration for the live agent. Defaults are tuned for v0.3's
/// "instant feel" priority:
///
/// - **5 s debounce**: short enough that auto-backup feels immediate
///   after a save, long enough to coalesce torn writes (Bethesda games,
///   Souls games re-write the save file mid-burst). v0.2's 30 s default
///   was much more conservative; product call to match the user's ask.
/// - **2 s process poll** *while a game is running*: catches "I quit the
///   game" within seconds. When idle the poll backs off to
///   `poll_secs * IDLE_POLL_MULT` (the common case is no game running, so
///   this keeps `/proc` scans, the agent's dominant idle cost, rare). The
///   refresh itself is name+exe only, never the full per-process snapshot.
/// - **5 retries** with exponential backoff covers "wifi blipped"
///   without pestering the user forever.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    /// `Prefs::backup_wait`: how long a save has to stay quiet before it is
    /// backed up. Every write starts it over, up to [`MAX_BACKUP_WAIT_SECS`].
    pub debounce_secs: u64,
    pub poll_secs: u64,
    pub max_retries: u32,
    /// Mirror of `Prefs::auto_restore`. When `true`, every save the agent
    /// adopts (initial seed or live `AddSave`) is checked against the
    /// server: if the local path is missing or empty *and* the server has
    /// at least one snapshot, we restore the latest snapshot in the
    /// background and emit `AgentEvent::SaveAutoRestored`. Off by default
    /// because silently writing files under the user's `~` is the sort
    /// of side-effect that needs explicit opt-in.
    pub auto_restore: bool,
    /// Root directory the agent uses to park the *local* copy of a file
    /// before letting a newer remote version overwrite it (ADR 0014). The
    /// final path is `<conflict_root>/<save_id>/<rfc3339_ts>/<rel>`. When
    /// `None`, the agent falls back to 1.5.4 behaviour: a conflict where
    /// the remote is newer is *not* applied (we keep local) so data is
    /// never destroyed silently.
    pub conflict_root: Option<PathBuf>,
    /// Days to keep conflict backups under `conflict_root` before the
    /// per-tick sweep removes them. Mirrors `Prefs::conflict_retention_days`.
    pub conflict_retention_days: u32,
    /// Minimum seconds between two successful backups of the *same* save
    /// (ADR 0018, axis A: data saving). After a backup succeeds, the agent won't
    /// start another for this save until the interval elapses; intermediate writes
    /// coalesce into the next one (the final state is always uploaded). It kills
    /// the "one version per minute" cadence of games that autosave every few
    /// seconds (OpenTTD). `0` disables the floor (every settle backs up, with no
    /// wait). The desktop derives this from `Prefs::data_saving` via
    /// `min_snapshot_interval_for`: the slider's low band, the default included,
    /// gives `0`; only pushing towards saving produces a floor, up to 600 s.
    pub min_snapshot_interval_secs: u64,
    /// Mirror of `Prefs::global_sync`. Distinct from [`Self::auto_restore`]:
    /// it opts every save into restore (same effect as `auto_restore` on the
    /// eligibility floor) *and* unlocks the low-latency pull paths, which are
    /// poller/SSE `ForceRestore` push and the pre-launch sync barrier on
    /// `GameStarted`. The version-gate inside `run_auto_restore`
    /// (`known >= latest`) still holds, so it never re-downloads a save the
    /// device is already current on. Backup-only presets
    /// (`policy.auto_restore == Some(false)`) still opt out.
    ///
    /// It does **not** bypass the "user is mid-session" guards (`is_running`,
    /// `has_pending`, recent-fs-event, recent-mtime). It used to ("pull the
    /// moment it's outdated, even while playing") and on a single device
    /// that raced the user's own backup: the pull re-applied the last
    /// *uploaded* version over progress the debounced backup hadn't flushed
    /// yet, so intermediate sessions never got versioned (REPO data-loss
    /// incident, 2026-07-05). A mid-session pull is never needed for
    /// correctness: if another device genuinely advanced the save, our next
    /// upload gets a 409 non-fast-forward and the reconcile path merges the
    /// remote head in before retrying. So outdated-while-playing now defers
    /// to the reconciliation sweep, which catches up as soon as the session
    /// settles, and a deferred `ForceRestore` that finds un-flushed local
    /// changes flushes them immediately (the reductor marks that flush
    /// *urgent*, so it skips the data-saving min-interval floor, but never an
    /// error backoff), so live progress becomes a cloud version within seconds
    /// instead of waiting out the debounce window. There is no guarded-path
    /// exception left: the pre-launch barrier died with the inversion of
    /// `run_agent` (ADR 0021 Slice 2b): the tick is the only authority.
    pub global_sync: bool,
    /// Mirror of `Prefs::backup_on_close`: back every save up once its game
    /// closes rather than each time it saves. A save's own answer
    /// (`SavePolicy::backup_on_close`) wins over it.
    pub backup_on_close: bool,
    /// Mirror of `Prefs::manual_only`, "everything by hand": nothing is backed
    /// up or restored unless the user asks. It wins over every per-save preset,
    /// since the point is that nothing moves on its own. Detection and the
    /// automatic mode's scans are not part of it.
    pub manual_only: bool,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            debounce_secs: 5,
            poll_secs: 2,
            max_retries: 5,
            auto_restore: false,
            conflict_root: None,
            conflict_retention_days: 14,
            min_snapshot_interval_secs: 0,
            global_sync: false,
            backup_on_close: false,
            manual_only: false,
        }
    }
}

/// The data-saving slider's threshold below which NO floor is imposed between
/// snapshots: the change goes up as soon as the debounce settles, with no "queued,
/// waiting". It covers the factory default (`data_saving = 0.3`) so the user never
/// sees an upload waiting unless they deliberately asked to save data.
const DATA_SAVING_NO_FLOOR_UPTO: f64 = 0.4;

/// Maps the user's `data_saving` knob (0..=1) to a minimum snapshot interval in
/// seconds (ADR 0018, decision 4). The low band (`k <= DATA_SAVING_NO_FLOOR_UPTO`,
/// the default included) returns `0`: no wait, and the upload is immediate after the
/// debounce. Above the threshold the floor grows linearly up to 600 s (`k = 1`,
/// maximum saving, about ten minutes between snapshots). Presets with an explicit
/// floor (`short_session` 30 s, `data_saver` 600 s) still decide per save.
pub fn min_snapshot_interval_for(data_saving: f64) -> u64 {
    let k = data_saving.clamp(0.0, 1.0);
    if k <= DATA_SAVING_NO_FLOOR_UPTO {
        return 0;
    }
    let t = (k - DATA_SAVING_NO_FLOOR_UPTO) / (1.0 - DATA_SAVING_NO_FLOOR_UPTO);
    (600.0 * t).round() as u64
}

/// The *minimal* process-refresh set the agent actually consumes. The process
/// poll reads each process's `name()` (always populated, no flag), its `exe()`
/// for the legacy install-dir fallback, and its `cpu_usage()` to spot a
/// just-launched untracked game (see `process_poll`). Everything else
/// `ProcessRefreshKind::everything()` pulls (memory, disk I/O, environ,
/// cmdline, cwd, root, user) is dead weight re-read from `/proc/<pid>/*` for
/// every process on the box on every tick, and was the bulk of the agent's
/// idle CPU. `OnlyIfNotSet` reads each `exe` path exactly once per PID (it never
/// changes); `with_cpu` adds no per-process file read, since utime and stime come from
/// the same `/proc/<pid>/stat` already parsed for the name, plus a single
/// global `/proc/stat` read per tick, so steady-state ticks stay cheap.
///
/// `Process::status()` (see [`is_defunct`]) needs no flag of its own and adds
/// no cost: `ProcessRefreshKind` has no switch for it because sysinfo always
/// populates it from the state field of that same already-parsed
/// `/proc/<pid>/stat` (macOS/Windows fill it from the process snapshot they
/// already walk). The zombie filter is free.
fn proc_refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::new()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cpu()
}

/// Is this process listed by the OS but no longer able to run code? A zombie
/// has already exited and only lingers because its parent hasn't reaped it,
/// which under Proton is routine: the game quits, the wine supervisor leaves
/// the .exe defunct, and the entry can sit there until the prefix tears down
/// (on a Steam Deck, often not before the next reboot).
///
/// It matters because a defunct entry keeps its name and its exe path, so every
/// strong matcher in [`process_poll`] (name, identity token, open handles,
/// install dir) went on matching it and the slot stayed `is_running` for good.
/// That pinned the mid-session veto open and a save pushed from another device
/// never landed. A zombie cannot be writing a save file, so it cannot be
/// evidence that the user is playing.
fn is_defunct(status: ProcessStatus) -> bool {
    matches!(status, ProcessStatus::Zombie | ProcessStatus::Dead)
}

/// One save the agent is responsible for backing up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchedSave {
    pub save_id: String,
    pub game_slug: String,
    pub display_name: String,
    pub label: String,
    pub local_path: PathBuf,
    /// Optional install directory (e.g. Steam's `steamapps/common/<game>`).
    /// Kept for the UI and for legacy install-dir-prefix matching as a
    /// fallback when [`Self::processes`] is empty.
    pub steam_install_dir: Option<PathBuf>,
    /// Process executable file names (case-insensitive, with extension on
    /// Windows). The agent's process poll matches against these to fire
    /// `GameStarted` and `GameStopped` transitions. Rarely populated (only the
    /// curated `builtin_processes_for` list: Minecraft, emulators); the TOML catalog
    /// that fed it was removed in 1.5.0. With the list empty the match does NOT stop
    /// at `steam_install_dir`: the poll also matches by generic identity (the
    /// process's name or folder against the game's slug, list-free and
    /// cross-platform; see `game_identity_tokens` and
    /// `process_identity_candidates`).
    #[serde(default)]
    pub processes: Vec<String>,
    /// [`Self::processes`] are shared with other tracked saves, so seeing the
    /// process does not identify which of them is being played. See
    /// [`crate::state::SaveState::shared_processes`].
    #[serde(default)]
    pub shared_processes: bool,
    /// Resolved per-save sync overrides (from the save's preset). Empty by
    /// default = inherit every global `AgentConfig` setting. The agent reads
    /// `policy.<field>.unwrap_or(config.<field>)` at each decision point. See
    /// [`crate::presets`].
    #[serde(default)]
    pub policy: crate::presets::SavePolicy,
    /// The user's standing yes to writing THIS game's config back on restore.
    /// See [`crate::state::SaveState::allow_device_local`]. `None`/`Some(false)`
    /// = gate shut, as always.
    #[serde(default)]
    pub allow_device_local: Option<bool>,
    /// Cloud version this device last committed or restored, read from
    /// `state.json` (`last_version_num`). Seeds the slot's `known_version`
    /// so the reconciliation sweep's version-gate is armed from the first
    /// tick after a restart: without it every restart re-downloads every
    /// snapshot to diff and drains the bandwidth quota. `None` for a
    /// freshly tracked save (nothing committed yet) is correct: the gate
    /// stays open so an empty/new device still pulls.
    #[serde(default)]
    pub known_version: Option<i64>,
    /// Skip-by-set-hash signature of the last successful upload, read from
    /// `state.json` (`set_hash`). Seeds the slot's `last_set_hash` so the
    /// first backup sweep after a restart can compare against it and skip a
    /// no-op upload instead of re-pushing an identical snapshot. `None` for a
    /// freshly tracked save (nothing committed yet). Without this every app
    /// restart re-uploads every save as a new identical version.
    #[serde(default)]
    pub set_hash: Option<String>,
    /// PLAYTIME-ONLY tracking: this entry is here purely to count hours played
    /// for the recap (hoard-wrapple), never to back up a save. A `track_only`
    /// slot arms no fs watcher and is skipped by every backup/restore/sweep
    /// path; the process poll still matches it (by `processes` / install dir)
    /// so [`crate::playtime`] accrues its time. Used for always-online games
    /// with no local save worth syncing (Fortnite, Rust, Valorant…). Surfaced
    /// in amber in the UI. `default` keeps older `state.json` files loading.
    #[serde(default)]
    pub track_only: bool,
}

/// The event and per-slot status contract lives in the leaf kernel: with the engine
/// in its own process (`hoardd`) these types cross the socket, so a client cannot
/// need the engine's crate to read them (ADR 0021, part A and C.6). They are
/// re-exported here, so `hoard_agent::agent::AgentEvent` is still the right path for
/// the desktop and the CLI.
pub use hoard_core::ipc::events::{AgentEvent, AgentSlotStatus, BackupReason};

/// How a spawned auto-restore attempt ended. Drives how the slot's
/// `next_auto_restore_at` is re-armed and whether the consecutive-failure
/// counter moves, so the three error classes stay visibly distinct:
/// a 404 is permanent-ish, a 401 isn't the save's fault, and everything else
/// is the transient-or-chronic case the escalating backoff exists for.
#[derive(Debug, Clone)]
enum AutoRestoreDisposition {
    /// The attempt finished without error (restored, or nothing to pull).
    /// Resets the failure counter and any stuck state.
    Ok,
    /// 404: the save has no record/snapshot on the backend we're talking to
    /// (carried over from another account, stale state, remote purged). Parks
    /// the slot on the long not-found backoff. Not a "failure" for backoff
    /// purposes: retrying can't conjure a snapshot that doesn't exist, and
    /// this arm already paces itself.
    NotOnServer,
    /// 401: session-wide, not this save's problem. The stored cloud JWT is
    /// expired and the refresh hasn't landed in this client yet. Swallowed and
    /// left on the normal short cooldown so it retries as soon as the token is
    /// back. Deliberately does *not* touch the failure counter: counting a
    /// token blip toward "this save is stuck" would let one expired session
    /// mark every tracked save as broken.
    Unauthorized,
    /// 429: the server's rolling bandwidth limiter deferred this download. Like
    /// [`Self::Unauthorized`] it isn't this save's fault and must *not* touch the
    /// failure counter: counting a throttle toward "stuck" is exactly what made
    /// a busy reconciliation sweep spam "keeps failing to restore (3×)". Carries
    /// the server's `retry_after_secs` so the slot re-arms on the exact window
    /// slide instead of the generic 60s cooldown. Swallowed (no failure toast).
    Throttled { retry_after_secs: u32 },
    /// No network, inside [`OFFLINE_GRACE`]. Quiet like a 401: the handheld that
    /// wakes up before its Wi-Fi used to raise one "could not restore" per game
    /// (41 at once on one Deck).
    Offline,
    /// Any other error (network, sha mismatch, permission denied, timeout).
    /// Carries the formatted error chain for the event. Escalates the
    /// consecutive-failure counter and the backoff.
    Failed(String),
}

/// Commands the host (Tauri command handlers, tests) sends to the agent.
enum AgentCommand {
    // Boxed: `WatchedSave` is much larger than the other variants, so keeping
    // it inline made every `AgentCommand` value as big as a `WatchedSave`.
    AddSave(Box<WatchedSave>),
    RemoveSave(String),
    BackupNow(String),
    /// Staggered "backup sweep": re-hash every tracked save to catch changes
    /// the fs-watcher missed, but spread the per-save work over time so disk
    /// use doesn't spike. `window_secs` is the nominal sweep interval (the
    /// hourly cadence); the agent grows it into a longer *effective* window
    /// when the total save footprint is large, and schedules each save at a
    /// size-proportional offset within it. Saves already queued for backup
    /// (fs event or a still-running previous sweep) are skipped so ticks
    /// don't pile up. Fired by the desktop's automatic-mode backup
    /// scheduler.
    SweepAll {
        window_secs: u64,
    },
    /// Internal: an auto-restore task finished writing files into a slot's
    /// local path. The slot's fs watcher was either never armed (path was
    /// missing on AddSave) or armed against an empty directory. Either
    /// way we re-arm it now so the freshly-restored save is being watched.
    /// Not exposed through `AgentHandle` because only the auto-restore
    /// task ever fires it.
    RearmWatcher(String),
    /// Internal: a spawned auto-restore task finished (success or failure).
    /// Clears `slot.restoring` so the reconciliation sweep can try again
    /// next tick. `outcome` decides how the slot is re-armed; see
    /// [`AutoRestoreDisposition`].
    AutoRestoreFinished {
        id: String,
        disposition: AutoRestoreDisposition,
        /// The cloud version this slot is now synced to (the latest the restore
        /// observed), so the slot can remember it and the reconciliation sweep
        /// skips re-downloading the same version next tick. `None` when the
        /// attempt didn't reach a known version (404, transient failure).
        synced_version: Option<i64>,
        /// Post-merge set signature to adopt as the slot's `last_set_hash`.
        /// Only `Some` when the merged tree equals head exactly (no local
        /// divergence): adopting it makes the fs events the merge triggered
        /// settle as a `Skipped` no-op instead of firing a redundant upload of
        /// content already on the server. `None` leaves `last_set_hash` alone
        /// so a genuinely-diverged tree still uploads.
        post_restore_set_hash: Option<String>,
        /// Whether this attempt actually wrote files into the folder (restored
        /// or conflict-backed-up ≥1 file), as opposed to a no-op "already
        /// synced" pass. Only a real write bumps the folder mtime / echoes fs
        /// events, so only then do we stamp `last_restore_at` to keep the
        /// restore from vetoing the next pull (see `mid_session_reason`).
        wrote_files: bool,
    },
    /// Live-toggle `config.auto_restore` so the user's Settings change
    /// reaches the running agent without a restart. When flipped from
    /// `false → true` the agent also kicks an immediate reconciliation
    /// sweep so any tracked save with an empty local folder gets restored
    /// right away.
    SetAutoRestore(bool),
    /// A restore is writing into this save's folder: decide nothing for it (no
    /// backup, no pull) for `secs`, or let go with `0`. See
    /// [`hoard_core::ipc::Request::HoldSave`].
    HoldSave {
        id: String,
        secs: u32,
        adopt_head: Option<i64>,
        reply: oneshot::Sender<HoldState>,
    },
    /// Live-toggle `config.global_sync` (sync global). Distinct from
    /// `SetAutoRestore`: when flipped `false → true` the agent kicks an
    /// immediate sweep so every outdated-but-idle save catches up right away.
    /// See [`AgentConfig::global_sync`].
    SetGlobalSync(bool),
    /// The global "back up when the game closes" setting moved.
    SetBackupOnClose(bool),
    /// Settings' wait before a backup moved. See [`AgentConfig::debounce_secs`].
    SetBackupWait(u64),
    /// Days to keep conflict backups moved. See [`AgentConfig::conflict_retention_days`].
    SetConflictRetention(u32),
    /// "Everything by hand" went on or off. See [`AgentConfig::manual_only`].
    SetManualOnly(bool),
    /// Overwrite the client's cached per-save cap after the user changed it.
    /// See [`hoard_core::ipc::Request::SetPlanCap`].
    SetPlanCap {
        limit_bytes: u64,
        plan: String,
    },
    /// Global sync, the low-latency path: the `cloud_pull` poller (or the
    /// self-hosted SSE) spotted that a particular save moved forward a version and
    /// asks to pull it now, skipping the sweep's cooldown. It honours the `restoring`
    /// flag (restores never overlap), the backup-only opt-out from a preset, and the
    /// live-session guards (`is_running`, `has_pending`, recent activity): with the
    /// game open the pull is NOT discarded but recorded in `SaveSlot::pull_pending`
    /// and executed when the game closes. The version gate inside `run_auto_restore`
    /// avoids the download when we are already up to date.
    ///
    /// `version_num` is the remote head when the caller already has it (SSE).
    /// Without it this is only an early tick: the reducer still needs `cloud_heads`
    /// populated, which self-hosted now fills via `list_saves`.
    ForceRestore {
        save_id: String,
        version_num: Option<i64>,
    },
    /// Detection (phase 3, ADR 0020): the list of candidate folders that have been
    /// detected but NOT yet tracked, which the desktop's scan wants probed. The agent
    /// watches their mtime on every process tick: if one is rewritten while a game is
    /// alive, it records the process-to-write correlation, the same +0.50 signal only
    /// already-tracked saves used to earn. It breaks the chicken and egg: playing an
    /// untracked game finally leaves a trace, and the next scan promotes it to `High`
    /// and auto-tracks it. It replaces the whole set on every call.
    SetProbeCandidates(Vec<PathBuf>),
    /// Internal: a backup task exhausted its retry budget and failed for real.
    /// Sent by `run_backup_with_retry` instead of just giving up, because
    /// giving up wedged the slot: no `BackupDone` is emitted on this path (the
    /// local changes are still un-versioned, so `has_pending` must stay set to
    /// keep every restore off them) and `has_pending` is itself a
    /// `mid_session_reason` veto, so the save could neither be uploaded nor
    /// pulled until the user happened to write the folder again. The handler
    /// feeds it to the reductor as `OpResult::Failed`, which re-arms the upload
    /// on [`kernel::reconcile::BACKUP_FAILURE_BACKOFF_SECS`], the recovery path
    /// that doesn't depend on a new fs event.
    RetryBackupAfterFailure(String),
    /// Internal: the upload gave up on a file the game was still writing. Same
    /// contract as [`AgentCommand::RetryBackupAfterFailure`], on the short wait of
    /// [`kernel::OpResult::SourceBusy`].
    RetryBackupWhenQuiet(String),
    /// Internal: the upload hit a 409 the reconcile couldn't resolve, so the
    /// server says we're behind, yet there is nothing newer to pull. Same
    /// wedge-avoidance contract as [`AgentCommand::RetryBackupAfterFailure`] (no
    /// `BackupDone`, `has_pending` survives), but fed to the reducer as
    /// [`kernel::OpResult::ConflictStalled`] so it escalates on
    /// [`kernel::reconcile::CONFLICT_STALL_BACKOFF_SECS`] and, after
    /// [`kernel::reconcile::CONFLICT_STALL_GIVE_UP_AFTER`] of them, stops
    /// retrying and asks for a human.
    ///
    /// It used to send `RetryBackupAfterFailure`, which re-armed the upload on a
    /// flat ten-minute backoff with no counter: 1,701 events across 5 users, and
    /// one save stuck at ~4.5 attempts/h for 14 days through three app versions.
    ParkBackupConflict {
        id: String,
        /// The 409's chain, for the warning the UI shows if the budget runs out. The
        /// reducer does not carry it (its `ConflictStalled` carries no text) so the
        /// shell keeps it, exactly as with `last_restore_error`.
        error: String,
    },
    /// Internal: the upload hit a 402: the whole account is out of storage.
    /// Same wedge-avoidance contract as `RetryBackupAfterFailure` (no
    /// `BackupDone`, `has_pending` survives), but fed to the reductor as
    /// [`kernel::OpResult::QuotaFull`] so it parks on the long
    /// [`kernel::reconcile::QUOTA_FULL_BACKOFF_SECS`] instead of retrying every
    /// ten minutes against a wall that only a human can move.
    ParkBackupQuotaFull(String),
    /// Internal: the upload hit a **budget** 429: a rolling bandwidth window,
    /// the storage quota, or the server's loop brake. Same wedge-avoidance
    /// contract as the two above (no `BackupDone`, `has_pending` survives), fed
    /// to the reducer as [`kernel::OpResult::Throttled`] so the wait the server
    /// actually asked for is the one we sit out.
    ///
    /// Separate from [`AgentCommand::ParkBackupQuotaFull`] because the wait is
    /// the server's number, not ours: a bandwidth window slides in minutes while
    /// a full account needs an hour, and answering both with the same constant
    /// is how a client ends up hammering one or sleeping through the other.
    ParkBackupThrottled {
        id: String,
        retry_after_secs: u32,
    },
    /// Latest known cloud version per save id, as last seen by the `cloud_pull`
    /// poller's manifest. The poller already fetches the full manifest once per tick,
    /// so it hands the map to the agent and the reconciliation sweep can version-gate
    /// locally instead of each `run_auto_restore` re-fetching the same manifest
    /// (cloud) or hitting `get_save` per candidate (the old N+1). It replaces the
    /// whole map each call. Cloud pollers send the full manifest; self-hosted SSE
    /// uses [`AgentCommand::ForceRestore`] to merge one head instead (it must not
    /// replace the map). The engine also fills this itself via
    /// [`AgentCommand::CloudHeadsObserved`].
    ///
    /// Since ADR 0021 D.12 this is a latency hint rather than the only source: the
    /// engine observes the head itself ([`Self::CloudHeadsObserved`]) when this push
    /// is late, so a dead poller no longer leaves it blind.
    SetCloudVersions {
        versions: HashMap<String, i64>,
        /// `(game_slug, label)` → `save_id`, from the same manifest the versions
        /// came from. See [`CloudHeads::aliases`] for why a version map keyed by
        /// the server's ids alone can't answer for every tracked save.
        aliases: HashMap<(String, String), String>,
        /// What each of those heads holds. See [`CloudHeads::digests`].
        digests: HashMap<String, ServerHead>,
    },
    /// Internal (ADR 0021 D.12): the result of the cloud observation the engine
    /// itself triggers from its tick. The query lives in the shell, since the kernel
    /// does no IO, and enters the reducer as part of the `Observation`.
    CloudHeadsObserved {
        /// `Some` = the list arrived (full `save_id` → version map, replaces
        /// the cache). `None` = the attempt produced no heads (network, 401,
        /// unresolved mode): freshness is **not** sealed, so blindness stays
        /// visible instead of looking like a live feed.
        versions: Option<HashMap<String, i64>>,
        /// `(game_slug, label)` → `save_id`, from the same manifest pass. Lets
        /// the cache answer for a save whose local id the cloud has never seen
        /// (see [`CloudHeads::aliases`]).
        aliases: Option<HashMap<(String, String), String>>,
        /// What content each head has (the manifest's digest), for D.8.3's
        /// anti-relaunch check. It travels alongside `versions` and comes from the
        /// same pass over the manifest, so both describe the same instant of the
        /// server.
        digests: Option<HashMap<String, ServerHead>>,
        /// The deployment's context according to the cached `/v1/health` probe:
        /// `Some(true)` cloud, `Some(false)` self-hosted, `None` unresolved (a failed
        /// probe). Only a definite value moves the latch.
        is_cloud: Option<bool>,
    },
    /// A pass over a save's second folders ended ([`run_mirror_pass`]).
    MirrorDone {
        id: String,
        report: crate::mirror::Report,
    },
    QueryStatus(oneshot::Sender<Vec<AgentSlotStatus>>),
    Shutdown,
}

/// Handle returned by `spawn`. Cheap to clone (channel-cloning).
#[derive(Debug, Clone)]
pub struct AgentHandle {
    tx: mpsc::Sender<AgentCommand>,
}

impl AgentHandle {
    pub async fn add_save(&self, save: WatchedSave) -> Result<()> {
        self.tx.send(AgentCommand::AddSave(Box::new(save))).await?;
        Ok(())
    }

    pub async fn remove_save(&self, save_id: impl Into<String>) -> Result<()> {
        self.tx
            .send(AgentCommand::RemoveSave(save_id.into()))
            .await?;
        Ok(())
    }

    /// Force an immediate backup attempt for `save_id`, bypassing debounce.
    /// Used by the "Back up now" button.
    pub async fn backup_now(&self, save_id: impl Into<String>) -> Result<()> {
        self.tx
            .send(AgentCommand::BackupNow(save_id.into()))
            .await?;
        Ok(())
    }

    /// Kick a staggered backup sweep across every tracked save. `window_secs`
    /// is the nominal sweep interval; the agent spreads each save's re-hash
    /// across an effective window (grown when there are tens of GB of saves)
    /// so disk I/O stays spread out. Replaces the frontend's old "loop
    /// `backup_now` over every save" burst.
    pub async fn sweep_all(&self, window_secs: u64) -> Result<()> {
        self.tx.send(AgentCommand::SweepAll { window_secs }).await?;
        Ok(())
    }

    /// Diagnostic snapshot of every tracked slot. Backs the hidden Settings
    /// "agent diagnostics" panel: it surfaces the same internal state we'd
    /// otherwise only see in `tracing` logs (watcher armed, last fs event,
    /// next scheduled backup).
    pub async fn status(&self) -> Result<Vec<AgentSlotStatus>> {
        let (resp_tx, resp_rx) = oneshot::channel();
        self.tx.send(AgentCommand::QueryStatus(resp_tx)).await?;
        Ok(resp_rx.await?)
    }

    pub async fn shutdown(&self) -> Result<()> {
        self.tx.send(AgentCommand::Shutdown).await?;
        Ok(())
    }

    /// Push a new `auto_restore` preference into the running agent. The
    /// agent loop applies it to its own copy of `AgentConfig` and, on a
    /// `false → true` flip, immediately re-scans every slot so any
    /// already-empty folder is restored right away (instead of waiting
    /// for the next fs event / process tick).
    pub async fn set_auto_restore(&self, enabled: bool) -> Result<()> {
        self.tx.send(AgentCommand::SetAutoRestore(enabled)).await?;
        Ok(())
    }

    /// Hold `save_id` for `secs` while a restore writes into its folder, or let
    /// go of it with `0` (and `adopt_head`, after a restore that went through).
    /// Renewing before it runs out extends it. See [`apply_hold`] for the
    /// answer.
    pub async fn hold_save(
        &self,
        save_id: impl Into<String>,
        secs: u32,
        adopt_head: Option<i64>,
    ) -> Result<HoldState> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(AgentCommand::HoldSave {
                id: save_id.into(),
                secs,
                adopt_head,
                reply,
            })
            .await?;
        Ok(answer.await?)
    }

    /// Push a new `global_sync` preference into the running agent. On a
    /// `false → true` flip the agent immediately sweeps every slot, pulling
    /// any outdated save that isn't mid-session (the version-gate keeps it
    /// free when the device is already current). See
    /// [`AgentConfig::global_sync`].
    pub async fn set_global_sync(&self, enabled: bool) -> Result<()> {
        self.tx.send(AgentCommand::SetGlobalSync(enabled)).await?;
        Ok(())
    }

    /// Push the global "back up when the game closes" setting into the running
    /// agent. See [`AgentConfig::backup_on_close`].
    pub async fn set_backup_on_close(&self, enabled: bool) -> Result<()> {
        self.tx
            .send(AgentCommand::SetBackupOnClose(enabled))
            .await?;
        Ok(())
    }

    /// Push the wait before a backup into the running agent. See
    /// [`AgentConfig::debounce_secs`].
    pub async fn set_backup_wait(&self, secs: u64) -> Result<()> {
        self.tx.send(AgentCommand::SetBackupWait(secs)).await?;
        Ok(())
    }

    pub async fn set_conflict_retention(&self, days: u32) -> Result<()> {
        self.tx
            .send(AgentCommand::SetConflictRetention(days))
            .await?;
        Ok(())
    }

    /// Push "everything by hand" into the running agent. See
    /// [`AgentConfig::manual_only`].
    pub async fn set_manual_only(&self, enabled: bool) -> Result<()> {
        self.tx.send(AgentCommand::SetManualOnly(enabled)).await?;
        Ok(())
    }

    /// Tell the running agent the per-save cap moved, so the next backup is
    /// trimmed against the new number instead of the remembered one.
    pub async fn set_plan_cap(&self, limit_bytes: u64, plan: String) -> Result<()> {
        self.tx
            .send(AgentCommand::SetPlanCap { limit_bytes, plan })
            .await?;
        Ok(())
    }

    /// Ask the agent to pull a specific save's latest cloud version right now,
    /// bypassing the sweep cooldown. Used by the `cloud_pull` poller when sync
    /// global is on and it spots a save that advanced server-side, so the
    /// download starts within the poll interval instead of up to a cooldown
    /// later. No-op on the agent side if the save is unknown or already
    /// restoring; deferred to the sweep if the save is mid-session.
    /// See [`AgentCommand::ForceRestore`].
    pub async fn force_restore(&self, save_id: String) -> Result<()> {
        self.force_restore_at(save_id, None).await
    }

    /// Like [`Self::force_restore`], but merge `version_num` into the head
    /// cache first so `cloud_ahead` can fire on self-hosted (no cloud manifest).
    pub async fn force_restore_at(&self, save_id: String, version_num: Option<i64>) -> Result<()> {
        self.tx
            .send(AgentCommand::ForceRestore {
                save_id,
                version_num,
            })
            .await?;
        Ok(())
    }

    /// Hand the agent the latest set of untracked candidate folders to probe
    /// for process↔write correlation (ADR 0020 fase 3). The desktop calls
    /// this after each automatic scan with the detected-but-untracked dirs.
    pub async fn set_probe_candidates(&self, dirs: Vec<PathBuf>) -> Result<()> {
        self.tx.send(AgentCommand::SetProbeCandidates(dirs)).await?;
        Ok(())
    }

    /// Feed the agent the latest cloud version per save id, as observed by the
    /// `cloud_pull` poller's manifest. Lets the reconciliation sweep skip the
    /// per-save metadata fetch it would otherwise make. See
    /// [`AgentCommand::SetCloudVersions`].
    pub async fn set_cloud_versions(&self, heads: ManifestHeads) -> Result<()> {
        self.tx
            .send(AgentCommand::SetCloudVersions {
                versions: heads.versions,
                aliases: heads.aliases,
                digests: heads.digests,
            })
            .await?;
        Ok(())
    }
}

/// Spawn the live agent. Returns a handle for sending commands and a task
/// handle the caller can `.abort()` for hard shutdown.
pub fn spawn(
    api: ApiClient,
    config: AgentConfig,
    initial_saves: Vec<WatchedSave>,
    events_tx: mpsc::Sender<AgentEvent>,
) -> (AgentHandle, JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<AgentCommand>(64);

    // Pre-seed the agent with already-tracked saves so the desktop app can
    // start watching as soon as login completes.
    let cmd_tx_seed = cmd_tx.clone();
    if !initial_saves.is_empty() {
        tokio::spawn(async move {
            for s in initial_saves {
                let _ = cmd_tx_seed.send(AgentCommand::AddSave(Box::new(s))).await;
            }
        });
    }

    // The agent loop needs its own clone of `cmd_tx` so background tasks
    // it spawns (auto-restore is the only one today) can post commands
    // back to it, e.g. `RearmWatcher` after files land on disk.
    let cmd_tx_loop = cmd_tx.clone();
    let task = tokio::spawn(run_agent(api, config, cmd_rx, cmd_tx_loop, events_tx));
    (AgentHandle { tx: cmd_tx }, task)
}

/// Signal from a finished backup task back to the agent loop.
struct BackupDone {
    save_id: String,
    /// `Some` when a new snapshot was uploaded, carrying the fresh set
    /// signature to cache on the slot. `None` when the backup was skipped
    /// (unchanged) or the folder was empty, so the slot keeps its previous
    /// signature.
    new_set_hash: Option<String>,
    /// `true` only when a real snapshot reached the server. The min-interval
    /// throttle anchors on `last_backup_at`, which must advance **only** on a
    /// genuine upload. A skip (unchanged bytes) or an empty/missing folder is
    /// not a backup: if it bumped the anchor, the next real change would be
    /// throttled a full `min_snapshot_interval_secs` out, and with
    /// auto-restore re-emptying the folder each cycle, the anchor would keep
    /// advancing on phantom "backups" and a short play session would never
    /// flush its progress before the game closed (R.E.P.O. regression).
    committed: bool,
    /// Version number of the snapshot just uploaded (`Some` only when `committed`,
    /// or when the content was already up there; see [`Self::landed`]). The agent
    /// advances the slot's `known_version` to this so the reconciliation sweep won't
    /// re-download a version this device itself just produced. `None` on skip or
    /// empty.
    version_num: Option<i64>,
    /// Nothing was uploaded because it was already uploaded (ADR 0021 D.8.3): the
    /// local content is that of the version the server publishes as its head. It
    /// travels to the `Observation` as `upload_landed`, where the reducer uses it to
    /// tell this no-op from the 409 settled onto the head: that one wrote into the
    /// folder (and stamps `last_restore_at`), this one touched nothing.
    landed: bool,
}

/// Internal per-save bookkeeping.
struct SaveSlot {
    save: WatchedSave,
    /// Active fs debouncer. Armed in `handle_add` so the agent reacts to
    /// save-folder changes whether or not a game process is running. The
    /// pre-1.4 design built this lazily on `GameStarted`, which silently
    /// broke autobackup for any save without a matching process name
    /// (most non-Steam installs and most manifest entries without a
    /// `processes` field). See ADR / version1-5 §P1.4.0-0.
    watcher: Option<Debouncer<notify::RecommendedWatcher>>,
    /// When the watcher is next armed again, if it has to be: after a failure, so
    /// a folder that cannot be watched is not walked again on every tick, and for
    /// a per-directory watch, which only sees folders created since if it is
    /// rebuilt ([`build_watcher`]).
    watcher_rearm_at: Option<TokioInstant>,
    /// Tokio task that fires the debounced backup. Cancelled and recreated
    /// on every fs event so the timer effectively resets.
    pending: Option<tokio::task::JoinHandle<()>>,
    /// Currently-running guess from the last process poll. Drives
    /// GameStarted/Stopped transitions.
    is_running: bool,
    /// The session in progress started on a weak signal alone (folder-to-process
    /// correlation) and no strong signal has corroborated it since. If it also ends
    /// without a single write to the folder, it was a phantom session: the
    /// correlated process was not the game, and the observation takes a strike
    /// ([`CorrelationStore::strike_phantom`]) so a poisoned attribution (an hourly
    /// task, a resident) discards itself instead of vetoing mid-session sync
    /// forever.
    weak_session: bool,
    /// When a strong signal first saw this session. [`Self::running_since`] will not
    /// do: the reducer leaves it empty on a game only its hours are kept of.
    strong_since: Option<OffsetDateTime>,
    /// Last poll at which this slot's process was seen running. Powers the
    /// stop-debounce (`RUNNING_STICKY_SECS`): a correlation match is CPU-gated,
    /// so a Paradox game idling in a menu or on a loading screen can dip below
    /// the threshold for a tick and drop out of the running set. Without a
    /// grace window that flaps GameStarted/Stopped (and its final-flush backup)
    /// every few seconds. We keep the slot "running" until this is older than
    /// the grace. `None` until first seen running.
    last_running_seen: Option<TokioInstant>,
    /// The reducer stamps it ([`kernel::State::running_since`]); the shell only
    /// carries it from one tick to the next.
    running_since: Option<OffsetDateTime>,
    /// Has the save folder changed since the last successful backup?
    /// Drives the v0.3 "final-flush-only-if-pending" rule on `GameStopped`
    /// so there is no point re-uploading an unchanged save just because the user
    /// quit. Set on every fs event; cleared on backup success.
    has_pending: bool,
    /// Most recent debounced fs event observed for this slot. Surfaced via
    /// `AgentSlotStatus` so the diagnostics panel can prove the watcher
    /// is actually seeing writes.
    last_fs_event_at: Option<OffsetDateTime>,
    /// When our own auto-restore last *wrote files* into this slot's folder
    /// (UTC). A restore bumps the folder mtime and echoes fs events, which would
    /// otherwise trip the `mid_session_reason` "folder touched recently" /
    /// "fs event observed recently" vetoes and throttle the NEXT cross-device
    /// pull for a whole `RECENT_SAVE_GRACE`, so back-to-back saves from another
    /// device landed at most one per window on the receiver. This lets the veto
    /// tell our own restore writes apart from the user's. Only set when files
    /// were actually applied (not on a no-op "already synced" pass).
    last_restore_at: Option<OffsetDateTime>,
    /// When the currently-pending backup will fire (UTC). `None` if no
    /// backup is scheduled. Recomputed in `schedule_backup`.
    next_scheduled_backup_at: Option<OffsetDateTime>,
    /// Earliest instant the current fs debounce window settles (UTC). Passed to
    /// [`kernel::State::debounce_until`] so periodic poll ticks respect the
    /// debounce instead of launching the upload 2 s after a write.
    debounce_until: Option<OffsetDateTime>,
    /// When the *oldest* un-flushed change in the current debounce window
    /// arrived (UTC). The notify debounce resets `next_scheduled_backup_at`
    /// on every write, so a game that autosaves every second (OpenTTD,
    /// factory builders) would reset the timer forever and never flush.
    /// This anchor lets the fs handler cap the total wait: once it's older
    /// than `MAX_BACKUP_WAIT_SECS`, we stop resetting and back up now.
    /// `None` when there are no pending changes; cleared on backup success.
    first_pending_event_at: Option<OffsetDateTime>,
    /// When this save was last successfully backed up (UTC). Anchors the
    /// `min_snapshot_interval_secs` floor (ADR 0018, eje A): a new backup is
    /// never scheduled to fire before `last_backup_at + interval`. `None`
    /// until the first success this session. Owned by the kernel now (mapped
    /// to [`kernel::State::last_backup_at`]); the reductor advances it on a
    /// committed backup.
    last_backup_at: Option<OffsetDateTime>,
    /// The window and count of recent commits: the adaptive floor's memory, which
    /// groups a game whose autosave is rewritten every few seconds. They map to
    /// [`kernel::State::burst_since`] and `burst_backups`, and like all the pacing
    /// they live only in memory: when the engine starts a save begins with no burst
    /// and its first copy goes out at once.
    burst_since: Option<OffsetDateTime>,
    burst_backups: u32,
    /// The IO operation in flight for this slot (anti-relaunch, ADR 0021 C.1): while
    /// it is `Some`, the reducer holds ("operation in flight") rather than relaunching
    /// a multi-GB upload or download. It replaces the old `restoring: bool` and now
    /// tells a backup from a restore. The reducer sets it when emitting `Act(Backup)`
    /// or `Act(Restore)`; the shell clears it when it ingests the matching
    /// [`kernel::OpResult`]. It maps 1:1 to [`kernel::State::in_flight`].
    in_flight: Option<kernel::Op>,
    /// The earliest instant for the next backup because of an error backoff (an
    /// upload 429, or exhausted upload retries). `None` means no brake. The
    /// min-interval floor does not live here: the reducer derives it from
    /// `last_backup_at` (see `kernel::reconcile`). An `OffsetDateTime` rather than a
    /// `TokioInstant` because the kernel is sans-IO and compares against `world.now`;
    /// the conversion lives here in the shell (ADR 0021 D.7). It maps to
    /// [`kernel::State::next_backup_at`].
    next_backup_at: Option<OffsetDateTime>,
    /// The earliest instant for the next restore (cooldown, failure backoff or
    /// download throttle backoff). It used to be an `Option<TokioInstant>`; now an
    /// `OffsetDateTime` to match the kernel.
    /// Mapea a [`kernel::State::next_restore_at`].
    next_restore_at: Option<OffsetDateTime>,
    /// The restore failure escalation per cloud version (404, 401 and 429 do not
    /// count). The reducer escalates and resets it on ingesting a result; the shell
    /// reads it to emit the stuck and recovered events. It used to be
    /// `AutoRestoreFailures`, with methods in the shell; now it is the kernel's pure
    /// [`kernel::RestoreFailures`] and the logic lives in the reducer.
    restore_failures: kernel::RestoreFailures,
    /// Last tick's [`kernel::Observation::volume_offline`], only so the change
    /// is logged once instead of every two seconds.
    drive_offline: bool,
    folder_watch: FolderWatch,
    /// The escalation for the 409 reconciliation cannot resolve (the server says
    /// "you are behind" and there is nothing to pull). The reducer escalates it,
    /// resets it and decides when the budget runs out; the shell reads
    /// `needs_attention`'s edge to warn the user. It maps to
    /// [`kernel::State::backup_conflict`].
    backup_conflict: kernel::ConflictStall,
    failure_backoff_until: Option<OffsetDateTime>,
    manual_lifts: kernel::ManualLifts,
    /// The skip-by-set-hash signature of this session's last successful upload
    /// (ADR 0019). Compared against the freshly walked signature before each backup;
    /// an unchanged signature means the watcher fired on a no-op settle, so the
    /// upload is skipped. In-memory only: cross-restart persistence is the CLI's and
    /// desktop's job via `state.json`. It is still the composite
    /// `"<cheap>:<content>"` that `run_backup_with_retry` consumes; its cheap half
    /// feeds the kernel's fingerprint (`synced_fingerprint`).
    last_set_hash: Option<String>,
    /// The `u64` fingerprint of the local content already synced, for the reducer's
    /// "converged means zero actions" invariant (it kills the R2 compression hot
    /// loop). It is the hash of [`Self::last_set_hash`]'s cheap half: the same
    /// function as the fingerprint sampled in the L1 observation, so identical
    /// content gives the same `u64` and the reducer holds. It maps to
    /// [`kernel::State::synced_fingerprint`].
    synced_fingerprint: Option<u64>,
    /// The folder's own mtime (its inode) as seen on the last tick: the gate on L1
    /// sampling. We only re-hash (`walk_source` plus `compute_set_signature`) when
    /// this mtime changed, when the watcher set [`Self::needs_l1`], or on a sweep or
    /// manual copy, never on every tick (ADR 0021 C.1, tiered L0/L1 observation).
    last_l0_mtime: Option<OffsetDateTime>,
    /// Forces the L1 fingerprint to be computed on the next tick even when the L0
    /// mtime has not changed: set by the fs watcher (an in-place rewrite in a
    /// subdirectory does not move the folder's own mtime), by the hourly sweep
    /// (`SweepAll`) and by a manual backup (`BackupNow`). Cleared after sampling.
    needs_l1: bool,
    /// The user asked for this copy by hand (`BackupNow`) and it has not gone out
    /// yet. The backup's launch consumes it to label the version deliberate, which
    /// is what protects it from a burst of automatic copies pushing it out of the
    /// history. It is cleared on launch rather than on completion: if the upload
    /// fails and the reducer retries it, the retry is still the copy the user asked
    /// for.
    manual_requested: bool,
    /// The result of an IO op that just finished, queued for the next `reconcile` to
    /// ingest (clearing `in_flight`, updating the bookkeeping and backoff). In the
    /// inverted model an op finishing is an *input* to the reducer rather than an
    /// event that mutates state on its own. It maps to
    /// [`kernel::Observation::op_result`].
    pending_op_result: Option<kernel::OpResult>,
    /// The answer from the content-addressed anti-relaunch check, queued alongside
    /// the `pending_op_result` of an upload that uploaded nothing because the content
    /// was already on the server (ADR 0021 D.8.3). It maps to
    /// [`kernel::Observation::upload_landed`].
    pending_upload_landed: Option<bool>,
    /// The error chain of the last failed restore, queued alongside a
    /// `pending_op_result` of `Failed`. The reducer does not carry it (its
    /// `OpResult::Failed` carries no string) so the shell keeps it for the
    /// [`AgentEvent::SaveAutoRestoreStuck`] event it emits on crossing the
    /// threshold.
    last_restore_error: Option<String>,
    /// The last unresolvable 409's chain, queued alongside a `pending_op_result` of
    /// `ConflictStalled`. As with [`Self::last_restore_error`]: the reducer carries
    /// no text, and the `BackupNeedsAttention` event has to say why.
    last_conflict_error: Option<String>,
    /// Cloud version this slot is known to be synced to, advanced on a genuine
    /// upload commit and after a successful auto-restore. The reconciliation
    /// sweep passes it to `run_auto_restore`, which skips the download-to-diff
    /// when the server's latest version isn't newer than this. `None` until the
    /// first commit/restore this session (the first sweep then downloads once to
    /// establish the baseline). This is what stops the every-tick re-download
    /// that used to burn the cloud bandwidth quota: a real cross-device update
    /// (another device committed a higher version) still pulls; our own folder
    /// churn no longer does.
    known_version: Option<i64>,
    /// A cross-device update is waiting to land in this slot, but a pull was vetoed
    /// by [`mid_session_reason`]. Set instead of dropping the `ForceRestore`
    /// outright: "the sweep re-runs every tick, so it lands as soon as the session
    /// settles" assumed the session ends. On a Steam Deck it often doesn't: suspend
    /// and resume keeps the game alive across days, and Proton regularly leaves the
    /// process behind after the user quits, so the veto held forever and a save made
    /// on another device only showed up after a Steam restart. Consumed by the
    /// reducer on the first tick where the slot is quiet (game closed, nothing
    /// pending). It maps to [`kernel::State::pull_pending`].
    pull_pending: bool,
    /// Has [`AgentEvent::RestoreDeferred`] already gone out for the update
    /// currently waiting? The reductor re-evaluates the veto every tick, so
    /// without this the feed would take one "waiting" line per save per tick.
    /// Cleared when the game starts (a new session earns a new notice) and when
    /// the deferred pull finally fires. Mapea a
    /// [`kernel::State::deferred_notified`].
    deferred_notified: bool,
    /// A manual restore is writing into the folder until then (see
    /// [`AgentCommand::HoldSave`]). The reconcile skips the slot while it
    /// stands: an upload now would publish a half-restored folder as a version,
    /// and every other device would pull it with a sha that checks out.
    held_until: Option<TokioInstant>,
    /// The head a restore that just let go vouched for, queued for the next
    /// observation. Maps to [`kernel::Observation::adopted_head`].
    adopted_head: Option<i64>,
    /// The save's second folders on this machine ([`crate::mirror`]).
    mirror: SlotMirror,
}

/// What the engine keeps per slot to hold a save's second folders level with
/// its own. The decisions and the copying are [`crate::mirror`]'s; this is the
/// watching and the timing.
#[derive(Default)]
struct SlotMirror {
    folders: Vec<PathBuf>,
    watchers: Vec<(PathBuf, Debouncer<notify::RecommendedWatcher>)>,
    /// When to try again to watch a folder that is missing or could not be
    /// watched.
    rearm_at: Option<TokioInstant>,
    /// A pass is owed: a folder changed, the store changed, or it is the first
    /// look since the engine started.
    due: bool,
    /// Not before this: writes are still arriving, or the last pass asked to
    /// be repeated.
    not_before: Option<TokioInstant>,
    checked_at: Option<TokioInstant>,
    /// The pass in flight. While it runs the slot is left alone, exactly as
    /// while a manual restore holds it: an upload now could publish a folder
    /// that is half copied.
    task: Option<JoinHandle<()>>,
}

impl SlotMirror {
    fn busy(&self) -> bool {
        self.task.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// A write was seen in one of the save's folders.
    fn touched(&mut self) {
        if self.folders.is_empty() {
            return;
        }
        self.due = true;
        self.not_before = Some(TokioInstant::now() + MIRROR_SETTLE);
    }
}

/// How long the save's folders have to stay quiet before files are copied
/// between them. A game writes a save in several steps, and copying in the
/// middle carries half of one across.
const MIRROR_SETTLE: Duration = Duration::from_secs(10);
/// How long before a pass that found a folder in use is repeated.
const MIRROR_RETRY: Duration = Duration::from_secs(30);
/// A look with no event behind it, for the write a watcher missed.
const MIRROR_RECHECK: Duration = Duration::from_secs(10 * 60);
const MIRROR_REARM: Duration = Duration::from_secs(60);

/// The kernel's deterministic RNG seed for this save (ADR 0021 C.2): the throttle
/// backoff's jitter has to be reproducible, so it derives from the `save_id` rather
/// than from `thread_rng`. An injectable replica of the shell's original
/// `hash(id) % 6`.
fn seed_for(save_id: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(save_id, &mut h);
    std::hash::Hasher::finish(&h)
}

/// A process-stable `u64` hash of a set signature. It is only ever compared within
/// one run (the sampled fingerprint against the synced one), so `DefaultHasher` is
/// enough; it needs no cross-restart stability.
fn fingerprint_of(sig: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(sig, &mut h);
    std::hash::Hasher::finish(&h)
}

/// The kernel's fingerprint from the composite `"<cheap>:<content>"` the backup
/// persists: it takes the cheap half (the signature over paths, sizes and mtimes),
/// which is exactly what [`observe_local_fingerprint`] samples. So identical content
/// gives the same `u64`.
fn fingerprint_from_set_hash(composite: &str) -> u64 {
    let cheap = composite.split_once(':').map_or(composite, |(c, _)| c);
    fingerprint_of(cheap)
}

/// L1 sampling (ADR 0021 C.1): it walks the folder and computes the cheap signature
/// (`compute_set_signature`, without reading bytes, the same one the backup's skip
/// uses) hashed to a `u64`. Only called when L0 moved or a hint focused the save.
/// `None` when the folder could not be walked (the reducer then falls back to
/// `has_pending`).
fn observe_local_fingerprint(path: &Path, game_slug: &str) -> Option<u64> {
    // The same shields the backup uses, or the two signatures diverge forever and
    // the reducer sees a pending change that never resolves.
    let files =
        crate::backup::walk_source(path, &crate::backup::SourceFilter::for_slug(game_slug)).ok()?;
    Some(fingerprint_of(&crate::backup::compute_set_signature(
        &files,
    )))
}

/// Builds the slot's durable [`kernel::State`] to hand to the reducer (ADR 0021
/// D.7: the `SaveSlot` to `kernel::State` conversion lives in the shell).
///
/// `is_running` and `last_running_seen` are fed from the already-debounced value
/// `process_poll` maintains (its 6 s sticky, `STRONG_STOP_GRACE_FLOOR_SECS`), so the
/// kernel's stickiness is a passthrough and the grace is not doubled. The reducer
/// owns the rest of the sync fields.
fn state_from_slot(slot: &SaveSlot, config: &AgentConfig, now: OffsetDateTime) -> kernel::State {
    kernel::State {
        track_only: slot.save.track_only,
        restore_enabled: restores_on_its_own(slot, config),
        min_backup_interval_secs: slot
            .save
            .policy
            .min_snapshot_interval_secs
            .unwrap_or(config.min_snapshot_interval_secs),
        // Not on a session seen through correlation alone: that process may be
        // anything that touched the folder, and the user's saves are not held
        // back on a guess. A strong signal corroborating it later turns it on.
        backup_on_close: backs_up_on_close(slot, config) && !slot.weak_session,
        manual_only: config.manual_only,
        is_running: slot.is_running,
        // Passthrough: `process_alive` equals `is_running` in the observation, so
        // the kernel's grace never extends beyond the shell's sticky.
        last_running_seen: if slot.is_running { Some(now) } else { None },
        running_since: slot.running_since,
        has_pending: slot.has_pending,
        last_fs_event_at: slot.last_fs_event_at,
        debounce_until: slot.debounce_until,
        last_restore_at: slot.last_restore_at,
        known_version: slot.known_version,
        synced_fingerprint: slot.synced_fingerprint,
        last_backup_at: slot.last_backup_at,
        burst_since: slot.burst_since,
        burst_backups: slot.burst_backups,
        in_flight: slot.in_flight,
        next_backup_at: slot.next_backup_at,
        failure_backoff_until: slot.failure_backoff_until,
        manual_lifts: slot.manual_lifts,
        next_restore_at: slot.next_restore_at,
        pull_pending: slot.pull_pending,
        deferred_notified: slot.deferred_notified,
        restore_failures: slot.restore_failures,
        backup_conflict: slot.backup_conflict,
    }
}

/// Pours the state the reducer returned back into the slot. It does NOT touch
/// `is_running` or `last_running_seen`: those belong to `process_poll` (detection,
/// the GameStarted and GameStopped events, playtime); the reducer only reads them.
fn apply_state_to_slot(slot: &mut SaveSlot, next: kernel::State) {
    slot.has_pending = next.has_pending;
    slot.last_fs_event_at = next.last_fs_event_at;
    slot.debounce_until = next.debounce_until;
    slot.last_restore_at = next.last_restore_at;
    slot.known_version = next.known_version;
    slot.synced_fingerprint = next.synced_fingerprint;
    slot.last_backup_at = next.last_backup_at;
    slot.running_since = next.running_since;
    slot.burst_since = next.burst_since;
    slot.burst_backups = next.burst_backups;
    slot.in_flight = next.in_flight;
    slot.next_backup_at = next.next_backup_at;
    slot.failure_backoff_until = next.failure_backoff_until;
    slot.manual_lifts = next.manual_lifts;
    slot.next_restore_at = next.next_restore_at;
    slot.pull_pending = next.pull_pending;
    slot.deferred_notified = next.deferred_notified;
    slot.restore_failures = next.restore_failures;
    slot.backup_conflict = next.backup_conflict;
}

/// The cloud-head cache, with the stamp of when it arrived. The pair travels
/// together on purpose: a head with no date cannot be told from a frozen head, and
/// that was exactly ADR 0021 D.10's fault. The poller died, `versions` stayed pinned
/// at v120, and the reducer decided correctly on a lying input, labelling it
/// `converged`.
///
/// Since D.12 it is filled two ways, and that is the structural fix: the engine
/// queries the manifest itself every
/// [`kernel::reconcile::CLOUD_SELF_OBSERVE_AFTER_SECS`]
/// ([`Self::due_for_self_observation`]) and the client's push (`SetCloudVersions`,
/// from the desktop's poller or the CLI's `cloud_live`) remains a latency hint. A
/// live feed refreshes the stamp before the deadline expires, so it suppresses the
/// engine's own query and the cost stays one manifest per interval; a dead poller
/// now only costs latency, not permanent blindness.
#[derive(Debug, Clone)]
struct CloudHeads {
    /// The latest cloud version per `save_id`, exactly as the manifest brought it.
    versions: HashMap<String, i64>,
    /// `(game_slug, label)` → the `save_id` the cloud knows that row by.
    ///
    /// The bridge between the two keys. The cloud identifies a save by name and
    /// this machine by a uuid it made up; `cas_init` takes the uuid and resolves
    /// it by name, so a device whose local id drifted (a re-detected folder, a
    /// rebuilt `state.json`) keeps uploading fine while being unable to find
    /// itself in anything the server hands back. Without this index
    /// `versions.get(local_id)` is `None` forever: the row goes blind to the
    /// cloud (it sees no new versions and can't clear a conflict) and does it
    /// silently, because "absent from the manifest" and "converged" read the
    /// same. That is what left a save fourteen days out of sync in aug-2026.
    aliases: HashMap<(String, String), String>,
    /// What content that head has, per `save_id`: the digest of the manifest the
    /// server publishes (ADR 0021 D.8.3). A version pushed on its own
    /// ([`Self::merge_version`]) leaves it behind, and that is why
    /// [`Self::head_for`] demands the version match before believing it.
    digests: HashMap<String, ServerHead>,
    /// When that feed landed, wherever it came from. `None` means none yet.
    as_of: Option<OffsetDateTime>,
    /// The engine's last attempt to observe the cloud itself, successful or not. It
    /// paces the retries: without this stamp a downed server, or a 401 session, would
    /// have every tick, every two seconds, firing the query again.
    last_attempt_at: Option<OffsetDateTime>,
    /// Is there a cloud to observe? `Some(true)` cloud, `Some(false)` self-hosted,
    /// `None` unresolved (the `/v1/health` probe has not answered yet). Latched: once
    /// resolved it does not take it back, because the agent's `ApiClient` does not
    /// change server within its life.
    is_cloud: Option<bool>,
    /// When this engine started expecting cloud heads. It is the anchor of the
    /// startup allowance the kernel uses to report "I have never heard anything from
    /// the cloud" (ADR 0021 D.11).
    expecting_since: OffsetDateTime,
}

impl CloudHeads {
    fn new(now: OffsetDateTime) -> Self {
        Self {
            versions: HashMap::new(),
            aliases: HashMap::new(),
            digests: HashMap::new(),
            as_of: None,
            last_attempt_at: None,
            is_cloud: None,
            expecting_since: now,
        }
    }

    /// Installs a new feed and stamps its timestamp. A feed with no `digests` leaves
    /// whatever was there (which [`Self::head_for`] will discard if the version no
    /// longer matches).
    fn feed(
        &mut self,
        versions: HashMap<String, i64>,
        aliases: Option<HashMap<(String, String), String>>,
        digests: Option<HashMap<String, ServerHead>>,
        now: OffsetDateTime,
    ) {
        self.versions = versions;
        // Same deal as `digests`: a push that carries no names leaves the ones
        // already here. A stale alias can only point at a row that is no longer
        // in `versions`, and `cloud_id_for` throws it out when it is.
        if let Some(aliases) = aliases {
            self.aliases = aliases;
        }
        if let Some(digests) = digests {
            self.digests = digests;
        }
        self.as_of = Some(now);
    }

    /// The id the cloud knows this save by: ours if it recognises it, otherwise
    /// the row carrying its `(game, label)`, the same two steps the server
    /// itself takes in `resolve_save_row`, in the same order.
    ///
    /// An alias only counts while the row it names is still in this pass's feed;
    /// otherwise it describes a row that has been deleted.
    fn cloud_id_for<'a>(&'a self, save: &'a WatchedSave) -> &'a str {
        if self.versions.contains_key(&save.save_id) {
            return &save.save_id;
        }
        let label = if save.label.is_empty() {
            "default"
        } else {
            save.label.as_str()
        };
        match self
            .aliases
            .get(&(save.game_slug.clone(), label.to_string()))
        {
            Some(id) if self.versions.contains_key(id) => id.as_str(),
            _ => &save.save_id,
        }
    }

    /// A save's head, resolving first which id the cloud knows it by.
    fn version_for(&self, save: &WatchedSave) -> Option<i64> {
        self.versions.get(self.cloud_id_for(save)).copied()
    }

    /// A save's head together with its content, for D.8.3's anti-relaunch check.
    ///
    /// It is only returned when the digest we hold is the one for the version that is
    /// the head right now: a digest paired with an old version would describe content
    /// that is no longer the server's, and believing it would skip an upload that is
    /// genuinely needed. Pairing them rather than keeping two loose maps is what
    /// makes that failure impossible.
    ///
    /// `known` is the version this device is on. A head behind it is the feed from
    /// before our last upload: a game that then writes back what the older version
    /// held would match it, settle there, and have the newer one pulled on top.
    fn head_for(&self, save: &WatchedSave, known: Option<i64>) -> Option<&ServerHead> {
        let id = self.cloud_id_for(save);
        let head = self.digests.get(id)?;
        (self.versions.get(id) == Some(&head.version_num)
            && known.is_none_or(|k| head.version_num >= k))
        .then_some(head)
    }

    /// The anchor for the startup allowance that goes into the
    /// [`kernel::Observation`]: there is only something to wait for when we know
    /// there is a cloud. With no resolved context nothing is claimed, since declaring
    /// blindness without knowing whether the cloud exists would be inventing a
    /// fault.
    fn expected_since(&self) -> Option<OffsetDateTime> {
        (self.is_cloud == Some(true)).then_some(self.expecting_since)
    }

    /// Merge one save's head without replacing the rest of the map.
    ///
    /// SSE delivers one `(save_id, version)` per commit. [`Self::feed`]
    /// replaces the whole map, so a one-row push would wipe every other save.
    /// Does **not** bump `as_of`: a live SSE stream must not suppress the
    /// periodic `list_saves` / cloud-sync pass that keeps the rest of the
    /// library honest.
    fn merge_version(&mut self, save_id: String, version: i64) {
        match self.versions.get(&save_id).copied() {
            Some(known) if known >= version => {}
            _ => {
                self.versions.insert(save_id, version);
            }
        }
    }

    /// Is it time for the engine to fetch the head itself? Two independent brakes:
    ///
    /// - Freshness: with a recent feed (the poller's or our own) there is nothing to
    ///   fetch. That is what stops a healthy client duplicating the GET.
    /// - Pacing: at most one attempt per interval whatever happens, so a downed
    ///   backend gets one attempt every minute and a half rather than one per tick.
    ///
    /// Self-hosted has heads too (`GET /v1/saves`). Skipping that left `cloud_ahead`
    /// stuck on `None` so auto-restore never ran unless the folder was empty.
    fn due_for_self_observation(&self, now: OffsetDateTime) -> bool {
        let stale_enough = |t: OffsetDateTime| {
            (now - t).whole_seconds() >= kernel::reconcile::CLOUD_SELF_OBSERVE_AFTER_SECS
        };
        self.as_of.is_none_or(stale_enough) && self.last_attempt_at.is_none_or(stale_enough)
    }
}

/// The engine observes the cloud (ADR 0021 D.12). One single call to the manifest,
/// rather than a GET per save per tick, whose result comes back into the loop as
/// [`AgentCommand::CloudHeadsObserved`] and from there into the
/// [`kernel::Observation`].
///
/// It runs in its own task so it does not block the agent's `select!`: the
/// `/v1/health` probe and the manifest each have a minute of timeout, and the loop
/// has to keep serving fs events, processes and commands meanwhile.
///
/// Why the engine and not the client: the UI knew about v181 because *it* asked the
/// server; the agent did not, because it depended on a foreign and fragile process
/// pushing it. With that process dead, the engine stayed blind forever with no
/// self-recovery. Observing for itself, a dead poller degrades to "I take until the
/// next interval", C.1's level-triggered property applied to the transport as well.
///
/// Best-effort from end to end: any failure is reported as `versions: None` (the
/// freshness stamp is not set and the blindness stays visible) and retried at the
/// next deadline.
/// How often the engine ships this machine's playtime. Playtime is a daily
/// aggregate, not an event stream, so the only thing a short interval buys is
/// a fresher recap for someone who opens Wrapple right now; 30 min keeps a
/// long session from being invisible without costing more than a couple of
/// requests an hour.
const PLAYTIME_SHIP_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Ship the local playtime breakdown to the account's server.
///
/// **Why the engine and not the window.** Until now the only caller of the
/// playtime push was the Wrapple screen itself, so the hours reached the server
/// only when a user opened the recap, which meant the recap showed real hours
/// exclusively to people who had already opened it before. Everyone else saw
/// zero and concluded it was broken. The store has always accrued correctly in
/// `process_poll`; it was the delivery that depended on someone looking. Same
/// lesson as D.12: an engine that needs a client alive to do its job is an
/// engine that goes quiet the moment the window closes.
///
/// Gated on `prefs.wrapple_telemetry`, read fresh so flipping the switch takes
/// effect within one interval. Off means nothing is sent: the daemon does not
/// report the fact that it is off, which would be exactly the telemetry the
/// user just declined.
///
/// Best-effort: any failure is a debug line and a retry next interval.
async fn ship_playtime(api: ApiClient, path: Option<PathBuf>) {
    // Unreadable prefs mean the default (on), same as everywhere else the
    // engine reads them: a missing file must not silently revoke consent the
    // user never withdrew.
    let allowed = crate::prefs::Prefs::load_default()
        .map(|(p, _)| p.wrapple_telemetry)
        .unwrap_or(true);
    if !allowed {
        return;
    }
    let Some(path) = path else { return };
    let store = crate::playtime::PlaytimeStore::load(&path);
    let body = crate::cloud_account::PlaytimeUploadBody::of(&store);
    if body.rows.is_empty() {
        return;
    }
    match api.push_playtime(&body).await {
        Ok(()) => tracing::debug!("agent: playtime shipped"),
        Err(e) => tracing::debug!(error = %e, "agent: playtime ship failed; retrying next round"),
    }
}

/// What one pass over the cloud's manifest says of every save. The three come from
/// the same pass on purpose: a digest or a name from another one would describe a
/// version that is no longer the head.
#[derive(Debug, Clone, Default)]
pub struct ManifestHeads {
    /// The latest version, by the id the cloud knows the save by.
    pub versions: HashMap<String, i64>,
    /// See [`CloudHeads::aliases`].
    pub aliases: HashMap<(String, String), String>,
    /// See [`CloudHeads::digests`].
    pub digests: HashMap<String, ServerHead>,
}

impl From<crate::api::CloudManifest> for ManifestHeads {
    fn from(manifest: crate::api::CloudManifest) -> Self {
        let mut heads = Self::default();
        for e in manifest.saves {
            heads
                .versions
                .insert(e.save_id.clone(), e.latest_version_num);
            // The cloud holds one row per (user, game, label), so the key is unique
            // by construction; an empty label is the server's "default" (see
            // `resolve_save_row`).
            let label = if e.label.is_empty() {
                "default".to_string()
            } else {
                e.label
            };
            heads
                .aliases
                .insert((e.game_slug, label), e.save_id.clone());
            heads.digests.insert(
                e.save_id,
                ServerHead {
                    version_num: e.latest_version_num,
                    digest: e.latest_sha256,
                },
            );
        }
        heads
    }
}

fn heads_from_selfhosted_saves(
    saves: Vec<crate::api::Save>,
) -> (HashMap<String, i64>, HashMap<(String, String), String>) {
    let mut versions = HashMap::with_capacity(saves.len());
    let mut aliases = HashMap::with_capacity(saves.len());
    for e in saves {
        let Some(v) = e.latest_version_num else {
            continue;
        };
        let id = e.id.to_string();
        versions.insert(id.clone(), v);
        aliases.insert(
            (
                e.game_slug.to_string(),
                if e.label.is_empty() {
                    "default".to_string()
                } else {
                    e.label
                },
            ),
            id,
        );
    }
    (versions, aliases)
}

async fn observe_cloud_heads(api: ApiClient, cmd_tx: mpsc::Sender<AgentCommand>) {
    // The probe is cached after the first success; a failure is NOT cached, so the
    // next attempt asks again.
    let cloud = api.is_cloud().await;
    // Read AFTER the probe so "self-hosted" can be told from "it could not be
    // resolved": `is_cloud()` collapses both into `false`.
    let is_cloud = api.probed_is_cloud();
    let observed = if cloud {
        match api.cloud_sync().await {
            Ok(manifest) => {
                let ManifestHeads {
                    versions,
                    aliases,
                    digests,
                } = manifest.into();
                tracing::debug!(count = versions.len(), "agent: observed cloud heads");
                Some((versions, aliases, digests))
            }
            Err(e) => {
                // A warn rather than a debug: since D.12 this is the main route for
                // observing the cloud, and it going quiet is exactly the fault that
                // cost two dogfooding sessions to find.
                tracing::warn!(error = %e, "agent: couldn't observe the cloud head");
                None
            }
        }
    } else if is_cloud == Some(false) {
        match api.list_saves(None).await {
            Ok(saves) => {
                let (versions, aliases) = heads_from_selfhosted_saves(saves);
                tracing::debug!(count = versions.len(), "agent: observed self-hosted heads");
                Some((versions, aliases, HashMap::new()))
            }
            Err(e) => {
                tracing::warn!(error = %e, "agent: couldn't observe self-hosted heads");
                None
            }
        }
    } else {
        tracing::debug!("agent: cloud head observation skipped, server mode unresolved");
        None
    };
    let (versions, aliases, digests) = match observed {
        Some((versions, aliases, digests)) => (Some(versions), Some(aliases), Some(digests)),
        None => (None, None, None),
    };
    let _ = cmd_tx
        .send(AgentCommand::CloudHeadsObserved {
            versions,
            aliases,
            digests,
            is_cloud,
        })
        .await;
}

/// How long a tracked folder has to be gone before the user hears of it. Some
/// games delete theirs and build it again on the way in or out, and an automatic
/// restore brings one back in seconds.
const FOLDER_GONE_AFTER: time::Duration = time::Duration::minutes(2);

/// Whether a save's folder is there, and whether its absence has been told.
#[derive(Debug, Clone, Default, PartialEq)]
struct FolderWatch {
    seen: bool,
    gone_since: Option<OffsetDateTime>,
    told: bool,
}

impl FolderWatch {
    /// One look at the folder. `true` the one time its absence becomes news.
    /// `expected` is whether it ever held a save this machine knows of: a game just
    /// linked from the cloud has no folder yet, and nothing was lost.
    fn look(
        &mut self,
        missing: bool,
        coming_back: bool,
        expected: bool,
        now: OffsetDateTime,
    ) -> bool {
        if !missing {
            *self = Self {
                seen: true,
                ..Self::default()
            };
            return false;
        }
        if coming_back || !(self.seen || expected) {
            self.gone_since = None;
            return false;
        }
        let since = *self.gone_since.get_or_insert(now);
        if self.told || now - since < FOLDER_GONE_AFTER {
            return false;
        }
        self.told = true;
        true
    }
}

/// The save's folder, when this tick is the one to say that it is gone.
fn folder_gone(
    slot: &mut SaveSlot,
    obs: &kernel::Observation,
    now: OffsetDateTime,
) -> Option<hoard_core::ipc::MissingFolder> {
    if slot.save.track_only || obs.volume_offline {
        return None;
    }
    let folder = crate::filegroup::folder_of(&slot.save.local_path);
    let missing = obs.local_empty && !folder.exists();
    let restoring = slot.in_flight == Some(kernel::Op::Restore);
    let expected = slot.known_version.is_some();
    if !slot.folder_watch.look(missing, restoring, expected, now) {
        return None;
    }
    tracing::warn!(
        save_id = %slot.save.save_id,
        game_slug = %slot.save.game_slug,
        path = %folder.display(),
        "agent: a tracked folder is gone"
    );
    Some(hoard_core::ipc::MissingFolder {
        save_id: slot.save.save_id.clone(),
        game_slug: slot.save.game_slug.clone(),
        label: slot.save.label.clone(),
        folder,
        just_now: slot.folder_watch.seen,
    })
}

/// Samples the world for one slot and builds the tick's [`kernel::Observation`]
/// (ADR 0021 C.1). L0 (the folder's own mtime plus emptiness) is cheap every tick;
/// L1 (the fingerprint) is only computed when L0 moved, the watcher set `needs_l1`,
/// or a sweep or manual copy forced it, never re-hashing everything every tick.
fn observe_slot(
    slot: &mut SaveSlot,
    cloud: &CloudHeads,
    config: &AgentConfig,
) -> kernel::Observation {
    let folder_mtime = folder_own_mtime(&slot.save.local_path);
    let local_empty = is_path_empty_or_missing(&slot.save.local_path);
    let volume_offline = local_empty
        && crate::roots::volume_offline(&crate::filegroup::folder_of(&slot.save.local_path));
    if volume_offline != slot.drive_offline {
        slot.drive_offline = volume_offline;
        if volume_offline {
            tracing::info!(
                save_id = %slot.save.save_id,
                game_slug = %slot.save.game_slug,
                path = %slot.save.local_path.display(),
                "agent: the drive this save lives on is not connected; waiting for it"
            );
        } else {
            tracing::info!(
                save_id = %slot.save.save_id,
                game_slug = %slot.save.game_slug,
                "agent: the save's drive is back"
            );
        }
    }
    let l0_changed = folder_mtime != slot.last_l0_mtime;
    slot.last_l0_mtime = folder_mtime;
    let compute_l1 = !slot.save.track_only && !local_empty && (l0_changed || slot.needs_l1);
    slot.needs_l1 = false;
    let local_fingerprint = if compute_l1 {
        observe_local_fingerprint(&slot.save.local_path, &slot.save.game_slug)
    } else {
        None
    };
    kernel::Observation {
        folder_mtime,
        folder_size: None,
        local_empty,
        volume_offline,
        local_fingerprint,
        // The process state belongs to `process_poll` (already with its 6 s sticky);
        // here it is a passthrough for the kernel's stickiness.
        process_alive: slot.is_running,
        // The lock probe: "the game is writing the save NOW", said by the filesystem
        // rather than by matching a process. Probe when the game is not known to be
        // running (for restore vetoes and untracked processes), or when a mid-session
        // backup is pending with `backup_on_close` disabled so Windows does not try
        // to upload a file the game still holds locked. On POSIX this is always false.
        save_files_locked: !slot.save.track_only
            && (!slot.is_running || (slot.has_pending && !backs_up_on_close(slot, config)))
            && crate::locks::any_file_locked(&slot.save.local_path),
        cloud_version: cloud.version_for(&slot.save),
        // The stamp belongs to the *feed*, not to the save: the manifest arrives
        // whole, so a save missing from it has `cloud_version: None` with an equally
        // fresh stamp. That is what lets the kernel tell "converged" from "blind"
        // (ADR 0021 D.10).
        cloud_version_as_of: cloud.as_of,
        // And this is what lets it tell "there is no cloud to look at" from "there
        // is a cloud and I have known nothing about it since boot" (D.11).
        cloud_feed_expected_since: cloud.expected_since(),
        watching_since: Some(cloud.expecting_since),
        // The fs watcher marks `has_pending` and `last_fs_event_at` on the slot
        // directly (see the `fs_rx` branch), so there is no need to re-mark through
        // `fs_event` here; the reducer reads them from the state.
        fs_event: false,
        op_result: slot.pending_op_result.take(),
        // The content-addressed anti-relaunch check (ADR 0021 D.8.3): it is answered
        // by the upload's executor, since it is IO and the kernel does none, by
        // comparing the local content against the server's head digest. `Some(true)`
        // means the upload a restart left half done did land, so there is nothing to
        // re-upload and the reducer only has to record the version. `None` means it
        // was not checked (nobody uploaded anything this tick).
        upload_landed: slot.pending_upload_landed.take(),
        adopted_head: slot.adopted_head.take(),
        backup_requested: slot.manual_requested,
    }
}

/// Whether this save may pull a cloud version without being asked: its preset,
/// or the global mode. Never in "everything by hand", whatever the preset says.
fn restores_on_its_own(slot: &SaveSlot, config: &AgentConfig) -> bool {
    !config.manual_only
        && slot
            .save
            .policy
            .auto_restore
            .unwrap_or(config.auto_restore || config.global_sync)
}

/// Whether this save waits for its game to close before backing up: its own
/// answer, or failing that the global one.
fn backs_up_on_close(slot: &SaveSlot, config: &AgentConfig) -> bool {
    slot.save
        .policy
        .backup_on_close
        .unwrap_or(config.backup_on_close)
}

/// The reconciliation step (ADR 0021 C.1, Slice 2b): the inverted authority. For
/// each slot: sample the world, build the [`kernel::Observation`], call the pure
/// reducer [`kernel::reconcile`], pour the state back, run the
/// [`kernel::Decision`]s (`Act` goes to IO, `Hold` gets its reason logged). Zero
/// policy here: every sync decision (backup, restore, defer, veto, cooldown,
/// backoff, throttle, min-interval) is taken by the reducer. The tick is the source
/// of truth; fs, realtime and op events only left hints on the slot that bring this
/// step forward.
#[allow(clippy::too_many_arguments)]
fn reconcile_all(
    slots: &mut HashMap<String, SaveSlot>,
    api: &ApiClient,
    events_tx: &mpsc::Sender<AgentEvent>,
    cmd_tx: &mpsc::Sender<AgentCommand>,
    config: &AgentConfig,
    done_tx: &mpsc::Sender<BackupDone>,
    cloud: &CloudHeads,
) {
    let now = OffsetDateTime::now_utc();
    let ids: Vec<String> = slots.keys().cloned().collect();
    let mut gone = Vec::new();
    for id in ids {
        // The slot may have vanished between iterations (not here, but for hygiene).
        let Some(slot) = slots.get_mut(&id) else {
            continue;
        };
        if let Some(until) = slot.held_until {
            if TokioInstant::now() < until {
                tracing::debug!(save_id = %id, "agent: reconcile skipped, a restore holds this save");
                continue;
            }
            slot.held_until = None;
            tracing::info!(save_id = %id, "agent: the restore's hold lapsed without being released");
        }
        if mirror_gate(slot, config, cmd_tx) {
            continue;
        }
        // A pre-reducer snapshot to derive the observability events (stuck and
        // recovered) from `restore_failures`' delta.
        let was_stuck = slot.restore_failures.stuck_notified;
        let was_parked = slot.restore_failures.parked;
        let err_for_stuck = slot.last_restore_error.take();
        let was_blocked = slot.backup_conflict.needs_attention;
        let err_for_conflict = slot.last_conflict_error.take();

        let world = kernel::World {
            now,
            seed: seed_for(&id),
        };
        let obs = observe_slot(slot, cloud, config);
        gone.extend(folder_gone(slot, &obs, now));
        let state = state_from_slot(slot, config, now);
        let (next, decisions) = kernel::reconcile::reconcile(&state, &obs, world);
        // Read before the state is moved into the slot: it is when the copy can
        // next go out, and the shell owes the user that number (see the
        // `Hold` arm below).
        let floor = kernel::reconcile::backup_floor(&next);
        let nothing_to_upload = kernel::reconcile::nothing_to_upload(&next, &obs);
        // Read while `slot` is still borrowed: `execute_action` takes the whole
        // map, so the head has to be resolved and cloned before that.
        let server_head = cloud.head_for(&slot.save, slot.known_version).cloned();
        apply_state_to_slot(slot, next);

        // The stuck and recovered events come purely from the failure escalation's
        // delta. The reducer decides (it escalates on ingesting a `Failed`, resets on
        // an `Ok` or on a new cloud version); the shell only translates the edge into
        // UI events (ADR 0021 C.5: the veto or failure is first-class and visible).
        // With no gate on the result type, so the reset on a new version, which no
        // longer arrives as an op, also announces the recovery.
        if !was_parked && slot.restore_failures.parked {
            tracing::info!(
                save_id = %id,
                game_slug = %slot.save.game_slug,
                version = ?slot.restore_failures.version,
                "agent: auto-restore parked: the cloud copy has nothing an automatic restore writes into this empty folder; waiting for a new version"
            );
        }
        let now_stuck = slot.restore_failures.stuck_notified;
        if !was_stuck && now_stuck {
            let _ = events_tx.try_send(AgentEvent::SaveAutoRestoreStuck {
                save_id: id.clone(),
                game_slug: slot.save.game_slug.clone(),
                failures: slot.restore_failures.consecutive,
                error: err_for_stuck.unwrap_or_default(),
            });
        }
        if was_stuck && !now_stuck {
            tracing::info!(
                save_id = %id,
                "agent: auto-restore escalation cleared, save recovered"
            );
            let _ = events_tx.try_send(AgentEvent::SaveAutoRestoreRecovered {
                save_id: id.clone(),
                game_slug: slot.save.game_slug.clone(),
            });
        }

        // And the same for an upload stuck on a conflict with no way out: the reducer
        // decides when the budget runs out and when it is released (a successful copy,
        // a new cloud head, or the user asking by hand); the shell only translates the
        // edge into events. The warning coming off the SAME flag that brakes the
        // upload is what stops the UI calling a save stuck while it uploads fine, or
        // staying quiet about one that does not.
        let now_blocked = slot.backup_conflict.needs_attention;
        if !was_blocked && now_blocked {
            tracing::warn!(
                save_id = %id,
                game_slug = %slot.save.game_slug,
                conflicts = slot.backup_conflict.consecutive,
                "agent: giving up on this upload, the conflict needs the user"
            );
            let _ = events_tx.try_send(AgentEvent::BackupNeedsAttention {
                save_id: id.clone(),
                game_slug: slot.save.game_slug.clone(),
                label: slot.save.label.clone(),
                conflicts: slot.backup_conflict.consecutive,
                error: err_for_conflict.unwrap_or_default(),
            });
        }
        if was_blocked && !now_blocked {
            tracing::info!(
                save_id = %id,
                "agent: upload conflict cleared, this save can sync again"
            );
            let _ = events_tx.try_send(AgentEvent::BackupAttentionCleared {
                save_id: id.clone(),
                game_slug: slot.save.game_slug.clone(),
            });
        }

        for decision in decisions {
            match decision {
                kernel::Decision::Act(action) => execute_action(
                    slots,
                    &id,
                    action,
                    api,
                    events_tx,
                    cmd_tx,
                    config,
                    done_tx,
                    server_head.clone(),
                ),
                kernel::Decision::Hold { reason } => {
                    tracing::debug!(save_id = %id, reason, "agent: reconcile hold");
                    if kernel::reconcile::hold_is_paced_backup(reason) {
                        announce_backup_wait(slots, &id, floor, now, events_tx);
                    } else if reason == kernel::reconcile::HOLD_BACKUP_UNTIL_CLOSE
                        || reason == kernel::reconcile::HOLD_BACKUP_MANUAL
                    {
                        // No time to count down to: the close is the deadline.
                        // Nothing was announced for it (see the `fs_rx` branch).
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                        }
                    }
                }
            }
        }

        // The debounce's time has come and the write it announced left nothing to
        // upload, so no backup will close the countdown it put on screen.
        if nothing_to_upload {
            if let Some(slot) = slots.get_mut(&id) {
                let due = slot.next_scheduled_backup_at.is_some_and(|t| t <= now);
                if due && slot.in_flight.is_none() {
                    slot.next_scheduled_backup_at = None;
                    slot.debounce_until = None;
                    slot.first_pending_event_at = None;
                    let _ = events_tx.try_send(AgentEvent::BackupUnchanged {
                        save_id: id.clone(),
                    });
                }
            }
        }
    }
    if !gone.is_empty() {
        let _ = events_tx.try_send(AgentEvent::SaveFoldersMissing { saves: gone });
    }
}

/// Show a deferred backup instead of just logging it.
///
/// The reducer can hold an upload for a full minute (the adaptive floor under
/// a game that rewrites its autosave in a loop) and until now that hold was a
/// `debug!` line and nothing else. The first attempt at a floor was a fixed one
/// for everybody and had to be reverted for exactly this: it was invisible, and
/// what reached support was "Hoard isn't picking up my changes". A conditional
/// floor that nobody can see fails the same way, only to fewer people.
///
/// `next_scheduled_backup_at` is where the answer belongs: the overlay's "next
/// copy in Xs" and the Settings diagnostics both read it already, and the
/// debounce timer writes the same field. It is cleared when the upload actually
/// starts, so a stale deadline can't outlive the wait.
///
/// The `BackupScheduled` event that goes with it is announced on the rising
/// edge only. The reducer holds on **every** tick while the floor stands (every
/// two seconds), and re-announcing each time is what used to flood the feed
/// with orphan "queued" rows for a game that autosaves every second.
fn announce_backup_wait(
    slots: &mut HashMap<String, SaveSlot>,
    id: &str,
    floor: Option<OffsetDateTime>,
    now: OffsetDateTime,
    events_tx: &mpsc::Sender<AgentEvent>,
) {
    let Some(floor) = floor else { return };
    let Some(slot) = slots.get_mut(id) else {
        return;
    };
    // Only a save with something to upload is waiting for anything. Holding a
    // save with nothing pending is the ordinary quiet state, not a queue.
    if !slot.has_pending {
        return;
    }
    let remaining = floor - now;
    if !remaining.is_positive() {
        return;
    }
    let already_announced = slot.next_scheduled_backup_at.is_some();
    slot.next_scheduled_backup_at = Some(floor);
    if already_announced {
        return;
    }
    let _ = events_tx.try_send(AgentEvent::BackupScheduled {
        save_id: id.to_string(),
        delay_ms: (remaining.whole_milliseconds().max(0)) as u64,
        // The same reason the debounce announces with, so the desktop's
        // "queued, waiting" surface needs no new variant on the wire (ADR 0021
        // C.6): what tells the two apart there is the delay being longer than a
        // debounce, which is precisely what this is.
        reason: BackupReason::FilesystemSettled,
    });
}

/// Runs a [`kernel::Action`] the reducer asked for: the decision-to-IO translation.
/// `Pull` and `Restore` share one executor (`spawn_auto_restore` into
/// `run_auto_restore`) so they do not become two diverging paths for retry,
/// throttle and integrity, which is exactly what the 429 was (ADR 0021 D.7).
#[allow(clippy::too_many_arguments)]
fn execute_action(
    slots: &mut HashMap<String, SaveSlot>,
    id: &str,
    action: kernel::Action,
    api: &ApiClient,
    events_tx: &mpsc::Sender<AgentEvent>,
    cmd_tx: &mpsc::Sender<AgentCommand>,
    config: &AgentConfig,
    done_tx: &mpsc::Sender<BackupDone>,
    head: Option<ServerHead>,
) {
    match action {
        kernel::Action::Backup => {
            execute_backup(slots, id, api, events_tx, cmd_tx, config, done_tx, head);
        }
        // Pull and Restore: different kernel intents, one executor.
        kernel::Action::Restore | kernel::Action::Pull => {
            execute_restore(slots, id, api, events_tx, cmd_tx, config);
        }
        // A UI notice, nothing more. The flush that used to live here (uploading what
        // was pending so the cloud stopped being ahead) was policy in the shell: the
        // reducer held the pull and returned before the backup branch, so the shell
        // unstuck the (has_pending, cloud_ahead) pair by hand. Now the reducer itself
        // emits `Backup` on the same tick it defers the pull (ADR 0021 D.8.1), so all
        // that is left here is the notification.
        kernel::Action::DeferPull => {
            let Some(game_slug) = slots.get(id).map(|s| s.save.game_slug.clone()) else {
                return;
            };
            tracing::info!(
                save_id = %id,
                "agent: cross-device update deferred mid-session; pulls when the folder settles"
            );
            let _ = events_tx.try_send(AgentEvent::RestoreDeferred {
                save_id: id.to_string(),
                game_slug,
                reason: "mid-session".to_string(),
            });
        }
        // The deadline already lives in `next_backup_at` and `next_restore_at`; the
        // shell does not retry until it is crossed. This only records it.
        kernel::Action::Throttle { until } => {
            tracing::info!(save_id = %id, ?until, "agent: throttled, backing off until deadline");
        }
    }
}

/// Launches the backup (local to cloud upload) the reducer asked for. `in_flight`
/// was already marked `Some(Backup)` by the reducer, so anti-relaunch protects it
/// from firing again. On finishing, `run_backup_with_retry` reports through
/// `done_tx` or `RetryBackupAfterFailure` and the shell turns it into an `OpResult`
/// for the next tick.
#[allow(clippy::too_many_arguments)]
fn execute_backup(
    slots: &mut HashMap<String, SaveSlot>,
    id: &str,
    api: &ApiClient,
    events_tx: &mpsc::Sender<AgentEvent>,
    cmd_tx: &mpsc::Sender<AgentCommand>,
    config: &AgentConfig,
    done_tx: &mpsc::Sender<BackupDone>,
    // What content the server publishes as this save's head, when we know it: it is
    // what lets us spot that the upload a daemon restart left half done had already
    // landed (ADR 0021 D.8.3).
    head: Option<ServerHead>,
) {
    let Some(slot) = slots.get_mut(id) else {
        return;
    };
    // `in_flight` was already set to `Some(Backup)` by the reducer (the only route
    // that emits `Act(Backup)`), so anti-relaunch covers this upload without the
    // shell touching sync state.
    //
    // The previous upload, if there was one, has already finished: the reducer does
    // not re-emit Backup with `in_flight` set. Cancel any pending fs debounce timer,
    // since its job (the nudge) no longer applies and the upload starts now.
    if let Some(p) = slot.pending.take() {
        p.abort();
    }
    slot.next_scheduled_backup_at = None;
    // From here on it marks a write this upload may have missed.
    slot.first_pending_event_at = None;
    let save = slot.save.clone();
    let prev_set_hash = slot.last_set_hash.clone();
    let base_version = slot.known_version;
    let max_retries = config.max_retries;
    let auto_restore = restores_on_its_own(slot, config);
    let conflict_root = config.conflict_root.clone();
    let conflict_retention_days = config.conflict_retention_days;
    let origin = if std::mem::take(&mut slot.manual_requested) {
        VersionOrigin::Manual
    } else {
        VersionOrigin::Automatic
    };
    let api = api.clone();
    let events_tx = events_tx.clone();
    let done_tx = done_tx.clone();
    let cmd_tx = cmd_tx.clone();
    tracing::info!(save_id = %id, "agent: reconcile → backup");
    tokio::spawn(async move {
        run_backup_with_retry(
            api,
            save,
            prev_set_hash,
            base_version,
            head,
            origin,
            events_tx,
            done_tx,
            cmd_tx,
            max_retries,
            auto_restore,
            conflict_root,
            conflict_retention_days,
        )
        .await;
    });
}

/// Launches the restore (cloud to local, conflict-aware) the reducer asked for.
/// `in_flight` was already set to `Some(Restore)` and `next_restore_at` armed the
/// cooldown, both by the reducer; the result comes back as `AutoRestoreFinished`
/// and then an `OpResult`.
fn execute_restore(
    slots: &HashMap<String, SaveSlot>,
    id: &str,
    api: &ApiClient,
    events_tx: &mpsc::Sender<AgentEvent>,
    cmd_tx: &mpsc::Sender<AgentCommand>,
    config: &AgentConfig,
) {
    let (save, known_version, synced_set_hash) = match slots.get(id) {
        Some(s) => (s.save.clone(), s.known_version, s.last_set_hash.clone()),
        None => return,
    };
    tracing::info!(save_id = %id, "agent: reconcile → restore");
    spawn_auto_restore(
        save,
        api.clone(),
        events_tx.clone(),
        cmd_tx.clone(),
        config.conflict_root.clone(),
        config.conflict_retention_days,
        known_version,
        synced_set_hash,
        // Authoritative: the reducer already decided there is something to pull
        // (empty, or the cloud ahead), so look for the real head rather than trusting
        // a cache that may be a tick stale. The internal version gate makes it free
        // when we are already up to date.
        None,
        None,
    );
}

async fn run_agent(
    api: ApiClient,
    mut config: AgentConfig,
    mut cmd_rx: mpsc::Receiver<AgentCommand>,
    cmd_tx: mpsc::Sender<AgentCommand>,
    events_tx: mpsc::Sender<AgentEvent>,
) {
    let mut slots: HashMap<String, SaveSlot> = HashMap::new();

    // Latest cloud version per save id. Since ADR 0021 D.12 the engine keeps
    // this fresh **itself** (`observe_cloud_heads`: cloud `/v1/cloud/sync` or
    // self-hosted `/v1/saves`); the client-side pollers' `SetCloudVersions`
    // / SSE `ForceRestore` push is a latency hint on top. Lets the
    // reconciliation sweep version-gate locally instead of having each
    // `run_auto_restore` re-fetch the manifest.
    let mut cloud_heads = CloudHeads::new(OffsetDateTime::now_utc());
    // The cloud observation in flight, if any. A `JoinHandle` rather than a boolean
    // on purpose: `is_finished()` is also true when the task dies on a panic or gets
    // cancelled, so the slot cannot stay "occupied" forever, which is exactly how the
    // desktop's poller went quiet (D.11) and how its whole task disappeared (D.12).
    let mut cloud_probe: Option<JoinHandle<()>> = None;

    // The playtime upload in flight, with its deadline. The same `JoinHandle` rather
    // than a boolean as `cloud_probe`, and for the same reason: a task that dies on a
    // panic must not leave the slot occupied forever. The first upload goes out on the
    // first tick (we do not wait half an hour for a freshly started machine to report
    // what it already had on disk).
    let mut playtime_ship: Option<JoinHandle<()>> = None;
    let mut playtime_ship_due = tokio::time::Instant::now();

    // Channel used by every fs watcher: debounced events all funnel here
    // and we route them by path. mpsc::unbounded would be fine since the
    // debouncer already throttles, but we cap at 256 to be defensive.
    let (fs_tx, mut fs_rx) = mpsc::channel::<PathBuf>(256);

    // Backup tasks signal completion (committed / no-op / conflict-settled) so
    // the agent loop can feed it into the reductor as an `OpResult`. Cap matches
    // `cmd_rx`.
    let (done_tx, mut done_rx) = mpsc::channel::<BackupDone>(64);

    // The out-of-band reconciliation nudge (ADR 0021 C.1: events are hints that only
    // bring a tick forward). The fs debounce timer fires it when a write settles; the
    // loop then runs `reconcile_all` without waiting for the next `poll.tick()`. The
    // nudges coalesce (the queue is drained before reconciling) so a burst of
    // autosaves does not fire a burst of reconciliations.
    let (nudge_tx, mut nudge_rx) = mpsc::channel::<()>(64);

    // Process watcher: periodic poll. We refresh only the bits we care
    // about (process names + exe paths) to keep CPU near zero when idle.
    let mut sys =
        System::new_with_specifics(RefreshKind::new().with_processes(proc_refresh_kind()));
    let active_poll = Duration::from_secs(config.poll_secs.max(1));
    let idle_poll = active_poll.saturating_mul(IDLE_POLL_MULT);
    let mut poll = tokio::time::interval(active_poll);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Start fast so a game already open at launch is caught on the first tick;
    // `process_poll`'s return value drives the fast↔idle cadence thereafter.
    let mut polling_fast = true;

    // Detection (phase 3, ADR 0020): the process-to-write correlation store. When a
    // watched save is rewritten, we record which game process was alive. Today it
    // feeds attribution and learning over already-tracked saves; the observer over
    // `roots.rs`' broad roots, for DISCOVERING new folders, is the next and heavier
    // step and stays out of this wiring.
    let corr_path = crate::correlation::CorrelationStore::default_path().ok();
    let mut corr_store = corr_path
        .as_deref()
        .map(crate::correlation::CorrelationStore::load)
        .unwrap_or_default();
    let mut last_corr_sample: HashMap<String, tokio::time::Instant> = HashMap::new();

    // Playtime: real hours per local day. It is fed on every poll tick with the saves
    // whose game process is still alive (see `process_poll`). It adopts the legacy
    // global file into the active context once before loading, so the main account
    // keeps its history and the rest start empty (the store resolves per sync
    // context).
    if let Err(e) = crate::playtime::PlaytimeStore::migrate_legacy_into_current_context() {
        tracing::debug!(error = %e, "agent: legacy playtime migration skipped");
    }
    let playtime_path = crate::playtime::PlaytimeStore::default_path().ok();
    let mut playtime = playtime_path
        .as_deref()
        .map(crate::playtime::PlaytimeStore::load)
        .unwrap_or_default();

    // Detection (phase 3, ADR 0020): the untracked-candidate probe. It maps each
    // candidate folder to the last maximum mtime observed. When one goes up (a new
    // write) and a game is alive, it records the correlation. The `None` baseline is
    // seeded on the first tick without recording anything, so a pre-existing recent
    // file is not confused with a freshly observed write.
    let mut probes: HashMap<PathBuf, Option<std::time::SystemTime>> = HashMap::new();

    // PIDs we've already flagged as heavy untracked games this session (see
    // `AgentEvent::HeavyProcessDetected`). Keeps the immediate-scan trigger to
    // one event per process; `process_poll` prunes exited PIDs each tick so a
    // relaunch re-triggers.
    let mut reported_heavy: HashSet<Pid> = HashSet::new();
    // The cross-tick state of correlation detection (the WEAK signal), which is now
    // a PID transition rather than presence plus CPU: `prev_pids` is the previous
    // tick's snapshot of live PIDs (to know which were BORN this tick) and
    // `corr_running` maps `save_id` to the `(pid, start_time)` of the process keeping
    // that slot "running" today. A resident (a chat client since boot) is never new,
    // so it never fires "it started"; the slot stops when its PID dies.
    let mut prev_pids: HashSet<Pid> = HashSet::new();
    let mut corr_running: HashMap<String, (Pid, u64)> = HashMap::new();

    // Playtime "only what you play": an index from Steam folder to slug for the
    // installed library. The poll attributes hours to any Steam game that runs,
    // tracked or not. It is rebuilt on a TTL (see `playtime_index`); empty until the
    // first `refresh_if_stale`.
    let mut steam_index = crate::playtime_index::SteamPlaytimeIndex::new();
    // What Steam says it runs, from its own log. Inside the Flatpak the process
    // table is the sandbox's and this is the one thing that still sees a game;
    // elsewhere it backs the process table up, by AppID and with Steam's exact
    // start and end.
    let mut steam_log = crate::steam_log::SteamLog::default();

    // The date of the second-folders store as last read ([`refresh_mirrors`]).
    let mut mirror_store_seen: Option<std::time::SystemTime> = None;

    tracing::info!(
        debounce_secs = config.debounce_secs,
        poll_secs = config.poll_secs,
        max_retries = config.max_retries,
        "agent: started"
    );

    loop {
        tokio::select! {
            // ----- Commands from the host -----
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(AgentCommand::AddSave(save)) => {
                        // handle_add registers the slot, arms the watcher and, when
                        // the folder already holds content diverging from what is
                        // synced, seeds `has_pending` for the initial baseline. The
                        // decision (restore into empty, upload the baseline, veto for
                        // the session) is taken by the reducer in the reconcile
                        // below; the recency veto covers the "folder touched
                        // recently" case that used to be deferred by hand.
                        let added = save.save_id.clone();
                        handle_add(&mut slots, *save, &fs_tx);
                        refresh_mirrors(&mut slots, &fs_tx, Some(&added));
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::MirrorDone { id, report }) => {
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.mirror.task = None;
                            if report.retry {
                                slot.mirror.due = true;
                                slot.mirror.not_before = Some(TokioInstant::now() + MIRROR_RETRY);
                            }
                            // Its own watcher says the same a moment later. This
                            // covers a folder whose watcher never armed.
                            if report.wrote_primary {
                                slot.has_pending = true;
                                slot.needs_l1 = true;
                            }
                        }
                    }
                    Some(AgentCommand::RearmWatcher(id)) => {
                        // Auto-restore created files where there were none, so
                        // the watcher we built (or skipped) on AddSave needs
                        // to be rebuilt against the now-existing directory.
                        if let Some(slot) = slots.get_mut(&id) {
                            arm_watcher(slot, &fs_tx);
                        }
                    }
                    Some(AgentCommand::AutoRestoreFinished { id, disposition, synced_version, post_restore_set_hash, wrote_files }) => {
                        // The restore op finished: in the inverted model its result
                        // is an *input* to the reducer (ADR 0021 C.1). We translate
                        // the disposition into the kernel's `OpResult` and queue it;
                        // the next `reconcile_all` clears `in_flight`, applies the
                        // bookkeeping and backoff (cooldown, 404, 401, 429, the
                        // per-version failure escalation) and, through
                        // `restore_failures`' delta, emits the stuck and recovered
                        // events. `wrote_files` travels in `OpResult::Ok.wrote` to
                        // stamp `last_restore_at` (so the restore's own touch does
                        // not veto the next pull); the synced fingerprint comes from
                        // the post-merge signature only when the tree ended up equal
                        // to the head, with no local divergence.
                        let fingerprint =
                            post_restore_set_hash.as_deref().map(fingerprint_from_set_hash);
                        let op_result = match disposition {
                            AutoRestoreDisposition::Ok => kernel::OpResult::Ok {
                                version: synced_version,
                                fingerprint,
                                wrote: wrote_files,
                            },
                            AutoRestoreDisposition::NotOnServer => kernel::OpResult::NotFound,
                            AutoRestoreDisposition::Unauthorized => kernel::OpResult::Unauthorized,
                            AutoRestoreDisposition::Offline => kernel::OpResult::Offline,
                            AutoRestoreDisposition::Throttled { retry_after_secs } => {
                                kernel::OpResult::Throttled { retry_after_secs }
                            }
                            AutoRestoreDisposition::Failed(err) => {
                                if let Some(slot) = slots.get_mut(&id) {
                                    slot.last_restore_error = Some(err);
                                }
                                kernel::OpResult::Failed
                            }
                        };
                        if let Some(slot) = slots.get_mut(&id) {
                            // Adopting the post-merge signature also refreshes the
                            // backup's skip: the merge's own writes do not bounce
                            // back as a redundant re-upload of the head.
                            if let Some(h) = post_restore_set_hash {
                                slot.last_set_hash = Some(h);
                            }
                            slot.pending_op_result = Some(op_result);
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::HoldSave { id, secs, adopt_head, reply }) => {
                        let state = apply_hold(
                            &mut slots, &mut cloud_heads, &id, secs, adopt_head, TokioInstant::now(),
                        );
                        let _ = reply.send(state);
                        // Released: what the restore wrote is judged now, not on
                        // the next tick.
                        if secs == 0 {
                            reconcile_all(
                                &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                                &cloud_heads,
                            );
                            // The reducer took the head this tick; only an event
                            // carries it to `state.json` and the screen. A manual
                            // restore "completed but stayed at v7" without it.
                            if let Some(head) = adopt_head {
                                let synced = held_slot_id(&slots, &cloud_heads, &id)
                                    .and_then(|local| slots.get(&local))
                                    .filter(|slot| slot.known_version == Some(head));
                                if let Some(slot) = synced {
                                    let _ = events_tx.try_send(AgentEvent::SaveSynced {
                                        save_id: slot.save.save_id.clone(),
                                        game_slug: slot.save.game_slug.clone(),
                                        version_num: head,
                                        // The folder is what the user put on top of
                                        // that head, not the head.
                                        set_hash: None,
                                    });
                                }
                            }
                        }
                    }
                    Some(AgentCommand::SetAutoRestore(enabled)) => {
                        let was = config.auto_restore;
                        config.auto_restore = enabled;
                        tracing::info!(
                            auto_restore = enabled,
                            "agent: auto_restore preference updated"
                        );
                        // Off to on means "bring me up to date now". Reconcile without
                        // waiting for the next tick: the reducer restores any empty or
                        // outdated folder, with the version gate and the session
                        // vetoes intact.
                        if !was && enabled {
                            reconcile_all(
                                &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                                &cloud_heads,
                            );
                        }
                    }
                    Some(AgentCommand::SetPlanCap { limit_bytes, plan }) => {
                        api.remember_plan_cap(limit_bytes, &plan);
                        tracing::info!(limit_bytes, plan, "agent: per-save cap updated");
                    }
                    Some(AgentCommand::SetGlobalSync(enabled)) => {
                        let was = config.global_sync;
                        config.global_sync = enabled;
                        tracing::info!(
                            global_sync = enabled,
                            "agent: global_sync preference updated"
                        );
                        if !was && enabled {
                            reconcile_all(
                                &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                                &cloud_heads,
                            );
                        }
                    }
                    Some(AgentCommand::SetManualOnly(enabled)) => {
                        config.manual_only = enabled;
                        tracing::info!(manual_only = enabled, "agent: manual-only preference updated");
                        // Out of it, whatever waited for the user goes up now; into
                        // it, the countdowns already on screen have to go.
                        if enabled {
                            for slot in slots.values_mut() {
                                slot.next_scheduled_backup_at = None;
                            }
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    // A countdown already running keeps the wait it started with.
                    Some(AgentCommand::SetBackupWait(secs)) => {
                        config.debounce_secs = secs;
                        tracing::info!(secs, "agent: wait before a backup updated");
                    }
                    Some(AgentCommand::SetConflictRetention(days)) => {
                        config.conflict_retention_days = days;
                        tracing::info!(days, "agent: conflict retention updated");
                    }
                    Some(AgentCommand::SetBackupOnClose(enabled)) => {
                        config.backup_on_close = enabled;
                        tracing::info!(
                            backup_on_close = enabled,
                            "agent: backup-on-close preference updated"
                        );
                        // Turned off mid-game, whatever was held goes up now.
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::ForceRestore {
                        save_id,
                        version_num,
                    }) => {
                        // Cloud poller sends `SetCloudVersions` first, then this
                        // as a tick nudge. Self-hosted SSE has no manifest push:
                        // it carries `version_num` on the event so we merge that
                        // one head, otherwise `cloud_ahead` stays false.
                        if let Some(v) = version_num {
                            cloud_heads.merge_version(save_id, v);
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::SetCloudVersions { versions: map, aliases, digests }) => {
                        tracing::debug!(
                            count = map.len(),
                            "agent: cloud version cache updated from poller"
                        );
                        // Only the head cache is refreshed: releasing a parked save's
                        // backoff when the cloud publishes a version different from
                        // the one that was failing is policy, and it has lived in the
                        // reducer since Slice 2c (ADR 0021 D.8.2). The
                        // `reconcile_all` below applies it on seeing the new
                        // `cloud_version`, and the "recovered" event comes out of
                        // `restore_failures`' delta like any other.
                        //
                        // The feed's timestamp is stamped here: it is what lets the
                        // reducer say "blind" instead of "converged" if the poller
                        // goes quiet again (ADR 0021 D.10).
                        cloud_heads.feed(
                            map,
                            Some(aliases),
                            Some(digests),
                            OffsetDateTime::now_utc(),
                        );
                        // A push can only come from a cloud client (the desktop's
                        // poller or the CLI's `cloud_live`, both behind a cloud
                        // session), so it counts as context evidence when the probe
                        // has not managed to run yet, which is the boot-with-no-
                        // network case where otherwise we would never know there is a
                        // cloud to miss. But it does NOT overwrite an already-resolved
                        // probe: with the agent pointing at a self-hosted server and a
                        // live cloud session on disk, the poller feeds heads that are
                        // not this engine's, and believing it would make us report
                        // blindness about a cloud this agent does not watch.
                        cloud_heads.is_cloud.get_or_insert(true);
                        // The cloud may have moved ahead: reconcile to push the
                        // updates that have just been unblocked.
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::CloudHeadsObserved { versions, aliases, digests, is_cloud }) => {
                        // The engine looked at the cloud itself (ADR 0021 D.12). The
                        // context latch only moves on a definite answer: a failed
                        // probe cannot demote a cloud deployment to "there is no cloud
                        // to look at here".
                        if let Some(c) = is_cloud {
                            cloud_heads.is_cloud = Some(c);
                        }
                        // With no heads (`None`) the freshness stamp is NOT touched:
                        // recording that the attempt happened (`last_attempt_at`,
                        // stamped when it was launched) only paces the retries;
                        // staleness keeps counting from the last real data, which is
                        // what makes the blindness observable.
                        if let Some(map) = versions {
                            tracing::debug!(
                                count = map.len(),
                                "agent: cloud version cache updated from the engine's own observation"
                            );
                            cloud_heads.feed(map, aliases, digests, OffsetDateTime::now_utc());
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::SetProbeCandidates(dirs)) => {
                        // It replaces the set while keeping the baselines of the ones
                        // that remain; new ones start at `None` (seeded on the next
                        // tick). The ones that are no longer candidates are dropped
                        // (they got tracked, or stopped being detected).
                        let mut next: HashMap<PathBuf, Option<std::time::SystemTime>> =
                            HashMap::with_capacity(dirs.len());
                        for d in dirs {
                            let baseline = probes.get(&d).copied().flatten();
                            next.insert(d, baseline);
                        }
                        tracing::debug!(count = next.len(), "agent: probe candidates updated");
                        probes = next;
                    }
                    Some(AgentCommand::RemoveSave(id)) => {
                        if let Some(slot) = slots.remove(&id) {
                            if let Some(p) = slot.pending {
                                p.abort();
                            }
                            // watcher dropped here, releasing inotify handle.
                        }
                    }
                    Some(AgentCommand::BackupNow(id)) => {
                        // A manual backup: mark pending when the content diverges from
                        // what is synced (as with the backup's skip-by-set-hash,
                        // identical content produces no snapshot) and let the reducer
                        // decide. `needs_l1` forces a fresh fingerprint.
                        let slot = held_slot_id(&slots, &cloud_heads, &id)
                            .and_then(|local| slots.get_mut(&local));
                        if let Some(slot) = slot {
                            slot.needs_l1 = true;
                            slot.manual_requested = true;
                            // Pressing "back up now" IS the intervention a parked save
                            // was waiting for: the failure backoff and the conflict
                            // escalation are lifted, or the button answers "ok" and does
                            // nothing for ten minutes. Within the kernel's budget, and
                            // never over a 429 or a full account.
                            let now = OffsetDateTime::now_utc();
                            let mut state = state_from_slot(slot, &config, now);
                            let outcome = kernel::reconcile::manual_backup(&mut state, now);
                            apply_state_to_slot(slot, state);
                            match outcome {
                                kernel::reconcile::ManualBackup::NotBraked => {}
                                kernel::reconcile::ManualBackup::Lifted => tracing::info!(
                                    save_id = %id,
                                    used = slot.manual_lifts.used,
                                    budget = kernel::reconcile::MANUAL_LIFT_BUDGET,
                                    "agent: manual backup, lifting the backoff"
                                ),
                                kernel::reconcile::ManualBackup::BudgetSpent => tracing::warn!(
                                    save_id = %id,
                                    "agent: manual backup ignored, this save spent its manual retries for the hour"
                                ),
                                kernel::reconcile::ManualBackup::ServerBrake => tracing::info!(
                                    save_id = %id,
                                    "agent: manual backup waits, the server asked us to (429 or full account)"
                                ),
                            }
                            mark_pending_if_diverged(slot);
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::RetryBackupAfterFailure(id)) => {
                        // The upload burned its internal retry budget. Like any op
                        // ending, it is an *input* to the reducer:
                        // `OpResult::Failed` over a backup `in_flight` clears the op,
                        // arms `next_backup_at` on the long backoff and KEEPS
                        // `has_pending` (the changes never reached a version, and
                        // losing them would let a restore walk over them). That pacing
                        // was shell policy until Slice 2c; now it lives in the kernel
                        // (ADR 0021 D.8.2).
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                            slot.pending_op_result = Some(kernel::OpResult::Failed);
                            tracing::info!(
                                save_id = %id,
                                backoff_secs = kernel::reconcile::BACKUP_FAILURE_BACKOFF_SECS,
                                "agent: backup retries exhausted, re-arming on the long backoff"
                            );
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::RetryBackupWhenQuiet(id)) => {
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                            slot.pending_op_result = Some(kernel::OpResult::SourceBusy);
                            tracing::info!(
                                save_id = %id,
                                wait_secs = kernel::reconcile::SOURCE_BUSY_BACKOFF_SECS,
                                "agent: the game is still writing this save, trying again shortly"
                            );
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::ParkBackupConflict { id, error }) => {
                        // A conflict reconciliation cannot resolve. Like the ones
                        // above it is an input to the reducer, with its own
                        // disposition: it escalates the slot's counter and, once the
                        // budget runs out, stops retrying and marks the save as
                        // needing the user. The UI warning comes off `needs_attention`'s
                        // edge in `reconcile_all`, not from here.
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                            slot.pending_op_result = Some(kernel::OpResult::ConflictStalled);
                            slot.last_conflict_error = Some(error);
                            tracing::info!(
                                save_id = %id,
                                conflicts = slot.backup_conflict.consecutive + 1,
                                give_up_after = kernel::reconcile::CONFLICT_STALL_GIVE_UP_AFTER,
                                "agent: upload conflict has no resolution, escalating the backoff"
                            );
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::ParkBackupQuotaFull(id)) => {
                        // A full account (402). Like the case above it is an input to
                        // the reducer, but with its own disposition: it parks the
                        // upload for an hour, keeps `has_pending` and does not count
                        // as the save failing, because it is not.
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                            slot.pending_op_result = Some(kernel::OpResult::QuotaFull);
                            tracing::info!(
                                save_id = %id,
                                backoff_secs = kernel::reconcile::QUOTA_FULL_BACKOFF_SECS,
                                "agent: cloud storage full, parking the upload until space is freed"
                            );
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::ParkBackupThrottled { id, retry_after_secs }) => {
                        // Budget 429. Like the two branches above this is a
                        // reducer input, but the deadline comes off the wire:
                        // `OpResult::Throttled` carries the server's own
                        // `retry_after` into `reconcile::throttle_until`.
                        if let Some(slot) = slots.get_mut(&id) {
                            slot.next_scheduled_backup_at = None;
                            slot.pending_op_result =
                                Some(kernel::OpResult::Throttled { retry_after_secs });
                            tracing::info!(
                                save_id = %id,
                                retry_after_secs,
                                "agent: server asked for a wait, parking the upload until it's up"
                            );
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::SweepAll { window_secs }) => {
                        // `window_secs` was the width of the old `sweep_all`'s
                        // size-based staggering; today it is informational (the
                        // staggering was simplified, see below). It is recorded and
                        // not used for pacing.
                        tracing::debug!(window_secs, "agent: hourly sweep, re-checking fingerprints");
                        // The hourly sweep (Automatic Mode): it re-hashes every save to
                        // catch changes the fs watcher missed. In the inverted model
                        // that means recomputing the L1 fingerprint and, when it
                        // diverges from what is synced, marking `has_pending` so the
                        // reducer uploads. The old `sweep_all`'s size-based staggering
                        // (to smooth IO) is simplified: today we walk every folder at
                        // once. `has_pending` is only set on a REAL divergence, so the
                        // veto stays honest.
                        for slot in slots.values_mut() {
                            if slot.save.track_only {
                                continue;
                            }
                            slot.needs_l1 = true;
                            mark_pending_if_diverged(slot);
                        }
                        reconcile_all(
                            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx,
                            &cloud_heads,
                        );
                    }
                    Some(AgentCommand::QueryStatus(resp)) => {
                        let snapshot: Vec<AgentSlotStatus> = slots
                            .values()
                            .map(|s| AgentSlotStatus {
                                save_id: s.save.save_id.clone(),
                                display_name: s.save.display_name.clone(),
                                path: s.save.local_path.clone(),
                                watcher_armed: s.watcher.is_some(),
                                process_running: s.is_running,
                                last_fs_event_at: s.last_fs_event_at,
                                next_scheduled_backup_at: s.next_scheduled_backup_at,
                            })
                            .collect();
                        let _ = resp.send(snapshot);
                    }
                    Some(AgentCommand::Shutdown) | None => {
                        tracing::info!("agent: shutting down");
                        // Up to half a minute of play is only in memory.
                        playtime.flush(playtime_path.as_deref(), 0);
                        break;
                    }
                }
            }

            // ----- Filesystem debounce hits -----
            Some(path) = fs_rx.recv() => {
                // A write in a save's second folder is not a change to upload.
                // It only owes the pair a pass; if that pass brings the write
                // into the save's own folder, its watcher reports it as usual.
                if let Some(save_id) = mirror_owner_of(&slots, &path) {
                    if let Some(slot) = slots.get_mut(&save_id) {
                        slot.mirror.touched();
                    }
                    tracing::debug!(
                        save_id = %save_id,
                        path = %path.display(),
                        "agent: fs event in a second folder"
                    );
                    continue;
                }
                if let Some(save_id) = match_save_for_path(&slots, &path) {
                    let now = OffsetDateTime::now_utc();
                    // Per-save preset overrides win over the global config.
                    let debounce_secs = slots
                        .get(&save_id)
                        .and_then(|s| s.save.policy.debounce_secs)
                        .unwrap_or(config.debounce_secs);
                    let mut delay = Duration::from_secs(debounce_secs);
                    // Was a debounce window already open? It is only announced on the
                    // rising edge: re-announcing on every fs event is what flooded the
                    // feed with orphaned "queued" rows when a game autosaves every
                    // second.
                    let already_scheduled = slots
                        .get(&save_id)
                        .is_some_and(|s| s.next_scheduled_backup_at.is_some());
                    // A save that backs up on close says nothing while its game is
                    // open: a countdown would end in a hold and stay on screen.
                    let waits_for_close = slots.get(&save_id).is_some_and(|s| {
                        kernel::reconcile::waits_for_close(&state_from_slot(s, &config, now), now)
                    });
                    if let Some(slot) = slots.get_mut(&save_id) {
                        // Watcher hints (ADR 0021 C.1): they mark pending and focus the
                        // save for L1 sampling, since an in-place rewrite in a
                        // subdirectory does not move the folder's own mtime and L0
                        // would not see it. The reducer decides; this only brings a
                        // tick forward. The min-interval floor is no longer computed
                        // here: it lives in the reducer (`next_backup_at`).
                        slot.has_pending = true;
                        slot.last_fs_event_at = Some(now);
                        slot.needs_l1 = true;
                        slot.mirror.touched();
                        // The anti-starvation cap. Every fs event restarts the
                        // debounce, so a game writing every second would never settle
                        // ("it all stayed queued"). This anchors the oldest change
                        // without flushing; past MAX_BACKUP_WAIT_SECS it stops
                        // restarting and nudges now, even while writes keep arriving.
                        let waited_since = *slot.first_pending_event_at.get_or_insert(now);
                        if (now - waited_since).whole_seconds() >= MAX_BACKUP_WAIT_SECS {
                            delay = Duration::ZERO;
                            slot.first_pending_event_at = Some(now);
                        }
                        slot.next_scheduled_backup_at = Some(now + delay);
                        slot.debounce_until = if delay > Duration::ZERO {
                            Some(now + delay)
                        } else {
                            None
                        };
                        // (Re)arms the debounce timer: on settling it fires a nudge
                        // that runs `reconcile_all` without waiting for the poll tick.
                        // Cancelling the previous one restarts the debounce, as
                        // before. The reducer may still defer the upload
                        // (min-interval).
                        if let Some(p) = slot.pending.take() {
                            p.abort();
                        }
                        let nudge = nudge_tx.clone();
                        slot.pending = Some(tokio::spawn(async move {
                            if delay > Duration::ZERO {
                                // Small slack so wall-clock `now >= debounce_until`
                                // holds on the nudge tick without waiting for a poll.
                                tokio::time::sleep(delay + Duration::from_millis(50)).await;
                            }
                            let _ = nudge.send(()).await;
                        }));
                    }
                    tracing::info!(
                        save_id = %save_id,
                        path = %path.display(),
                        delay_ms = delay.as_millis() as u64,
                        "agent: fs event observed; nudging reconcile after debounce"
                    );
                    // The UI's "next backup in Xs" pill. It used to be emitted by
                    // `schedule_backup`; now the data lives here, in the debounce
                    // timer. The same rules as before: nothing at zero delay and
                    // nothing when the window was already open. (The reducer may still
                    // defer the upload on min-interval; the announcement belongs to
                    // the debounce, as it always did.)
                    if delay > Duration::ZERO
                        && !already_scheduled
                        && !waits_for_close
                        && !config.manual_only
                    {
                        let _ = events_tx.try_send(AgentEvent::BackupScheduled {
                            save_id: save_id.clone(),
                            delay_ms: delay.as_millis() as u64,
                            reason: BackupReason::FilesystemSettled,
                        });
                    }

                    // Detection (phase 3, ADR 0020): the folder was rewritten, so
                    // sample the live game processes and record the process-to-write
                    // correlation. Throttled per save so a chatty game writing every
                    // couple of seconds doesn't refresh `/proc` and rewrite
                    // `correlation.json` on every single write.
                    const CORR_SAMPLE_MIN_INTERVAL: Duration = Duration::from_secs(15);
                    let corr_now = tokio::time::Instant::now();
                    let should_sample = last_corr_sample
                        .get(&save_id)
                        .is_none_or(|t| corr_now.duration_since(*t) >= CORR_SAMPLE_MIN_INTERVAL);
                    // Only a save whose game process is still unknown asks who wrote
                    // it: one with its processes set is told apart by them, and the
                    // correlation is read for those without (see `process_poll`).
                    let unknown_process = slots
                        .get(&save_id)
                        .is_some_and(|s| s.save.processes.is_empty() && !s.save.shared_processes);
                    if should_sample && unknown_process {
                        last_corr_sample.insert(save_id.clone(), corr_now);
                        sys.refresh_processes_specifics(
                            ProcessesToUpdate::All,
                            true,
                            proc_refresh_kind(),
                        );
                        let games = crate::correlation::sample_game_processes(&sys);
                        let (dir, name) = slots
                            .get(&save_id)
                            .map(|s| (s.save.local_path.clone(), s.save.display_name.clone()))
                            .unwrap_or_else(|| (path.clone(), String::new()));
                        let games = crate::correlation::writer_for(games, &dir, &name);
                        if !games.is_empty() {
                            corr_store.record(&dir, &games);
                            if let Some(p) = &corr_path {
                                if let Err(e) = corr_store.save(p) {
                                    tracing::debug!(error = %e, "agent: failed to persist correlation store");
                                }
                            }
                        }
                    }
                }
            }

            // ----- Process poll tick -----
            _ = poll.tick() => {
                // Observing the world includes observing the CLOUD (ADR 0021 D.12),
                // not just the disk and the process table. The deadline is set by
                // `due_for_self_observation`: a healthy client pushes the heads before
                // it expires and this never fires, so the steady-state cost is zero
                // and the worst case one manifest per interval. The query goes to its
                // own task (the loop cannot block for a minute on a GET) and comes
                // back as `CloudHeadsObserved`.
                let cloud_now = OffsetDateTime::now_utc();
                let probe_free = cloud_probe.as_ref().is_none_or(JoinHandle::is_finished);
                if probe_free && cloud_heads.due_for_self_observation(cloud_now) {
                    cloud_heads.last_attempt_at = Some(cloud_now);
                    cloud_probe = Some(tokio::spawn(observe_cloud_heads(
                        api.clone(),
                        cmd_tx.clone(),
                    )));
                }

                // Playtime: observing the world also includes telling the server what
                // this machine has played. The consent gate is read inside the task,
                // fresh, so turning the switch off takes effect within the same
                // interval.
                let ship_free = playtime_ship.as_ref().is_none_or(JoinHandle::is_finished);
                if ship_free && tokio::time::Instant::now() >= playtime_ship_due {
                    playtime_ship_due = tokio::time::Instant::now() + PLAYTIME_SHIP_INTERVAL;
                    playtime_ship = Some(tokio::spawn(ship_playtime(
                        api.clone(),
                        playtime_path.clone(),
                    )));
                }

                // Refresh the Steam index when its TTL expired (cheap in the steady
                // state) before the poll attributes hours by folder.
                steam_index.refresh_if_stale();
                // A model the update channel just installed asks again about the
                // writers the last one let in, now rather than at the next start.
                let tracked_as = |dir: &Path| {
                    slots
                        .values()
                        .find(|s| s.save.local_path == dir)
                        .map(|s| s.save.display_name.clone())
                };
                if corr_store.review_if_new_model() | corr_store.review_writers(tracked_as) {
                    if let Some(p) = &corr_path {
                        if let Err(e) = corr_store.save(p) {
                            tracing::debug!(error = %e, "agent: failed to persist correlation store");
                        }
                    }
                }
                let any_running = process_poll(
                    &mut sys, &mut slots, &events_tx, &config,
                    &mut playtime, playtime_path.as_deref(), &mut reported_heavy,
                    &mut corr_store, corr_path.as_deref(), &steam_index, &mut steam_log,
                    &mut prev_pids, &mut corr_running,
                );
                // Watcher self-healing: a slot whose folder didn't exist when
                // the game was tracked (freshly installed, save dir created on
                // first save) never armed its watcher, and nothing rearms it
                // short of an auto-restore or an app restart. Every tick,
                // (re)arm any slot that has no watcher but whose folder now
                // exists. Cheap (a stat per tracked save) and silent for the
                // common already-armed case.
                for slot in slots.values_mut() {
                    if slot.save.track_only {
                        continue;
                    }
                    let due = slot
                        .watcher_rearm_at
                        .is_none_or(|at| TokioInstant::now() >= at);
                    if !due {
                        continue;
                    }
                    if slot.watcher.is_none()
                        && crate::filegroup::folder_of(&slot.save.local_path).is_dir()
                    {
                        tracing::info!(
                            save_id = %slot.save.save_id,
                            path = %slot.save.local_path.display(),
                            "agent: save folder now present; rearming fs watcher"
                        );
                        arm_watcher(slot, &fs_tx);
                    } else if slot.watcher.is_some() && slot.watcher_rearm_at.is_some() {
                        arm_watcher(slot, &fs_tx);
                    }
                }
                // Second folders: pick up what the app or the command line
                // changed, and watch the ones that have appeared since.
                let stamp = crate::mirror::store_stamp();
                if stamp != mirror_store_seen {
                    mirror_store_seen = stamp;
                    refresh_mirrors(&mut slots, &fs_tx, None);
                } else {
                    arm_mirror_watchers(&mut slots, &fs_tx);
                }
                // The reconciliation (ADR 0021 C.1): the tick is the source of truth.
                // `process_poll` already sampled the world (processes into
                // `is_running`, events, playtime); now each slot is reconciled against
                // the reducer. It replaces both the old `sweep_for_auto_restore` and
                // the flush and pull in `process_poll`'s transitions: the reducer
                // emits a restore for empty or outdated folders, the final flush
                // backup when the game closes, and the deferred pull's landing, all
                // level-triggered, with no policy in the loop.
                reconcile_all(
                    &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &cloud_heads,
                );

                // DETECTION (phase 3, ADR 0020): probing the candidates. `sys`
                // comes already refreshed by `process_poll`. For each untracked
                // candidate, when its folder was rewritten since the last tick
                // and a game is alive, the correlation is recorded. This is what
                // breaks the chicken-and-egg: the next scan will see the +0.50
                // bonus and promote the candidate to `High`.
                if !probes.is_empty() {
                    probe_candidates(&mut probes, &sys, &mut corr_store, corr_path.as_deref());
                }

                // Adapt the poll cadence to whether anything is running. Only
                // rebuild the interval on an actual transition so steady state
                // never churns the timer.
                if any_running != polling_fast {
                    polling_fast = any_running;
                    let period = if any_running { active_poll } else { idle_poll };
                    poll = tokio::time::interval_at(TokioInstant::now() + period, period);
                    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                }
            }

            // ----- Backup completions -----
            Some(done) = done_rx.recv() => {
                // The upload finished. In the inverted model its result is an
                // *input* to the reducer: here it is only translated (the executor's
                // conversion, ADR 0021 D.7). `committed` travels as
                // `OpResult::Ok { wrote }`, the commit-versus-no-op discriminant the
                // reducer uses to anchor, or NOT anchor, the min-interval: a skip,
                // an unchanged, an empty, an archived, or the 409 settled onto the
                // head, is not a backup and must not move the anchor (the R.E.P.O.
                // regression). That distinction lived here as shell bookkeeping; now
                // it is in the kernel (D.8.2), where C.5's replay reproduces it.
                if let Some(slot) = slots.get_mut(&done.save_id) {
                    upload_finished(slot, &done, &config, OffsetDateTime::now_utc());
                }
                reconcile_all(
                    &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &cloud_heads,
                );
            }

            // ---- reconciliation nudge (the fs debounce has settled)
            Some(()) = nudge_rx.recv() => {
                // They coalesce: a burst of autosaves across several slots leaves
                // several nudges; we drain them and reconcile once.
                while nudge_rx.try_recv().is_ok() {}
                reconcile_all(
                    &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &cloud_heads,
                );
            }
        }
    }
}

/// Takes a finished upload into its slot, for the reducer to read on the next pass.
///
/// The result clears `has_pending`, and with it whatever the game wrote while the
/// upload ran, so the folder gets one more look (`needs_l1`) for the reducer to
/// tell it from what went up. A partial version never matches the folder: that one
/// is looked at only when a write did arrive meanwhile, or a file that stays
/// unreadable for weeks would keep the save pending, and vetoing pulls, all along.
fn upload_finished(
    slot: &mut SaveSlot,
    done: &BackupDone,
    config: &AgentConfig,
    now: OffsetDateTime,
) {
    // `execute_backup` cleared the anchor, so one here is from during the upload.
    let written_meanwhile = slot.first_pending_event_at.take().is_some();
    slot.next_scheduled_backup_at = None;
    slot.debounce_until = None;
    if let Some(h) = &done.new_set_hash {
        slot.last_set_hash = Some(h.clone());
        let whole = done.committed && !crate::backup::is_partial_signature(h);
        slot.needs_l1 |= whole || written_meanwhile;
        // If the look finds something new, the game may still be at it.
        let secs = slot
            .save
            .policy
            .debounce_secs
            .unwrap_or(config.debounce_secs);
        slot.debounce_until = Some(now + Duration::from_secs(secs));
    }
    slot.pending_op_result = Some(kernel::OpResult::Ok {
        version: done.version_num,
        fingerprint: done.new_set_hash.as_deref().map(fingerprint_from_set_hash),
        wrote: done.committed,
    });
    // The content-addressed check's answer (D.8.3) travels in the same observation
    // as the op's result: it is what lets the reducer tell this no-op (nothing
    // uploaded and nothing written to the folder) from the 409 settled onto the
    // head, which did write and therefore stamps `last_restore_at`.
    if done.landed {
        slot.pending_upload_landed = Some(true);
    }
}

/// Marks `has_pending` when the local content diverges from what is already synced
/// (an L1 fingerprint different from `synced_fingerprint`), which is the condition
/// for the reducer to take a backup. Used where there was no fs event but there may
/// be something to upload: an add with content, the hourly sweep (`SweepAll`) and a
/// manual backup (`BackupNow`). It only marks on REAL divergence, so the veto, which
/// reads `has_pending`, stays honest (marking it spuriously would veto pulls
/// forever). An empty folder or a track-only slot is not marked (there is nothing to
/// upload; an empty one is resolved by the reducer through the restore branch).
fn mark_pending_if_diverged(slot: &mut SaveSlot) {
    if slot.save.track_only || is_path_empty_or_missing(&slot.save.local_path) {
        return;
    }
    let fp = observe_local_fingerprint(&slot.save.local_path, &slot.save.game_slug);
    if fp.is_some() && fp != slot.synced_fingerprint {
        slot.has_pending = true;
        slot.needs_l1 = true;
    }
}

/// Register a save with the agent and arm its fs watcher immediately.
///
/// Pre-1.4 this deferred the watcher to `GameStarted`, which silently broke
/// autobackup for saves whose Ludusavi manifest entry had no `processes`
/// and that weren't a Steam install: the process poll never matched, the
/// watcher never armed, no events fired, the Dashboard pill stayed
/// "Inactivo" forever. Arming up front trades one inotify slot per tracked
/// save for end-to-end reliability; `process_poll` still emits
/// `GameStarted`/`GameStopped` for UI signalling but no longer gates the
/// fs subsystem.
///
/// Slice 2b (ADR 0021): it no longer launches the on-add restore or the initial
/// backup by hand. It only registers the slot, seeds the synced fingerprint from the
/// persisted set-hash, and marks `has_pending` when there is diverging content. The
/// reducer, in the `reconcile_all` that follows the `AddSave`, decides: it restores
/// an empty or outdated folder, uploads the baseline of new content, and the recency
/// veto defers when the user is mid-session (replacing the old
/// `is_path_recently_touched` check).
fn handle_add(
    slots: &mut HashMap<String, SaveSlot>,
    save: WatchedSave,
    fs_tx: &mpsc::Sender<PathBuf>,
) {
    let save_id = save.save_id.clone();
    let known_version = save.known_version;
    let last_set_hash = save.set_hash.clone();
    // A folder that holds the whole game goes into learn mode before its first
    // fingerprint, so every walk of it agrees from here on. One that was backed
    // up before starts from what those backups held.
    if !save.track_only {
        let had_backups = last_set_hash.is_some() || known_version.is_some();
        let (root, slug) = (save.local_path.clone(), save.game_slug.clone());
        let seeded = crate::learned::ensure(&root, had_backups, || {
            let filter = crate::backup::SourceFilter {
                learn: false,
                ..crate::backup::SourceFilter::for_slug(&slug)
            };
            crate::backup::walk_source(&root, &filter)
                .map(|files| {
                    files
                        .into_iter()
                        .map(|f| f.relative_path)
                        .filter(|rel| !kernel::fileclass::is_shared_mark(rel))
                        .collect()
                })
                .unwrap_or_default()
        });
        if let Err(e) = seeded {
            tracing::warn!(save_id = %save_id, error = %format!("{e:#}"), "learned: couldn't set up learn mode");
        }
    }
    // Seed the synced fingerprint from the persisted set-hash (state.json) so
    // "converged means zero actions" holds from the first tick: without it a save
    // already uploaded would re-upload its baseline on start.
    let synced_fingerprint = last_set_hash.as_deref().map(fingerprint_from_set_hash);
    // A reload rebuilds the slot; a restore's hold on it survives that. The
    // restore that ends with `--remember` reloads before it lets go.
    let held_until = slots.get(&save_id).and_then(|s| s.held_until);
    // And what is known of its folder, unless it was given another one.
    let folder_watch = slots
        .get(&save_id)
        .filter(|s| s.save.local_path == save.local_path)
        .map(|s| s.folder_watch.clone())
        .unwrap_or_default();
    // So do the second folders: a pass that is copying keeps the new slot
    // waiting like it kept the old one.
    let mirror = slots
        .get_mut(&save_id)
        .map(|s| std::mem::take(&mut s.mirror))
        .unwrap_or_default();
    let mut slot = SaveSlot {
        save,
        watcher: None,
        watcher_rearm_at: None,
        pending: None,
        burst_since: None,
        burst_backups: 0,
        manual_requested: false,
        is_running: false,
        weak_session: false,
        strong_since: None,
        last_running_seen: None,
        running_since: None,
        has_pending: false,
        last_fs_event_at: None,
        last_restore_at: None,
        next_scheduled_backup_at: None,
        debounce_until: None,
        first_pending_event_at: None,
        last_backup_at: None,
        in_flight: None,
        next_backup_at: None,
        next_restore_at: None,
        restore_failures: kernel::RestoreFailures::default(),
        drive_offline: false,
        folder_watch,
        backup_conflict: kernel::ConflictStall::default(),
        failure_backoff_until: None,
        manual_lifts: kernel::ManualLifts::default(),
        last_set_hash,
        synced_fingerprint,
        last_l0_mtime: None,
        needs_l1: false,
        pending_op_result: None,
        pending_upload_landed: None,
        last_restore_error: None,
        last_conflict_error: None,
        known_version,
        pull_pending: false,
        deferred_notified: false,
        held_until,
        adopted_head: None,
        mirror,
    };
    // Playtime-only entries exist purely to be matched by the process poll
    // so their hours accrue for the recap. They own no save folder, so we
    // never arm a watcher or run any restore/backup logic for them.
    if slot.save.track_only {
        slots.insert(save_id, slot);
        return;
    }
    arm_watcher(&mut slot, fs_tx);
    // Content already on disk that diverges from what is synced (a fresh add with no
    // set-hash, the emulator case, or offline changes): seed `has_pending` so the
    // reducer takes the baseline. Empty plus restore enabled means the reducer
    // restores.
    mark_pending_if_diverged(&mut slot);
    slots.insert(save_id, slot);
}

/// What a [`AgentCommand::HoldSave`] does to the slots, and the answer for
/// the client.
///
/// A hold that finds an upload or an automatic restore of the save already
/// running says [`HoldState::Busy`]: nothing new starts from here on, but that
/// one is still reading (or writing) the folder, and the client waits for
/// [`HoldState::Held`] before it moves files in. "Running" is the op's task, not
/// `in_flight`: once the task reports back its result waits in
/// `pending_op_result` for a reconcile the hold is holding off.
///
/// Letting go queues `adopt_head` for the next observation (see
/// [`kernel::Observation::adopted_head`]) and asks for a fresh fingerprint, so
/// what the restore wrote is judged on the tick the caller runs next.
fn apply_hold(
    slots: &mut HashMap<String, SaveSlot>,
    cloud: &mut CloudHeads,
    id: &str,
    secs: u32,
    adopt_head: Option<i64>,
    now: TokioInstant,
) -> HoldState {
    let Some(slot) = held_slot_id(slots, cloud, id).and_then(|local| slots.get_mut(&local)) else {
        tracing::debug!(save_id = %id, "agent: hold for a save this machine doesn't watch");
        return HoldState::NotWatched;
    };
    if secs == 0 {
        if slot.held_until.take().is_some() {
            tracing::info!(save_id = %id, ?adopt_head, "agent: restore finished, releasing the save");
        }
        if let Some(head) = adopt_head.filter(|&h| slot.known_version.is_none_or(|k| k < h)) {
            // The client knows this head before our cache does: the dialog's
            // safety copy made it a moment ago, and in "everything by hand" or
            // "backup only" nothing pushes it to us for up to a minute and a half.
            // The stale pair still passes `head_for`, so restoring the version
            // that WAS the head read as "already uploaded" (D.8.3): a copy was
            // announced, nothing went up, and the head stayed the safety copy
            // (Factorio, 2581 restored over 2582, 28-11).
            cloud.merge_version(cloud.cloud_id_for(&slot.save).to_string(), head);
            // The folder now holds a version from the history, and the head is
            // something else. Judged against what this machine last synced, a
            // restore back to that very copy (to throw local changes away) looks
            // unchanged and never goes up, leaving as the head the safety copy of
            // the changes the user threw away. Forgotten, the next upload is
            // measured against the server's head, and D.8.3 still skips content
            // that is already there.
            slot.synced_fingerprint = None;
            slot.last_set_hash = None;
        }
        slot.adopted_head = adopt_head;
        slot.needs_l1 = true;
        return HoldState::Released;
    }
    let secs = secs.min(MAX_HOLD_SECS);
    if slot.held_until.is_none() {
        tracing::info!(save_id = %id, secs, "agent: holding the save while a restore writes into it");
    }
    slot.held_until = Some(now + Duration::from_secs(u64::from(secs)));
    if slot.mirror.busy() {
        tracing::info!(save_id = %id, "agent: the restore waits for the copy between the save's folders");
        return HoldState::Busy;
    }
    if slot.in_flight.is_some() && slot.pending_op_result.is_none() {
        tracing::info!(save_id = %id, op = ?slot.in_flight, "agent: the restore waits for the save's running op");
        HoldState::Busy
    } else {
        HoldState::Held
    }
}

/// The slot a hold or a "back up now" is for. The command line restores by the
/// id the server knows, which is not always the one this machine gave the folder
/// (a rebuilt `state.json`, a re-detected folder), so the cloud's id is tried
/// too. The History dialog asks for the copy of what it restored by that same
/// id, and a miss there is silent: the restore stays on this machine alone.
fn held_slot_id(slots: &HashMap<String, SaveSlot>, cloud: &CloudHeads, id: &str) -> Option<String> {
    if slots.contains_key(id) {
        return Some(id.to_string());
    }
    slots
        .iter()
        .find(|(_, slot)| cloud.cloud_id_for(&slot.save) == id)
        .map(|(local, _)| local.clone())
}

/// Ceiling on one [`AgentCommand::HoldSave`]. The client renews well inside it;
/// the cap is there so a client that sends nonsense cannot freeze a save for a
/// day.
const MAX_HOLD_SECS: u32 = 600;

/// Idle process-poll slowdown factor. When no tracked game is running the agent
/// polls the process table every `poll_secs * IDLE_POLL_MULT` instead of every
/// `poll_secs`. Scanning every process on the box is the agent's dominant idle
/// cost, and while idle there's nothing to detect "stopping": only launches,
/// whose detection just gains up to one idle interval of latency (absorbed by
/// the conflict-aware pre-launch barrier). The first running game snaps the
/// cadence back to `poll_secs`.
const IDLE_POLL_MULT: u32 = 4;

/// CPU floor (sysinfo `cpu_usage()`, where 100.0 = one fully-used core) above
/// which a *game-like, untracked* process is treated as a just-launched game
/// worth an immediate detection scan (`AgentEvent::HeavyProcessDetected`). Set
/// low enough to catch lightweight indie titles, high enough that idle helper
/// processes that slip past `correlation::is_game_like` don't keep firing. A
/// false positive only costs one cheap metadata scan (debounced desktop-side),
/// so we bias toward catching games.
const HEAVY_PROCESS_CPU_PCT: f32 = 25.0;

/// The CPU floor (sysinfo's `cpu_usage()`, where 100.0 is one core maxed out) for a
/// CORRELATION match to count as "the game is running". Process names declared by
/// the manifest count with or without CPU (a paused game is still "running"), but
/// correlation's folder-to-process attribution is noisy: a background utility (RTSS,
/// ctfmon, taskhostw, RadeonSoftware) that touches a save folder ends up correlated
/// and, idling at about 0%, would fire a false "it started" and a false auto-restore
/// barrier. Demanding real CPU separates an off-catalogue game actively running from
/// a helper at rest. Below `HEAVY_PROCESS_CPU_PCT` so a moderately active game still
/// counts.
const CORRELATION_MIN_CPU_PCT: f32 = 5.0;

/// How much a write to the folder is worth as proof that "of all the saves sharing
/// this process, THIS one is being played".
///
/// Ten titles from one emulated console declare the same executable, so the process
/// name does not choose between them and we have to look at which one receives the
/// saves. The window is generous on purpose: a game that saves every twenty minutes
/// would still count between autosaves, and the price of overshooting is bounded,
/// since the other title would have had to save within the same window to slip in.
const SHARED_PROCESS_ACTIVITY: time::Duration = time::Duration::minutes(30);

/// Grace window (in *poll ticks*) before a slot that dropped out of the running
/// set is declared stopped. A correlation match is CPU-gated
/// (`CORRELATION_MIN_CPU_PCT`), so a game idling in a menu or grinding a loading
/// screen can dip under the floor for a tick and momentarily look stopped;
/// without this it flaps GameStarted/Stopped (and a final-flush backup) every
/// few seconds. We keep the slot "running" for this many consecutive
/// not-seen polls (converted to seconds via `poll_secs`, floored at
/// [`STRONG_STOP_GRACE_FLOOR_SECS`]) before firing GameStopped. A genuine quit
/// still resolves within the grace.
const RUNNING_STICKY_POLLS: u64 = 3;

/// Floor for the strong-signal stop grace (see the `sticky` computation below). It
/// only has to swallow a rare one-tick process-table refresh race, so a handful of
/// seconds is plenty. It was 90 s, badly over-provisioned: because the
/// [`mid_session_reason`] veto keys on `is_running`, that 90 s got tacked onto
/// *every* GameStopped, inflating both close-detection latency ("two minutes to
/// notice I quit") and cross-device restore latency (the receiver keeps vetoing
/// pulls for exactly this long after the game quits). 6 s is about
/// RUNNING_STICKY_POLLS ticks at the default 2 s poll, still comfortably above any
/// real refresh hiccup.
const STRONG_STOP_GRACE_FLOOR_SECS: u64 = 6;

/// Hard ceiling on how long a continuously-writing save can defer its
/// backup. The notify debounce resets the timer on every write, so a game
/// that autosaves every second would never settle and never flush. Once
/// the oldest un-backed-up change has waited this long, the fs handler
/// forces the backup with a zero delay even though writes keep arriving.
/// Kept comfortably above the longest wait Settings offers
/// ([`crate::prefs::BACKUP_WAIT_SECS`]) so normal saves still coalesce; only
/// pathological writers ever hit it.
const MAX_BACKUP_WAIT_SECS: i64 = 30;

/// True if `path` doesn't exist on disk, or exists as a directory that
/// contains no entries. Anything else (file, broken symlink, populated
/// directory) returns `false`. Errors reading the directory are treated
/// conservatively as "not empty" so we never wipe a user's save folder
/// just because we couldn't enumerate it (NFS hiccup, etc).
fn is_path_empty_or_missing(path: &Path) -> bool {
    if let Some(group) = crate::filegroup::FileGroup::of(path) {
        return group.is_empty();
    }
    if !path.exists() {
        return true;
    }
    if !path.is_dir() {
        return false;
    }
    match std::fs::read_dir(path) {
        Ok(mut it) => it.next().is_none(),
        Err(_) => false,
    }
}

/// How long a network outage stays quiet before restores that hit it count as
/// real failures again (backoff, "could not restore"). Long enough to cover a
/// handheld waking up before its Wi-Fi; short enough that a machine that cannot
/// reach the storage at all (an ISP with no route to it) still hears about it.
const OFFLINE_GRACE: Duration = Duration::from_secs(60 * 60);

/// A gap between two network errors this long means the earlier outage ended
/// and this is a new one, with its own grace. Restores retry about once a
/// minute while the network is down, so a real outage never leaves this gap.
const OUTAGE_GAP: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy)]
struct Outage {
    since: std::time::Instant,
    last: std::time::Instant,
}

/// Process-wide on purpose: an outage hits every save at the same time.
static NETWORK_OUTAGE: std::sync::Mutex<Option<Outage>> = std::sync::Mutex::new(None);

/// The request never reached a server: no route, refused, DNS, timed out.
pub fn is_network_unreachable(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| {
        cause
            .downcast_ref::<reqwest::Error>()
            .is_some_and(|r| r.is_connect() || r.is_timeout())
    })
}

/// Records a network error and says whether it is still inside the grace.
fn network_outage_within_grace() -> bool {
    let now = std::time::Instant::now();
    let Ok(mut outage) = NETWORK_OUTAGE.lock() else {
        return false;
    };
    match outage.as_mut() {
        Some(o) if now.duration_since(o.last) < OUTAGE_GAP => {
            o.last = now;
            now.duration_since(o.since) < OFFLINE_GRACE
        }
        _ => {
            tracing::info!(
                "agent: network unreachable; restores wait quietly for up to {} min before reporting it",
                OFFLINE_GRACE.as_secs() / 60
            );
            *outage = Some(Outage {
                since: now,
                last: now,
            });
            true
        }
    }
}

fn network_is_back() {
    if let Ok(mut outage) = NETWORK_OUTAGE.lock() {
        if outage.take().is_some() {
            tracing::info!("agent: network back");
        }
    }
}

/// Fails before any download when nothing could be written where `path` lives:
/// the folder itself, or its nearest ancestor that exists when it is missing.
#[cfg(unix)]
fn ensure_restore_target_writable(path: &Path) -> Result<()> {
    use std::os::unix::ffi::OsStrExt;

    let Some(existing) = path.ancestors().find(|a| a.exists()) else {
        return Ok(());
    };
    let Ok(c_path) = std::ffi::CString::new(existing.as_os_str().as_bytes()) else {
        return Ok(());
    };
    // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call.
    if unsafe { libc::access(c_path.as_ptr(), libc::W_OK) } == 0 {
        return Ok(());
    }
    anyhow::bail!(
        "no write access to {} (restoring into {})",
        existing.display(),
        path.display()
    )
}

#[cfg(not(unix))]
fn ensure_restore_target_writable(_path: &Path) -> Result<()> {
    Ok(())
}

/// Background task: resolve the latest snapshot for `save`, download it
/// into the local path, emit `SaveAutoRestored` on success or
/// `SaveAutoRestoreFailed` otherwise, and ping the agent loop to re-arm
/// the watcher against the now-populated folder.
#[allow(clippy::too_many_arguments)]
fn spawn_auto_restore(
    save: WatchedSave,
    api: ApiClient,
    events_tx: mpsc::Sender<AgentEvent>,
    cmd_tx: mpsc::Sender<AgentCommand>,
    conflict_root: Option<PathBuf>,
    conflict_retention_days: u32,
    known_version: Option<i64>,
    // The folder's set signature when it was last uploaded or pulled (the
    // slot's `last_set_hash`): see `run_auto_restore`.
    synced_set_hash: Option<String>,
    // Latest cloud version the `cloud_pull` poller last reported for this save,
    // when known. Lets `run_auto_restore` version-gate without its own metadata
    // fetch. `None` falls back to the per-save network call (self-hosted,
    // headless CLI, fresh add, or the authoritative force/barrier paths).
    cached_latest: Option<i64>,
    // One manifest fetch shared by every restore of the same sweep: when
    // `cached_latest` is `None` on a cold start (the poller hasn't filled the
    // cache yet) the first task pulls `/v1/cloud/sync` once and the rest
    // reuse it, instead of N tasks fetching the identical manifest (the
    // startup burst that tripped the server's poll guard).
    shared_manifest: Option<Arc<tokio::sync::OnceCell<crate::api::CloudManifest>>>,
) {
    tokio::spawn(async move {
        tracing::debug!(
            save_id = %save.save_id,
            game_slug = %save.game_slug,
            path = %save.local_path.display(),
            "agent: auto-restore diff, checking server snapshot against local"
        );
        let retention = Duration::from_secs(u64::from(conflict_retention_days) * 86_400);
        let mut disposition = AutoRestoreDisposition::Ok;
        let mut synced_version: Option<i64> = None;
        // Adopted as the slot's `last_set_hash` only when the merge left the
        // tree equal to head (no divergence), so the writes the merge made
        // don't bounce back as a redundant upload. Stays `None` on a diverged
        // tree so the genuinely-new local content still uploads.
        let mut post_restore_set_hash: Option<String> = None;
        // True once we've actually written pulled files into the folder, used
        // to stamp `last_restore_at` so our own writes don't veto the next pull.
        let mut wrote_files = false;
        match run_auto_restore(
            &api,
            &save,
            conflict_root.as_deref(),
            retention,
            known_version,
            synced_set_hash.as_deref(),
            cached_latest,
            shared_manifest,
        )
        .await
        {
            Ok(AutoRestorePull::Merged(outcome)) => {
                network_is_back();
                // We downloaded and diffed against this version; remember it so
                // the next sweep can short-circuit.
                synced_version = Some(outcome.version_num);
                // When the merged tree equals head, adopt its signature so the
                // restore's own writes don't trigger a redundant re-upload.
                if !outcome.local_diverged {
                    post_restore_set_hash = outcome.disk_set_hash.clone();
                }
                let touched = outcome.files_written;
                wrote_files = touched > 0;
                if touched > 0 {
                    tracing::info!(
                        save_id = %save.save_id,
                        version_num = outcome.version_num,
                        restored = outcome.files_restored,
                        backed_up = outcome.conflicts_backed_up,
                        local_wins = outcome.conflicts_local_wins,
                        bytes = outcome.bytes_extracted,
                        "auto-restore diff: applied {} files (incl. {} conflict-backups), {} kept local",
                        touched,
                        outcome.conflicts_backed_up,
                        outcome.conflicts_local_wins
                    );
                    let _ = events_tx
                        .send(AgentEvent::SaveAutoRestored {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            version_num: outcome.version_num,
                            files_extracted: touched,
                            bytes_extracted: outcome.bytes_extracted,
                            set_hash: post_restore_set_hash.clone(),
                        })
                        .await;
                    if outcome.conflicts_backed_up > 0 {
                        if let Some(dir) = outcome.conflict_dir.clone() {
                            let _ = events_tx
                                .send(AgentEvent::SaveConflictsBackedUp {
                                    save_id: save.save_id.clone(),
                                    game_slug: save.game_slug.clone(),
                                    count: outcome.conflicts_backed_up,
                                    conflict_dir: dir,
                                })
                                .await;
                        }
                    }
                    // Tell the agent loop to rebuild the fs watcher now that
                    // the directory actually has contents. Safe to send even
                    // if it was already armed; `arm_watcher` overwrites.
                    let _ = cmd_tx
                        .send(AgentCommand::RearmWatcher(save.save_id.clone()))
                        .await;
                } else if outcome.conflicts_local_wins > 0 {
                    tracing::debug!(
                        save_id = %save.save_id,
                        local_wins = outcome.conflicts_local_wins,
                        "auto-restore diff: nothing copied; {} files newer locally",
                        outcome.conflicts_local_wins
                    );
                }
                // Nothing written, and still this device is at that version now. Kept
                // only in memory, the next service start read the old number, saw the
                // cloud ahead and downloaded the whole snapshot again to write nothing.
                if touched == 0 {
                    let _ = events_tx
                        .send(AgentEvent::SaveSynced {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            version_num: outcome.version_num,
                            set_hash: post_restore_set_hash.clone(),
                        })
                        .await;
                }
            }
            // Nothing to pull, either way. `run_auto_restore` already logged which
            // case it was, so don't second-guess it here; the old unconditional "no
            // snapshots yet" line contradicted the up-to-date path. Neither arm
            // touches `synced_version`: the gate only fires when this device is
            // already at or past head, so writing the server's number back could walk
            // our own cursor backwards.
            Ok(AutoRestorePull::AlreadyAtHead { .. }) => {}
            Ok(AutoRestorePull::NothingRemote) => {}
            Err(e) => {
                // A 404 means the save has no record/snapshot on the backend
                // (carried over from another account, stale state, or the
                // remote was purged). It's not a transient failure, so don't
                // raise it to the user as an error and don't keep retrying on
                // the short cooldown; park it on a long backoff (below).
                let api_err = e.downcast_ref::<ApiError>();
                let not_on_server = matches!(api_err, Some(ApiError::NotFound));
                // A 401 is session-wide, not per-save: at launch the stored cloud JWT
                // can be expired and the desktop's refresh path hasn't pushed a fresh
                // token into this client yet, so the startup reconciliation sweep
                // would emit one `SaveAutoRestoreFailed` per tracked save, a burst of
                // "could not restore" popups. Swallow it (the global cloud status
                // already reflects the session problem) and let the normal short
                // cooldown retry once the token is refreshed.
                let unauthorized = matches!(api_err, Some(ApiError::Unauthorized));
                // A 429 is the rolling bandwidth limiter, not a per-save failure:
                // during a reconciliation sweep every tracked save races for the
                // same window, so one over-quota moment 429s a dozen restores at
                // once. Treated as a failure it burned the escalation budget and
                // fired "keeps failing to restore (3×)" for saves that were never
                // broken. Honour the server's retry_after and don't count it.
                let throttled = match api_err {
                    Some(ApiError::RateLimited {
                        retry_after_seconds,
                        ..
                    }) => Some(*retry_after_seconds),
                    _ => None,
                };
                let offline = is_network_unreachable(&e) && network_outage_within_grace();
                if not_on_server {
                    disposition = AutoRestoreDisposition::NotOnServer;
                    tracing::debug!(
                        save_id = %save.save_id,
                        "agent: auto-restore: save not on server (404); backing off"
                    );
                } else if let Some(retry_after_secs) = throttled {
                    disposition = AutoRestoreDisposition::Throttled { retry_after_secs };
                    tracing::debug!(
                        save_id = %save.save_id,
                        retry_after_secs,
                        "agent: auto-restore throttled (429); waiting the server window"
                    );
                } else if offline {
                    disposition = AutoRestoreDisposition::Offline;
                    tracing::debug!(
                        save_id = %save.save_id,
                        error = %format!("{e:#}"),
                        "agent: auto-restore deferred, no network"
                    );
                } else if unauthorized {
                    disposition = AutoRestoreDisposition::Unauthorized;
                    tracing::debug!(
                        save_id = %save.save_id,
                        "agent: auto-restore deferred, session unauthorized (token refresh pending)"
                    );
                } else if let Some(moved) = follow_the_copies(&save, &e).await {
                    // The new slot has no restore in flight to finish.
                    let _ = cmd_tx.send(AgentCommand::AddSave(moved)).await;
                    return;
                } else {
                    let chain = format!("{e:#}");
                    tracing::warn!(
                        save_id = %save.save_id,
                        error = %chain,
                        "agent: auto-restore failed"
                    );
                    let _ = events_tx
                        .send(AgentEvent::SaveAutoRestoreFailed {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            error: chain.clone(),
                        })
                        .await;
                    disposition = AutoRestoreDisposition::Failed(chain);
                }
            }
        }
        // Always clear the slot's `restoring` flag, even on failure: the
        // reconciliation sweep is responsible for retrying once the
        // cooldown (or, on repeated failures, the escalating backoff the
        // handler arms from `outcome`) expires; we just need to mark this
        // attempt as done.
        let _ = cmd_tx
            .send(AgentCommand::AutoRestoreFinished {
                id: save.save_id.clone(),
                disposition,
                synced_version,
                post_restore_set_hash,
                wrote_files,
            })
            .await;
    });
}

/// The save on the folder its copies were taken from, when `failed` is the refusal
/// to write them one level off ([`crate::level`]) and it can be moved there. Until
/// Dec 2026 the refusal was the end of it: the folder never synced again.
///
/// The caller hands it back with `AddSave`, which replaces the slot along with
/// whatever it had in flight. No `RemoveSave` first: it aborts the task sending it.
async fn follow_the_copies(save: &WatchedSave, failed: &anyhow::Error) -> Option<Box<WatchedSave>> {
    let wrong = failed.downcast_ref::<crate::level::WrongLevel>()?;
    let crate::level::Home::There(home) = wrong.home.clone() else {
        return None;
    };
    let (row, to) = (save.clone(), home.clone());
    let moved = tokio::task::spawn_blocking(move || crate::library::follow_the_copies(&row, &to))
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
    match moved {
        Ok(moved) => {
            let moved = moved?;
            tracing::info!(
                save_id = %save.save_id,
                game_slug = %save.game_slug,
                from = %save.local_path.display(),
                to = %home.display(),
                "agent: this save's copies are from another folder; following them"
            );
            Some(Box::new(moved))
        }
        Err(e) => {
            tracing::warn!(
                save_id = %save.save_id,
                to = %home.display(),
                error = %format!("{e:#}"),
                "agent: this save's copies are from another folder, and it can't be moved there"
            );
            None
        }
    }
}

/// The save folder's own mtime (its inode, not recursive), as an
/// `OffsetDateTime`, or `None` if it can't be stat'd. This is the sampled
/// [`kernel::Observation::folder_mtime`] the sans-IO session veto consumes:
/// same source as [`is_path_recently_touched`], but the recency comparison
/// now lives in the kernel against an injected `now`.
fn folder_own_mtime(path: &Path) -> Option<OffsetDateTime> {
    // The shared folder's own moves with its neighbours, so a group goes by its
    // files. A deleted one still shows: the newest of the rest is another.
    if let Some(group) = crate::filegroup::FileGroup::of(path) {
        return group
            .files()
            .into_iter()
            .filter_map(|(_, file)| std::fs::metadata(file).and_then(|m| m.modified()).ok())
            .max()
            .map(OffsetDateTime::from);
    }
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(OffsetDateTime::from)
}

/// The greatest mtime between the folder itself and its immediate files (not
/// recursive: cheap and enough, since a save being written leaves a new or touched
/// file at the first level, such as Factorio's `.zip` in `saves/`). `None` when the
/// folder cannot be read.
fn dir_max_mtime(dir: &Path) -> Option<std::time::SystemTime> {
    let mut max = std::fs::metadata(dir).ok().and_then(|m| m.modified().ok());
    if let Ok(read) = std::fs::read_dir(dir) {
        for entry in read.flatten() {
            if let Ok(m) = entry.metadata() {
                if let Ok(t) = m.modified() {
                    max = Some(match max {
                        Some(cur) if cur >= t => cur,
                        _ => t,
                    });
                }
            }
        }
    }
    max
}

/// Walks the probed candidate folders, updates their mtime baselines and returns the
/// ones rewritten since the last tick. The `None` baseline (a first sighting) is only
/// seeded, never reported, which avoids attributing a pre-existing recent file to a
/// write nobody witnessed. Pure (no process IO and no persistence) so it can be
/// tested.
fn probe_detect_writes(
    probes: &mut HashMap<PathBuf, Option<std::time::SystemTime>>,
) -> Vec<PathBuf> {
    let mut written = Vec::new();
    for (dir, baseline) in probes.iter_mut() {
        let Some(current) = dir_max_mtime(dir) else {
            continue;
        };
        let is_write = matches!(*baseline, Some(prev) if current > prev);
        *baseline = Some(current);
        if is_write {
            written.push(dir.clone());
        }
    }
    written
}

/// Detection (phase 3, ADR 0020): probes the candidates and, for the ones rewritten
/// since the last tick, records the process-to-write correlation when a game is alive
/// and persists the store. It is what breaks the chicken and egg: playing an
/// untracked game finally leaves the +0.50 trace the next scan needs to promote it to
/// `High`.
fn probe_candidates(
    probes: &mut HashMap<PathBuf, Option<std::time::SystemTime>>,
    sys: &System,
    corr_store: &mut crate::correlation::CorrelationStore,
    corr_path: Option<&Path>,
) {
    let written = probe_detect_writes(probes);
    if written.is_empty() {
        return;
    }
    // Processes are only sampled when there really was a write (lazily).
    let games = crate::correlation::sample_game_processes(sys);
    if games.is_empty() {
        return;
    }
    let mut learned = false;
    for dir in &written {
        let games = crate::correlation::writer_for(games.clone(), dir, "");
        if games.is_empty() {
            continue;
        }
        learned = true;
        tracing::info!(
            dir = %dir.display(),
            process = %games[0].name,
            "agent: probe write correlated to live game; recording"
        );
        corr_store.record(dir, &games);
    }
    if !learned {
        return;
    }
    if let Some(p) = corr_path {
        if let Err(e) = corr_store.save(p) {
            tracing::debug!(error = %e, "agent: failed to persist correlation store (probe)");
        }
    }
}

/// Internal restore primitive returning the outcome summary or `None` if
/// the server has no snapshots for this save (in which case auto-restore
/// is a no-op, not a failure).
struct AutoRestoreOutcome {
    version_num: i64,
    /// Files copied from the remote snapshot into the local folder (those
    /// that were missing locally). Bytes equal between staging and local
    /// don't count.
    files_restored: u64,
    /// Every file the pull wrote into the folder: the missing ones and the
    /// overwritten ones, parked first or not ([`RestoreStats::files_written`]).
    files_written: u64,
    /// Files where the local copy was preserved because its mtime was
    /// newer than the remote (or `conflict_root` was unset; see
    /// `restore_files_into` for the fallback path).
    conflicts_local_wins: u64,
    /// Files where the local copy was moved into the conflict backup dir
    /// before being overwritten by the remote version (ADR 0014).
    conflicts_backed_up: u64,
    /// Where the local versions were parked, if any. `None` when
    /// `conflicts_backed_up == 0`.
    conflict_dir: Option<PathBuf>,
    /// Total bytes copied. Sum of `restored` + `conflicts_resolved_remote`
    /// file sizes.
    bytes_extracted: u64,
    /// True when the merged local tree is strictly ahead of the head we pulled:
    /// some local file was newer (kept on mtime) or local-only. The conflict
    /// reconcile path uses this to decide whether the follow-up upload carries
    /// real data (`true` → push it, fast-forwarding from the new head) or would
    /// just mint a redundant copy of head (`false` → settle without uploading).
    local_diverged: bool,
    /// Cheap set signature (`"<paths+sizes+mtimes>:"`, content half empty) of
    /// the local folder *after* the merge, in the exact format
    /// `upload_directory_checked` compares against. When the tree matches head
    /// (`!local_diverged`) the caller stores this as the slot's
    /// `last_set_hash`, so the fs events the merge itself triggered settle as a
    /// no-op `Skipped` instead of firing a redundant upload. `None` if the
    /// post-merge walk failed (best-effort; we just skip the optimisation).
    disk_set_hash: Option<String>,
}

/// Per-file outcome accounting for diff-based restore. Returned by
/// `restore_files_into` and embedded into `AutoRestoreOutcome`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RestoreStats {
    /// Files copied from `source` into `target` because they were missing
    /// from `target`.
    pub restored: usize,
    /// Files present in both `source` and `target` with identical bytes.
    /// Left as-is.
    pub skipped: usize,
    /// Files where bytes differ and the *remote* won by mtime, so we
    /// overwrote the local copy with the staged remote version.
    pub conflicts_resolved_remote: usize,
    /// Files where bytes differ and the *local* won by mtime, so we left
    /// the local copy alone. Also incremented as a safety fallback when
    /// `conflict_backup_dir` is `None` and the remote would have won.
    pub conflicts_resolved_local: usize,
    /// Files where the local copy was moved into the conflict backup dir
    /// before being replaced by the remote version (subset of
    /// `conflicts_resolved_remote`).
    pub conflicts_backed_up: usize,
    /// Total bytes copied across `restored` + `conflicts_resolved_remote`.
    /// Useful for the `SaveAutoRestored` event payload.
    pub bytes_restored: u64,
    /// Files present locally (`target`) but absent from the remote snapshot
    /// (`source`): local-only content the merge left untouched. Together with
    /// `conflicts_resolved_local` this tells the caller whether the merged tree
    /// genuinely diverges from the head (a follow-up upload carries real data)
    /// or matches it exactly (re-uploading would only mint a redundant no-op
    /// version). Counted with the same recursive walk as the restore itself.
    pub target_only: usize,
}

impl RestoreStats {
    /// The files this merge wrote: the missing ones plus every overwrite. Not
    /// `restored + conflicts_backed_up`: a local copy already in the cloud is
    /// overwritten without being parked, so a pull that only replaced files (a
    /// game rotating its autosaves over the same names) counted none, sent no
    /// "restored" event, and its signature never reached `state.json`. The next
    /// start uploaded the pulled version again (Factorio v5871, 17-12-2026).
    pub fn files_written(&self) -> usize {
        self.restored + self.conflicts_resolved_remote
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_auto_restore(
    api: &ApiClient,
    save: &WatchedSave,
    conflict_root: Option<&Path>,
    retention: Duration,
    known_version: Option<i64>,
    // The folder's set signature when it was last uploaded or pulled. When the
    // folder still has it, every file in it is a version the cloud keeps, and
    // the newer head replaces them with no conflict copies. `None` (a backup
    // the server turned down: local has news) keeps every copy.
    synced_set_hash: Option<&str>,
    // A head somebody else already learned, to skip the fetch. It carries a
    // version but no id, so it can only be trusted for a save whose local id
    // *is* the cloud's, and every caller today passes `None` and takes the
    // resolving path below. Don't start passing it without carrying the id
    // alongside: a version read off one row and downloaded from another 404s.
    cached_latest: Option<i64>,
    shared_manifest: Option<Arc<tokio::sync::OnceCell<crate::api::CloudManifest>>>,
) -> Result<AutoRestorePull> {
    // Prefer the version the cloud_pull poller already learned this tick: it
    // fetched the whole manifest once, so reusing it spares us a per-save
    // `cloud_sync`/`get_save` round-trip (the old sweep N+1). When the poller
    // cache is cold (cold start), the sweep's `shared_manifest` cell fills
    // that role: one fetch for the whole batch of restores. Only the
    // authoritative force-restore / pre-launch barrier paths (which pass
    // neither) and self-hosted / headless one-offs hit the network per save.
    // Which cloud row is this save, and how far ahead is it? The two answers
    // come together on purpose: the id we must do the IO with is not always the
    // id we track locally (see `CloudManifest::entry_for`), and a version read
    // off one row while downloading from another is how a restore 404s.
    let (cloud_id, latest) = match cached_latest {
        Some(v) => (save.save_id.clone(), Some(v)),
        None => {
            if api.is_cloud().await {
                let manifest = match &shared_manifest {
                    Some(cell) => cell
                        .get_or_try_init(|| async { api.cloud_sync().await })
                        .await?
                        .clone(),
                    None => api.cloud_sync().await?,
                };
                match manifest.entry_for(&save.save_id, &save.game_slug, &save.label) {
                    Some(e) => {
                        if e.save_id != save.save_id {
                            // Loud, because for two weeks this was silent: the
                            // lookup missed, the sweep read "the server has
                            // nothing", and a save that was fourteen versions
                            // behind looked converged.
                            tracing::warn!(
                                local_save_id = %save.save_id,
                                cloud_save_id = %e.save_id,
                                game_slug = %save.game_slug,
                                label = %save.label,
                                "agent: local save id isn't the cloud's; matched by (game, label) instead"
                            );
                        }
                        (e.save_id.clone(), Some(e.latest_version_num))
                    }
                    None => (save.save_id.clone(), None),
                }
            } else {
                // Self-hosted addresses rows by the id in the URL and never
                // relabels them, so there is nothing to resolve.
                (
                    save.save_id.clone(),
                    api.get_save(&save.save_id).await?.latest_version_num,
                )
            }
        }
    };
    // Version gate: if we're already synced to the server's latest version,
    // there's nothing newer from another device to pull, so skip the expensive
    // download-to-diff entirely. This is the fix for the bandwidth blowout:
    // the sweep used to re-download the full snapshot every ~50s just to diff
    // it against a folder that hadn't changed, exhausting the 15-min cloud
    // quota (429 storm) and starving real uploads. A genuine cross-device
    // update bumps the server version above `known_version` and still pulls.
    // A locally empty/missing folder is the one case where "already on the
    // latest version" is a lie worth pulling for: the user wiped the save
    // (manual cleanup, uninstall, deleted folder) and the cloud copy is the
    // only one left. Restoring it is exactly what they want, so don't let the
    // version gate short-circuit an empty folder, so fall through to the download
    // even when `known >= v`.
    if let (Some(v), Some(known)) = (latest, known_version) {
        if known >= v && !is_path_empty_or_missing(&save.local_path) {
            tracing::debug!(
                save_id = %save.save_id,
                version = v,
                "agent: auto-restore: already synced to latest version; skipping download"
            );
            if let Some(root) = conflict_root {
                if let Err(e) = cleanup_old_conflicts(root, retention).await {
                    tracing::debug!(error = %e, "cleanup_old_conflicts failed (up-to-date path)");
                }
            }
            return Ok(AutoRestorePull::AlreadyAtHead { version_num: v });
        }
    }
    let Some(version) = latest else {
        tracing::debug!(
            save_id = %save.save_id,
            "agent: auto-restore: the server has no snapshots yet; nothing to restore"
        );
        // Still sweep TTL before bailing, which keeps the conflict dir bounded
        // even for saves whose remote has been purged.
        if let Some(root) = conflict_root {
            if let Err(e) = cleanup_old_conflicts(root, retention).await {
                tracing::debug!(error = %e, "cleanup_old_conflicts failed (no-snapshot path)");
            }
        }
        return Ok(AutoRestorePull::NothingRemote);
    };
    // The download is the expensive half, so find out first whether the result
    // could land anywhere. A folder on a drive that is not mounted used to be
    // found out after pulling the whole snapshot: Galak-Z, 1 GB, eight times in
    // 27 minutes on one Steam Deck.
    ensure_restore_target_writable(&save.local_path)?;
    // Stage the snapshot in a private temp dir so we never overwrite the
    // user's local files during extraction. The staging dir is empty by
    // construction, so the download lands in it cleanly even with
    // `force=false`. Cleanup happens in `cleanup_staging` at the end (and on
    // drop, for the early returns).
    let staging_dir = crate::restore::new_staging_dir()?;
    let staging = staging_dir.path().to_path_buf();

    let download_result = crate::restore::download_into_staging(
        api,
        // The cloud's id for this row, which is what the manifest and blob
        // endpoints answer to. Passing the local one 404s whenever the two
        // drifted apart.
        &cloud_id,
        version,
        &save.local_path,
        &staging,
        crate::restore::RestoreOptions {
            skip_verify: false,
            force: false,
            // Dedup against the *live* folder, not `staging`: staging is empty
            // by construction, so indexing it would find nothing to reuse.
            // Bytes already on disk aren't pulled again (ADR 0021 D.13): under
            // another name they are copied into staging, and at their own path
            // they stay put and the merge below takes them from `in_place`.
            reuse_from: Some(save.local_path.clone()),
            leave_in_place: true,
            // Auto-restore: gate shut unless the user opened it for this game.
            // Writing the config of the PC that uploaded the snapshot over this
            // one with nobody watching is exactly the crash to avoid, so the
            // default stays no; but in some games the config and the save are
            // the same file, and there keeping it shut restores half a save.
            gate: hoard_core::kernel::fileclass::RestoreGate {
                shields: crate::savefilter::shields_for_slug(&save.game_slug),
                allow_device_local: save.allow_device_local.unwrap_or(false),
                // Only while the user has not decided: an explicit no stands.
                config_may_be_save: save.allow_device_local.is_none()
                    && crate::savefilter::catalog_tags_config_as_save(
                        &save.game_slug,
                        &save.local_path,
                    ),
                named_files: if save.allow_device_local.is_none() {
                    crate::savefilter::catalog_named_files(&save.game_slug)
                } else {
                    Vec::new()
                },
                rules: crate::filerules::for_folder(&save.local_path),
                ..Default::default()
            },
            // Nothing is placed from here: `restore_files_into` below does the
            // merge, narrowing included, and parks its own losers under
            // `conflict_root`.
            backup_root: None,
            staging_root: None,
            narrow: None,
        },
        |_, _| {},
    )
    .await;

    let (in_place, version_files) = match download_result {
        Ok(o) => (o.in_place, o.version_files),
        Err(e) => {
            cleanup_staging(&staging).await;
            return Err(e);
        }
    };

    let (target, staged, held) = (save.local_path.clone(), staging.clone(), in_place.clone());
    let misrooted = tokio::task::spawn_blocking(move || {
        crate::restore::misrooted_snapshot(&target, &staged, &held)
    })
    .await
    .unwrap_or(None);
    if let Some(wrong) = misrooted {
        cleanup_staging(&staging).await;
        return Err(wrong.into());
    }
    // Before the merge: it leaves out what is not known to be a save.
    let filter = crate::backup::SourceFilter::for_slug(&save.game_slug);
    crate::backup::learn_version(&save.local_path, &filter, &version_files)?;

    // Per-attempt timestamped subdir so concurrent restores never collide
    // and the TTL sweep can drop the whole subtree in one shot. We compute
    // it lazily *only if* a conflict_root is configured; `restore_files_into`
    // treats `None` as the safe legacy fallback.
    let conflict_backup_dir: Option<PathBuf> = conflict_root.map(|root| {
        let ts = OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_else(|_| "unknown-ts".to_string())
            // Colons aren't legal in Windows paths and look weird everywhere.
            .replace(':', "-");
        root.join(&save.save_id).join(ts)
    });

    // Still as the last sync left it? Same walk, same cheap signature (paths,
    // sizes, mtimes, no bytes read) as the backup's own skip.
    let local_in_cloud = match synced_set_hash {
        Some(synced) => {
            let synced = synced
                .split_once(':')
                .map_or(synced, |(c, _)| c)
                .to_string();
            let path = save.local_path.clone();
            let filter = crate::backup::SourceFilter::for_slug(&save.game_slug);
            tokio::task::spawn_blocking(move || {
                crate::backup::walk_source(&path, &filter)
                    .ok()
                    .map(|files| crate::backup::compute_set_signature(&files))
            })
            .await
            .ok()
            .flatten()
            .is_some_and(|now| now == synced)
        }
        None => false,
    };
    if local_in_cloud {
        tracing::debug!(
            save_id = %save.save_id,
            "agent: auto-restore: folder unchanged since the last sync, no conflict copies"
        );
    }

    let copy_result = restore_files_into_with(
        &save.local_path,
        &staging,
        &in_place,
        conflict_backup_dir.as_deref(),
        &crate::backup::SourceFilter::for_slug(&save.game_slug),
        local_in_cloud,
    )
    .await;
    cleanup_staging(&staging).await;

    // Best-effort TTL sweep regardless of the per-file outcome, because we want
    // bounded disk usage even when the current restore had no conflicts.
    if let Some(root) = conflict_root {
        if let Err(e) = cleanup_old_conflicts(root, retention).await {
            tracing::debug!(error = %e, "cleanup_old_conflicts failed");
        }
    }

    let stats = copy_result?;
    let dir_used = if stats.conflicts_backed_up > 0 {
        conflict_backup_dir
    } else {
        None
    };

    // Did anything local survive the merge that head doesn't have? A newer
    // local file (kept on mtime) or a local-only file means the merged tree is
    // ahead of head; otherwise the tree now equals head exactly.
    let local_diverged = stats.conflicts_resolved_local > 0 || stats.target_only > 0;
    // Cheap (no byte reads) signature of the merged folder, in the composite
    // `"<cheap>:"` shape `upload_directory_checked` splits on, and the empty
    // content half is fine because the fast-path skip only compares the cheap
    // half. Best-effort: a walk error just drops the redundant-upload
    // optimisation, never blocks the restore.
    let disk_set_hash = crate::backup::walk_source(
        &save.local_path,
        &crate::backup::SourceFilter::for_slug(&save.game_slug),
    )
    .ok()
    .map(|files| format!("{}:", crate::backup::compute_set_signature(&files)));

    Ok(AutoRestorePull::Merged(AutoRestoreOutcome {
        version_num: version,
        files_restored: stats.restored as u64,
        files_written: stats.files_written() as u64,
        conflicts_local_wins: stats.conflicts_resolved_local as u64,
        conflicts_backed_up: stats.conflicts_backed_up as u64,
        conflict_dir: dir_used,
        bytes_extracted: stats.bytes_restored,
        local_diverged,
        disk_set_hash,
    }))
}

/// What a reconcile pull found. Three answers and not `Option`, because the two
/// empty ones are not the same fact and the 409 handler has to tell them apart:
/// "the local folder already holds the server's head" is a safe place to
/// fast-forward from, while "the server has no row I can see" means we know
/// nothing about the remote content and must not push over it.
enum AutoRestorePull {
    /// Downloaded and merged into the live folder.
    Merged(AutoRestoreOutcome),
    /// The version gate held: this device is already at the server's head, so
    /// there was nothing newer to pull.
    AlreadyAtHead { version_num: i64 },
    /// The server has no snapshot for this save: purged, or a row we can't resolve.
    NothingRemote,
}

/// Why the cloud's copy could not be merged after a 409, by what ends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MergeFailure {
    /// The server named a wait, and keeps it.
    Throttled { retry_after_secs: u32 },
    /// The way to the server: heals on its own.
    Connection,
    /// Anything about this folder or this version: a file where the other
    /// machine has a folder, no permission, a full disk. Asking again gets the
    /// same answer, so it climbs the conflict ladder and ends with the user.
    /// All of it used to go back on the flat ten minutes, for ever, downloading
    /// the version each time to fail on the same file.
    Stuck,
}

fn merge_failure(e: &anyhow::Error) -> MergeFailure {
    let api = e.chain().find_map(|c| c.downcast_ref::<ApiError>());
    match api {
        Some(ApiError::RateLimited {
            retry_after_seconds,
            ..
        }) => MergeFailure::Throttled {
            retry_after_secs: *retry_after_seconds,
        },
        Some(
            ApiError::Network(_)
            | ApiError::Unauthorized
            | ApiError::StorageUnreachable { .. }
            | ApiError::Server { .. },
        ) => MergeFailure::Connection,
        Some(_) => MergeFailure::Stuck,
        None if e.chain().any(|c| c.is::<reqwest::Error>()) => MergeFailure::Connection,
        None => MergeFailure::Stuck,
    }
}

/// Best-effort tempdir cleanup. We log but never propagate the error: a
/// leaked staging dir is annoying but not user-visible, and the next restore
/// sweeps it once it is a week old (`restore::new_staging_dir`).
async fn cleanup_staging(staging: &Path) {
    if let Err(e) = tokio::fs::remove_dir_all(staging).await {
        tracing::debug!(
            staging = %staging.display(),
            error = %e,
            "agent: failed to clean up restore staging dir"
        );
    }
}

/// Walk `conflict_root` two levels deep (`<save_id>/<timestamp>/`) and
/// remove every timestamp dir whose mtime is older than `now - retention`.
/// No-op when the root doesn't exist (typical fresh install). Errors are
/// logged but never propagated: a stuck conflict dir is much better than
/// killing the auto-restore tick.
pub(crate) async fn cleanup_old_conflicts(conflict_root: &Path, retention: Duration) -> Result<()> {
    if !conflict_root.exists() {
        return Ok(());
    }
    let cutoff = std::time::SystemTime::now()
        .checked_sub(retention)
        .unwrap_or(std::time::UNIX_EPOCH);
    let mut save_entries = tokio::fs::read_dir(conflict_root)
        .await
        .with_context(|| format!("reading conflict root {}", conflict_root.display()))?;
    while let Some(save_entry) = save_entries.next_entry().await? {
        if !save_entry.file_type().await?.is_dir() {
            continue;
        }
        let save_dir = save_entry.path();
        let mut ts_entries = match tokio::fs::read_dir(&save_dir).await {
            Ok(it) => it,
            Err(e) => {
                tracing::debug!(
                    dir = %save_dir.display(),
                    error = %e,
                    "agent: skipping unreadable conflict save dir"
                );
                continue;
            }
        };
        while let Some(ts_entry) = ts_entries.next_entry().await? {
            if !ts_entry.file_type().await?.is_dir() {
                continue;
            }
            let ts_dir = ts_entry.path();
            let mtime = match ts_entry.metadata().await.and_then(|m| m.modified()) {
                Ok(t) => t,
                Err(e) => {
                    tracing::debug!(
                        dir = %ts_dir.display(),
                        error = %e,
                        "agent: couldn't read conflict ts mtime; leaving it alone"
                    );
                    continue;
                }
            };
            if mtime < cutoff {
                match tokio::fs::remove_dir_all(&ts_dir).await {
                    Ok(()) => tracing::info!(
                        dir = %ts_dir.display(),
                        "agent: removed expired conflict backup"
                    ),
                    Err(e) => tracing::warn!(
                        dir = %ts_dir.display(),
                        error = %e,
                        "agent: failed to remove expired conflict backup"
                    ),
                }
            }
        }
    }
    Ok(())
}

/// Merge the version staged under `source` into `target` non-destructively,
/// resolving per-file conflicts via mtime (ADR 0014).
///
/// Decided first, for every file:
///
/// - `target/rel` missing → write it; bump `restored`.
/// - `target/rel` exists with identical bytes → skip; bump `skipped`.
/// - `target/rel` exists with different bytes:
///   - `local_mtime > remote_mtime + 1s` → local wins, untouched; bump
///     `conflicts_resolved_local`.
///   - Otherwise (remote newer, or within ±1s tolerance) → remote wins.
///     If `conflict_backup_dir` is `Some(dir)`, keep `target/rel` as
///     `dir/rel`, bump `conflicts_backed_up` and
///     `conflicts_resolved_remote`. If `conflict_backup_dir` is `None`, *do
///     not* overwrite: bump `conflicts_resolved_local` as a safety fallback
///     (legacy 1.5.4 behaviour) and log a warn.
///
/// Then written all at once or not at all ([`crate::restore::swap_in`]): on an
/// error `target` is as it was.
///
/// `target` can be a single file, for the saves that are one.
///
/// `local_in_cloud` says `target` is still exactly as the last sync left it:
/// then a file the remote replaces is a version the cloud already keeps, and it
/// is replaced with no conflict copy.
///
/// `in_place` is the rest of the version: the files the download found in
/// `target` already and left there. They are part of it for every question about
/// its shape, and only counted here, unless they changed since.
pub(crate) async fn restore_files_into_with(
    target: &Path,
    source: &Path,
    in_place: &[crate::restore::InPlace],
    conflict_backup_dir: Option<&Path>,
    filter: &crate::backup::SourceFilter,
    local_in_cloud: bool,
) -> Result<RestoreStats> {
    let staged = {
        let source = source.to_path_buf();
        tokio::task::spawn_blocking(move || crate::restore::list_staged(&source)).await??
    };
    // Staged ones first: the loop below walks both lists together.
    let names: Vec<String> = staged
        .iter()
        .chain(in_place.iter().map(|f| &f.rel))
        .map(|p| crate::restore::slashed(p))
        .collect();
    let narrowing = crate::backup::Narrowing::of(target, filter);
    let group = crate::filegroup::FileGroup::of(target);
    // A save that is one file: `target` is the file itself, not a folder to
    // write it into.
    let single_file = group.is_none() && {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        crate::restore::is_single_file_snapshot(target, &names)
    };
    if single_file {
        crate::restore::ensure_single_file_shape(target, &names)?;
    }
    let live_file = target;
    let target = group.as_ref().map_or(target, |g| g.dir.as_path());
    // The name the other machine gave the game, which is not always this one's.
    let whose = match &group {
        Some(_) => kernel::filegroup::only_stem(names.iter().map(String::as_str)),
        None => None,
    };
    let in_prefix = crate::restore::in_wine_prefix(target);
    // Originals the cloud already has, kept only for as long as the swap can
    // still be undone. Under staging, so they go when it does.
    let undo_dir = source.join(".hoard-undo");
    let mut stats = RestoreStats::default();
    let mut incoming: Vec<crate::restore::Incoming> = Vec::new();
    // Relative paths seen in the remote snapshot. Used after the merge to spot
    // local-only files (in `target`, not in `source`) → `stats.target_only`.
    let mut source_rels: HashSet<PathBuf> = HashSet::new();

    for (rel, name) in staged.iter().zip(&names) {
        let path = source.join(rel);
        let placed = match &group {
            Some(g) => {
                let Some(here) = g.place(name, whose) else {
                    continue;
                };
                PathBuf::from(here)
            }
            None => rel.clone(),
        };
        let rel = placed.as_path();
        let dest = if single_file {
            live_file.to_path_buf()
        } else {
            crate::restore::dest_in(target, rel, in_prefix)
        };
        // By the name it has on disk, so a file matched under other capitals
        // does not count as local-only below.
        source_rels.insert(dest.strip_prefix(target).unwrap_or(rel).to_path_buf());
        // Nor is the game itself written into a folder that is its install:
        // heads uploaded before the upload filter carry it, and another
        // machine's build of the game is not this one's to replace.
        let size = tokio::fs::metadata(&path).await.map_or(0, |m| m.len());
        if !single_file && !narrowing.keeps(&crate::restore::slashed(rel), size) {
            continue;
        }
        let dest = crate::restore::through_link(dest)?;
        // Taken before the comparison: a write that lands after it is seen by
        // the swap, which then leaves the folder alone.
        let seen = crate::restore::Seen::at(&dest);
        let mut keep_at = undo_dir.join(rel);
        if dest.exists() {
            if dest.is_dir() {
                anyhow::bail!(
                    "{} is a folder here, but a file in this version",
                    dest.display()
                );
            }
            let (staged, live) = (path.clone(), dest.clone());
            let same =
                tokio::task::spawn_blocking(move || crate::restore::same_bytes(&staged, &live))
                    .await?
                    .with_context(|| format!("comparing with {}", dest.display()))?;
            if same {
                stats.skipped += 1;
                continue;
            }
            // Bytes differ. The resolution policy is the kernel's; this shell
            // samples the mtime winner and executes the chosen branch. A one-second
            // tolerance covers FAT32 and friends; remote ties take the local side
            // so a close call doesn't trash data.
            let local_wins = local_mtime_wins(&dest, &path).await;
            match kernel::restore_merge::resolve_conflict(
                local_wins,
                conflict_backup_dir.is_some(),
                local_in_cloud,
            ) {
                kernel::restore_merge::ConflictResolution::KeepLocal => {
                    if local_wins {
                        tracing::debug!(
                            rel = %rel.display(),
                            "auto-restore diff: local wins on mtime"
                        );
                    } else {
                        // Remote looked newer but there's no
                        // conflict_backup_dir (legacy fallback): never
                        // destroy local data.
                        tracing::warn!(
                            rel = %rel.display(),
                            "auto-restore diff: remote appears newer but no conflict_backup_dir; keeping local"
                        );
                    }
                    stats.conflicts_resolved_local += 1;
                    continue;
                }
                kernel::restore_merge::ConflictResolution::TakeRemote => {}
                kernel::restore_merge::ConflictResolution::BackupThenTakeRemote => {
                    keep_at = conflict_backup_dir
                        .expect("BackupThenTakeRemote is only chosen when a backup dir exists")
                        .join(rel);
                    stats.conflicts_backed_up += 1;
                }
            }
            stats.conflicts_resolved_remote += 1;
        } else {
            stats.restored += 1;
        }
        stats.bytes_restored += size;
        incoming.push(crate::restore::Incoming {
            from: path,
            target: dest,
            keep_at,
            decided_on: Some(seen),
        });
    }

    for file in in_place {
        let dest = crate::restore::dest_in(target, &file.rel, in_prefix);
        source_rels.insert(dest.strip_prefix(target).unwrap_or(&file.rel).to_path_buf());
        if !narrowing.keeps(&crate::restore::slashed(&file.rel), file.size) {
            continue;
        }
        let dest = crate::restore::through_link(dest)?;
        if crate::restore::Seen::at(&dest) == file.seen {
            stats.skipped += 1;
        } else if dest.is_file() {
            // Written since it was read, so newer than the version and not in it.
            tracing::debug!(rel = %file.rel.display(), "auto-restore diff: changed under the restore, kept");
            stats.conflicts_resolved_local += 1;
        } else {
            // Gone, and there is no staged copy to put back. Nothing has been
            // written yet: the next pass finds it missing and brings it down.
            anyhow::bail!("{} changed while it was being restored", dest.display());
        }
    }

    if !incoming.is_empty() {
        let originals = conflict_backup_dir.map(Path::to_path_buf);
        tokio::task::spawn_blocking(move || {
            crate::restore::swap_in(incoming, Vec::new(), originals.as_deref())
        })
        .await??;
    }
    // One file has no neighbours to count.
    if single_file {
        return Ok(stats);
    }

    // Second pass over `target`: count files the snapshot didn't carry. These
    // are local-only and survive the merge, so the merged tree is strictly
    // ahead of head and a follow-up upload is real, not redundant. We don't
    // filter transient lock files here: a stray lock counting as divergence
    // only costs one extra upload (the safe direction), never a skipped one.
    let mut tstack: Vec<PathBuf> = vec![target.to_path_buf()];
    while let Some(dir) = tstack.pop() {
        let mut entries = match tokio::fs::read_dir(&dir).await {
            Ok(e) => e,
            // The folder can be empty or vanish mid-walk; treat as no extras.
            Err(_) => continue,
        };
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            let file_type = entry.file_type().await?;
            if file_type.is_dir() {
                tstack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let Ok(rel) = path.strip_prefix(target) else {
                continue;
            };
            // A file the backup NEVER uploads is not divergence either.
            // `disk_set_hash` is computed with `walk_source`, which already leaves the
            // litter out; counting it here puts the two halves out of step and marks
            // `local_diverged` on every auto-restore of any game with a `Player.log`
            // or a `.DS_Store`, meaning a full extra walk and content hash, forever.
            //
            // Config does still count, and deliberately: it exists only locally until
            // it is uploaded, so discarding it here would adopt a signature saying "we
            // are in sync" and the next backup would skip the file down the fast path
            // without ever having uploaded it.
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if kernel::fileclass::is_shared_mark(&rel_str) || !narrowing.backs_up(&rel_str) {
                continue;
            }
            // Nor is the game itself, in a tracked folder that is its install.
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            if !narrowing.keeps(&rel_str, size) {
                continue;
            }
            if !source_rels.contains(rel) {
                stats.target_only += 1;
            }
        }
    }

    Ok(stats)
}

/// True when the local file's mtime is more than one second newer than the remote
/// file's. Conservative on errors: when either mtime cannot be read the remote wins,
/// because a snapshot's authority comes from the server's committed timestamps, which
/// are more reliable than a local filesystem with quirks (FAT32's two-second
/// rounding, clock skew on a network share).
async fn local_mtime_wins(local: &Path, remote: &Path) -> bool {
    // Sans-IO boundary: this shell samples both mtimes; the kernel decides.
    // An unreadable file → `None` → the kernel hands the tie to the remote,
    // exactly as the old early-return `false` did.
    let local_mtime = tokio::fs::metadata(local)
        .await
        .and_then(|m| m.modified())
        .ok();
    let remote_mtime = tokio::fs::metadata(remote)
        .await
        .and_then(|m| m.modified())
        .ok();
    kernel::restore_merge::local_wins_on_mtime(local_mtime, remote_mtime)
}

/// Whether this tick belongs to the save's second folders: a pass is running,
/// or one is owed and the slot is quiet enough to start it. `true` skips the
/// reconcile for the slot, for the reason a restore's hold does.
///
/// A pass waits for the upload or restore in flight, for the game to be closed
/// and for the folders to settle. It reads and writes the same files those do.
fn mirror_gate(
    slot: &mut SaveSlot,
    config: &AgentConfig,
    cmd_tx: &mpsc::Sender<AgentCommand>,
) -> bool {
    if slot.mirror.busy() {
        return true;
    }
    slot.mirror.task = None;
    if slot.mirror.folders.is_empty() {
        return false;
    }
    let now = TokioInstant::now();
    if slot
        .mirror
        .checked_at
        .is_none_or(|at| now.duration_since(at) >= MIRROR_RECHECK)
    {
        slot.mirror.due = true;
    }
    if !slot.mirror.due || slot.mirror.not_before.is_some_and(|at| now < at) {
        return false;
    }
    if slot.in_flight.is_some() || slot.pending_op_result.is_some() || slot.is_running {
        return false;
    }
    slot.mirror.due = false;
    slot.mirror.not_before = None;
    slot.mirror.checked_at = Some(now);
    slot.mirror.task = Some(tokio::spawn(run_mirror_pass(
        slot.save.save_id.clone(),
        slot.save.game_slug.clone(),
        slot.save.local_path.clone(),
        config.conflict_root.clone(),
        config.conflict_retention_days,
        cmd_tx.clone(),
    )));
    true
}

/// One pass of [`crate::mirror::run_pass`] off the loop, reported back as
/// [`AgentCommand::MirrorDone`].
async fn run_mirror_pass(
    id: String,
    game_slug: String,
    primary: PathBuf,
    conflict_root: Option<PathBuf>,
    conflict_retention_days: u32,
    cmd_tx: mpsc::Sender<AgentCommand>,
) {
    let (save_id, root) = (id.clone(), conflict_root.clone());
    let pass = tokio::task::spawn_blocking(move || {
        let Ok(store) = crate::mirror::store_path() else {
            return crate::mirror::Report::default();
        };
        let filter = crate::backup::SourceFilter::for_slug(&game_slug);
        crate::mirror::run_pass(&crate::mirror::Pass {
            store: &store,
            save_id: &save_id,
            primary: &primary,
            filter: &filter,
            conflict_root: root.as_deref(),
            now: std::time::SystemTime::now(),
        })
    })
    .await;
    let report = pass.unwrap_or_else(|e| {
        tracing::warn!(save_id = %id, error = %e, "agent: the pass over the save's second folders died");
        crate::mirror::Report {
            retry: true,
            ..Default::default()
        }
    });
    if report.backed_up > 0 {
        if let Some(root) = &conflict_root {
            let retention = Duration::from_secs(u64::from(conflict_retention_days) * 86_400);
            if let Err(e) = cleanup_old_conflicts(root, retention).await {
                tracing::debug!(error = %e, "cleanup_old_conflicts failed");
            }
        }
    }
    let _ = cmd_tx.send(AgentCommand::MirrorDone { id, report }).await;
}

/// Re-reads which saves have second folders, and owes a pass to the ones the
/// store says are waiting for it.
///
/// The store is written by the app and the command line, and the engine learns
/// of it by the file's date: a `Reload` only tells it about saves that came or
/// went, and a second folder is neither. A pass writes the store too, and that
/// lands here like any other change; it owes nothing, because what a pass
/// leaves behind is never a folder that asks. `only` narrows it to one slot,
/// for a save that has just been attached and gets its first look.
fn refresh_mirrors(
    slots: &mut HashMap<String, SaveSlot>,
    fs_tx: &mpsc::Sender<PathBuf>,
    only: Option<&str>,
) {
    let by_save = crate::mirror::folders_by_save();
    for (id, slot) in slots.iter_mut() {
        if slot.save.track_only || only.is_some_and(|one| one != id) {
            continue;
        }
        let (want, asks) = by_save
            .get(id)
            .map(|w| (w.folders.clone(), w.asks))
            .unwrap_or_default();
        let changed = slot.mirror.folders != want;
        if changed {
            slot.mirror.watchers.clear();
            slot.mirror.rearm_at = None;
            slot.mirror.folders = want;
        }
        if slot.mirror.folders.is_empty() {
            slot.mirror.due = false;
        } else if changed || asks || only.is_some() {
            slot.mirror.due = true;
        }
    }
    arm_mirror_watchers(slots, fs_tx);
}

/// Watches every second folder that is there and not watched yet. One that is
/// missing (a drive not plugged in) is looked for again a minute later.
fn arm_mirror_watchers(slots: &mut HashMap<String, SaveSlot>, fs_tx: &mpsc::Sender<PathBuf>) {
    let now = TokioInstant::now();
    for slot in slots.values_mut() {
        let mirror = &mut slot.mirror;
        // A folder that went away took its watch with it. Dropping the dead
        // watcher is what lets the folder be watched again when it is back.
        mirror.watchers.retain(|(watched, _)| watched.is_dir());
        if mirror.watchers.len() == mirror.folders.len()
            || mirror.rearm_at.is_some_and(|at| now < at)
        {
            continue;
        }
        for folder in &mirror.folders {
            if mirror.watchers.iter().any(|(watched, _)| watched == folder) || !folder.is_dir() {
                continue;
            }
            let shields = crate::savefilter::shields_for_slug(&slot.save.game_slug);
            match build_watcher(folder, shields, fs_tx.clone()) {
                Ok((watcher, _)) => {
                    tracing::info!(
                        save_id = %slot.save.save_id,
                        path = %folder.display(),
                        "agent: fs watcher armed on a second folder"
                    );
                    mirror.watchers.push((folder.clone(), watcher));
                    // Whatever was written there while nobody watched.
                    mirror.due = true;
                }
                Err(e) => tracing::debug!(
                    save_id = %slot.save.save_id,
                    path = %folder.display(),
                    error = %e,
                    "agent: couldn't watch a second folder"
                ),
            }
        }
        mirror.rearm_at =
            (mirror.watchers.len() < mirror.folders.len()).then(|| now + MIRROR_REARM);
    }
}

/// The save a write in `path` belongs to when `path` is one of its second
/// folders. The watcher reports the folder it was armed on, so this is an
/// exact match.
fn mirror_owner_of(slots: &HashMap<String, SaveSlot>, path: &Path) -> Option<String> {
    slots
        .values()
        .find(|slot| slot.mirror.folders.iter().any(|folder| folder == path))
        .map(|slot| slot.save.save_id.clone())
}

/// Try to attach an fs debouncer to `slot`. Tolerant: a missing folder or
/// an inotify error logs and leaves `slot.watcher == None` so the agent
/// keeps running for the other slots. Re-arming later is fine, since we just
/// overwrite the field.
fn arm_watcher(slot: &mut SaveSlot, fs_tx: &mpsc::Sender<PathBuf>) {
    let path = slot.save.local_path.clone();
    let on_disk = crate::filegroup::folder_of(&path);
    if !on_disk.is_dir() && !on_disk.is_file() {
        tracing::info!(
            save_id = %slot.save.save_id,
            path = %path.display(),
            "agent: save path missing on add; fs watcher not armed"
        );
        slot.watcher = None;
        slot.watcher_rearm_at = None;
        return;
    }
    let shields = crate::savefilter::shields_for_slug(&slot.save.game_slug);
    match build_watcher(&path, shields, fs_tx.clone()) {
        Ok((w, per_dir)) => {
            // A per-directory watch is rebuilt every few minutes, so it is only
            // announced the first time.
            if per_dir && slot.watcher.is_some() {
                tracing::debug!(save_id = %slot.save.save_id, "agent: per-directory fs watcher rebuilt");
            } else {
                tracing::info!(
                    save_id = %slot.save.save_id,
                    path = %path.display(),
                    per_dir,
                    "agent: fs watcher armed"
                );
            }
            slot.watcher = Some(w);
            slot.watcher_rearm_at = per_dir.then(|| TokioInstant::now() + WATCHER_REARM);
        }
        Err(e) => {
            tracing::warn!(
                save_id = %slot.save.save_id,
                path = %path.display(),
                error = %e,
                retry_in_secs = WATCHER_REARM.as_secs(),
                "agent: couldn't arm fs watcher"
            );
            slot.watcher = None;
            slot.watcher_rearm_at = Some(TokioInstant::now() + WATCHER_REARM);
        }
    }
}

/// How long a watcher that failed waits before it is tried again, and how often a
/// per-directory one is rebuilt to take in new folders. A failed watcher used to
/// be retried on every tick: a tracked Wine prefix walked the whole disk through
/// `dosdevices/z:` every eight seconds, and logged two lines each time.
const WATCHER_REARM: Duration = Duration::from_secs(10 * 60);

/// Past this many folders a tree is not walked for a per-directory watch: no save
/// has that many, and the watches are a per-user resource the kernel caps.
const PER_DIR_WATCH_CAP: usize = 4096;

/// The real directories under `root`, `root` included, when the tree has links to
/// directories; `None` when it has none, which is nearly every save folder.
/// Nothing is followed through a link, and a folder that cannot be read is left
/// out instead of failing the lot.
fn dirs_without_links(root: &Path) -> Option<Vec<PathBuf>> {
    dirs_without_links_capped(root, PER_DIR_WATCH_CAP)
}

fn dirs_without_links_capped(root: &Path, cap: usize) -> Option<Vec<PathBuf>> {
    let mut walk = FairWalk::new(root.to_path_buf());
    let mut linked = false;
    let mut dirs = Vec::new();
    while dirs.len() < cap {
        let Some(dir) = walk.next(&mut linked) else {
            break;
        };
        dirs.push(dir);
    }
    linked.then_some(dirs)
}

/// A walk that takes turns between the subfolders of every folder instead of
/// going level by level, so a cap cuts each branch short rather than the last
/// ones to be reached. Level by level, a prefix's `drive_c/windows` (thousands
/// of folders) used up the whole cap before the walk got to `drive_c/users`,
/// where the saves are, and the save went unwatched with nothing saying so.
/// A branch that runs out hands its turns to the others.
struct FairWalk {
    path: PathBuf,
    yielded: bool,
    /// Listed on the first turn after the folder itself went out, so a folder
    /// is only read when the cap still has room below it.
    children: Option<Vec<FairWalk>>,
    turn: usize,
}

impl FairWalk {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            yielded: false,
            children: None,
            turn: 0,
        }
    }

    fn next(&mut self, linked: &mut bool) -> Option<PathBuf> {
        if !self.yielded {
            self.yielded = true;
            return Some(self.path.clone());
        }
        let path = &self.path;
        let children = self.children.get_or_insert_with(|| {
            let mut subdirs = Vec::new();
            if let Ok(entries) = std::fs::read_dir(path) {
                for entry in entries.flatten() {
                    let Ok(kind) = entry.file_type() else {
                        continue;
                    };
                    if kind.is_dir() {
                        subdirs.push(entry.path());
                    } else if kind.is_symlink() && entry.path().is_dir() {
                        *linked = true;
                    }
                }
            }
            subdirs.sort();
            subdirs.into_iter().map(FairWalk::new).collect()
        });
        while !children.is_empty() {
            let i = self.turn % children.len();
            match children[i].next(linked) {
                Some(dir) => {
                    self.turn = i + 1;
                    return Some(dir);
                }
                None => {
                    children.remove(i);
                    self.turn = i;
                }
            }
        }
        None
    }
}

/// The watcher for a save, and whether it watches each directory on its own (see
/// [`dirs_without_links`]) rather than the tree in one go.
fn build_watcher(
    path: &Path,
    shields: Vec<String>,
    fs_tx: mpsc::Sender<PathBuf>,
) -> Result<(Debouncer<notify::RecommendedWatcher>, bool)> {
    // A single-file save: the PARENT DIRECTORY is watched and filtered by name.
    // Watching the inode directly is no use with games that save the safe way, writing
    // a temporary, deleting the original and renaming the temporary over it, because
    // the file being watched stops existing and the watch dies with it. The parent
    // survives that dance. `watch_root` is still the save's path, which is what the
    // loop uses to match the event to its slot.
    let watch_root = path.to_path_buf();
    let single_file = path.is_file();
    let (watch_target, want_name) = if let Some(group) = crate::filegroup::FileGroup::of(path) {
        (group.dir, None)
    } else if single_file {
        (
            path.parent().unwrap_or(path).to_path_buf(),
            path.file_name().map(|s| s.to_os_string()),
        )
    } else {
        (path.to_path_buf(), None)
    };
    let mut debouncer = new_debouncer(
        // Internal aggregation window for notify-debouncer-mini. We use a
        // small value (2 s) here and apply our larger product debounce by
        // resetting the schedule timer on each event. That way we still see
        // bursts as a single "settled" signal upstream.
        Duration::from_secs(2),
        move |res: DebounceEventResult| {
            if let Ok(events) = res {
                // With a single file we watch its folder, so the neighbours' events
                // have to be discarded: otherwise any other save in the same folder
                // would wake this one.
                let relevant = match &want_name {
                    Some(name) => events.iter().any(|e| {
                        e.path.file_name().is_some_and(|n| {
                            if cfg!(windows) {
                                n.to_string_lossy()
                                    .eq_ignore_ascii_case(&name.to_string_lossy())
                            } else {
                                n == name.as_os_str()
                            }
                        })
                    }),
                    None => events
                        .iter()
                        .any(|e| wakes_engine(&watch_root, &e.path, &shields)),
                };
                if relevant {
                    let _ = fs_tx.try_send(watch_root.clone());
                }
            }
        },
    )?;
    if single_file {
        debouncer
            .watcher()
            .watch(&watch_target, notify::RecursiveMode::NonRecursive)?;
        return Ok((debouncer, false));
    }
    // notify follows links when it watches a tree, and the backup never does.
    // Inside a Wine or Proton prefix that is the whole disk: `dosdevices/z:` leads
    // to `/`, and the first folder there it could not read (`/var/log/private`)
    // failed the watch altogether. A tree with links to directories is watched one
    // real directory at a time, none of them reached through a link.
    if let Some(dirs) = dirs_without_links(&watch_target) {
        let watcher = debouncer.watcher();
        for dir in &dirs {
            if let Err(e) = watcher.watch(dir, notify::RecursiveMode::NonRecursive) {
                tracing::debug!(dir = %dir.display(), error = %e, "agent: folder left unwatched");
            }
        }
        return Ok((debouncer, true));
    }
    debouncer
        .watcher()
        .watch(&watch_target, notify::RecursiveMode::Recursive)?;
    Ok((debouncer, false))
}

/// Does a write at `path` touch anything a backup of `root` carries? A game
/// writing its log every two seconds used to wake the engine every two seconds
/// (issue #68: ~10k "fs event observed" lines in one session), put a countdown on
/// screen and hold off pulls, all for a file the walk then leaves out.
///
/// It answers as the walk does (`Narrowing::backs_up`): dropping something the
/// walk keeps would leave that change waiting for the hourly sweep. Anything it
/// cannot place wakes the engine.
fn wakes_engine(root: &Path, path: &Path, shields: &[String]) -> bool {
    let group = crate::filegroup::FileGroup::of(root);
    let base = group.as_ref().map_or(root, |g| g.dir.as_path());
    let Ok(rel) = path.strip_prefix(base) else {
        return true;
    };
    let rel = rel.to_string_lossy().replace('\\', "/");
    // In a shared folder a neighbour's write is not this game's, nor is the
    // folder's own event, which comes with every one of them.
    if let Some(group) = &group {
        if path.is_dir() || rel.is_empty() || !group.owns(&rel) {
            return false;
        }
    }
    if rel.is_empty() {
        return true;
    }
    if path.is_dir() {
        return !kernel::fileclass::is_log_dir(&rel);
    }
    match crate::filerules::for_folder(root).verdict(&rel) {
        Some(kept) => kept,
        None => kernel::fileclass::classify(&rel, shields).is_backed_up(),
    }
}

/// Find which save a path event belongs to. Picks the most specific (longest)
/// matching path deterministically so nested tracked folders resolve to the
/// inner save rather than depending on `HashMap` iteration order.
fn match_save_for_path(slots: &HashMap<String, SaveSlot>, path: &Path) -> Option<String> {
    let mut best: Option<(&str, usize)> = None;
    for slot in slots.values() {
        // Playtime-only slots own no folder; their sentinel path is empty,
        // which `starts_with` would treat as a prefix of *every* path.
        if slot.save.track_only {
            continue;
        }
        if slot.save.local_path == path || path.starts_with(&slot.save.local_path) {
            let depth = slot.save.local_path.as_os_str().len();
            let better = match best {
                None => true,
                Some((best_id, best_depth)) => {
                    depth > best_depth
                        || (depth == best_depth && slot.save.save_id.as_str() < best_id)
                }
            };
            if better {
                best = Some((slot.save.save_id.as_str(), depth));
            }
        }
    }
    best.map(|(id, _)| id.to_string())
}

/// Sums the byte size of every regular file under `root`, recursively. It reads
/// directory entries and file metadata only, never opening a file, so it is the cheap
/// way to learn a save's footprint for sweep staggering. Unreadable directories and
/// entries are skipped rather than erroring; a best-effort estimate is all the
/// scheduler needs.
pub fn dir_size_bytes(root: &Path) -> u64 {
    if let Some(group) = crate::filegroup::FileGroup::of(root) {
        return group
            .files()
            .iter()
            .filter_map(|(_, file)| std::fs::metadata(file).ok())
            .map(|m| m.len())
            .sum();
    }
    // A single-file save occupies whatever that file occupies.
    if root.is_file() {
        return std::fs::metadata(root).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                if let Ok(meta) = entry.metadata() {
                    total = total.saturating_add(meta.len());
                }
            }
            // symlinks ignored, mirroring walk_source.
        }
    }
    total
}

/// Upload + retry. Backoff is `2 ** attempt` seconds, capped at 5 min.
/// `max_retries == 0` means "try once and give up on failure".
///
/// Since 1.4.3 there's a pre-check: if the local folder is missing or empty
/// at upload time, we never push an empty snapshot. The user can wipe a
/// save folder for any number of reasons (uninstall, manual cleanup,
/// crashed mod) and shipping an empty backup would silently overwrite the
/// last good copy on the server with nothing. Instead:
///
/// - `auto_restore = true`  → spawn a restore task to repopulate the
///   folder from the latest server snapshot and emit `SaveAutoRestored`.
/// - `auto_restore = false` → emit `BackupSkippedEmpty` and bail. The UI
///   surfaces a toast pointing the user at the Settings toggle.
#[allow(clippy::too_many_arguments)]
async fn run_backup_with_retry(
    api: ApiClient,
    save: WatchedSave,
    prev_set_hash: Option<String>,
    // The version this device believes is the server head. Sent as the upload's
    // fast-forward base so the server rejects (409 non-fast-forward) when another
    // device advanced the save since we last synced; see the `ApiError::Conflict`
    // arm below, which reconciles and retries instead of burying their version.
    // `None` only for a save never synced from this device (no head yet) and the
    // empty/missing-folder restore path, which never uploads.
    mut base_version: Option<i64>,
    // The server's head (version plus its content's digest) for D.8.3's anti-relaunch
    // check: if what we were about to upload is already that head, the previous upload
    // landed and uploading again would only create a duplicate version.
    head: Option<ServerHead>,
    // What kind of copy this is. It only changes the label stored with the version;
    // the upload path is the same.
    origin: VersionOrigin,
    events_tx: mpsc::Sender<AgentEvent>,
    done_tx: mpsc::Sender<BackupDone>,
    cmd_tx: mpsc::Sender<AgentCommand>,
    max_retries: u32,
    auto_restore: bool,
    conflict_root: Option<PathBuf>,
    conflict_retention_days: u32,
) {
    if is_path_empty_or_missing(&save.local_path) {
        tracing::info!(
            save_id = %save.save_id,
            path = %save.local_path.display(),
            auto_restore,
            "agent: backup skipped, local folder is empty or missing"
        );
        // A no-op: it clears has_pending (through the shell's bookkeeping) so a
        // future fs event is not blocked. The restore is NO LONGER launched from
        // here; with the folder empty the reducer will emit `Restore` on the next
        // tick (the `local_empty` branch), with no duplicated execution paths. The
        // "backup skipped: empty folder" toast only when restore is disabled
        // (otherwise the reducer fills it).
        let _ = done_tx
            .send(BackupDone {
                save_id: save.save_id.clone(),
                new_set_hash: None,
                committed: false,
                version_num: None,
                landed: false,
            })
            .await;
        if !auto_restore {
            let _ = events_tx
                .send(AgentEvent::BackupSkippedEmpty {
                    save_id: save.save_id.clone(),
                    game_slug: save.game_slug.clone(),
                    likely_wrong_path: save.known_version.is_none(),
                })
                .await;
        }
        return;
    }
    let mut attempt = 0u32;
    // Bandwidth-limit (429) waits are tracked separately from real-failure
    // retries: a throttle isn't a failure, so it shouldn't eat the small
    // exponential-backoff budget meant for flaky network. We honour the
    // server's `retry_after_secs` and cap how many times we'll sit out a
    // window so a user genuinely parked over quota eventually surfaces.
    let mut throttle_waits = 0u32;
    const MAX_THROTTLE_WAITS: u32 = 5;
    // Fast-forward conflicts (409) are reconciled-then-retried, not backed off.
    // Cap the reconcile loop so a head that keeps advancing under us (a very
    // chatty sibling device) can't spin forever: after this many we surface
    // the conflict as a failure and let the next scheduled backup try fresh.
    let mut conflict_reconciles = 0u32;
    const MAX_CONFLICT_RECONCILES: u32 = 3;
    loop {
        let outcome = upload_directory_checked(
            &api,
            &save.save_id,
            &save.game_slug,
            &save.label,
            &save.local_path,
            prev_set_hash.as_deref(),
            // Fast-forward base: the version this device last synced. The server
            // rejects with 409 (non-fast-forward) if the head moved past it,
            // which the `ApiError::Conflict` arm below catches to reconcile +
            // retry instead of clobbering the newer remote version.
            base_version,
            head.as_ref(),
            origin,
            // Two tries at the whole save first: most files that move come to
            // rest within seconds. After that the rest doesn't wait for one.
            if attempt >= 2 {
                crate::backup::BusyFiles::LeaveOut
            } else {
                crate::backup::BusyFiles::Refuse
            },
            |_, _| {},
            // Emit "uploading…" only once the signature checks have decided a
            // real upload is happening; a Skipped or Unchanged settle stays
            // quiet in the feed (BUG 2). Only on the first attempt: retries
            // re-firing it filled the feed with uploading/failed pairs.
            || {
                if attempt == 0 {
                    let _ = events_tx.try_send(AgentEvent::BackupStarted {
                        save_id: save.save_id.clone(),
                        game_slug: save.game_slug.clone(),
                        label: save.label.clone(),
                    });
                }
            },
        )
        .await;

        match outcome {
            Ok(BackupResult::Skipped) => {
                // The save's cheap set signature is unchanged since the last
                // upload: the watcher fired on a settle that didn't actually
                // write anything. Skip the no-op snapshot, clear has_pending.
                tracing::info!(
                    save_id = %save.save_id,
                    "agent: backup skipped, no content change since last upload"
                );
                let _ = events_tx.try_send(AgentEvent::BackupUnchanged {
                    save_id: save.save_id.clone(),
                });
                let _ = done_tx
                    .send(BackupDone {
                        save_id: save.save_id.clone(),
                        new_set_hash: None,
                        committed: false,
                        version_num: None,
                        landed: false,
                    })
                    .await;
                return;
            }
            Ok(BackupResult::Unchanged { signature }) => {
                // The cheap signature drifted (mtime bump) but the bytes are
                // identical to the last upload. No snapshot, but cache the
                // refreshed composite so the next check hits the fast path
                // instead of re-reading every file.
                tracing::info!(
                    save_id = %save.save_id,
                    "agent: backup skipped, bytes unchanged despite mtime drift"
                );
                let _ = events_tx.try_send(AgentEvent::BackupUnchanged {
                    save_id: save.save_id.clone(),
                });
                let _ = done_tx
                    .send(BackupDone {
                        save_id: save.save_id.clone(),
                        new_set_hash: Some(signature),
                        committed: false,
                        version_num: None,
                        landed: false,
                    })
                    .await;
                return;
            }
            // The content was already on the server (ADR 0021 D.8.3): the upload a
            // daemon restart left half done had landed after all. Nothing is
            // uploaded; only the version that already holds it is adopted.
            //
            // A `BackupSuccess` is emitted, with `already_landed`, rather than an
            // event of its own, because to the user the fact IS "it is saved in
            // version N", and because it is what makes the service persist
            // `last_version_num` and `set_hash` into `state.json`. Without that row,
            // the next start would see the cloud ahead and download its own content.
            Ok(BackupResult::AlreadyLanded {
                version_num,
                signature,
            }) => {
                tracing::info!(
                    save_id = %save.save_id,
                    version_num,
                    "agent: nothing to upload, this content is already the server's head"
                );
                let _ = events_tx
                    .send(AgentEvent::BackupSuccess {
                        save_id: save.save_id.clone(),
                        version_num,
                        // Zero bytes because zero bytes travelled: the size the UI
                        // shows is the upload's, and there was none here.
                        total_bytes: 0,
                        set_hash: Some(signature.clone()),
                        already_landed: true,
                        deliberate: origin.is_deliberate(),
                    })
                    .await;
                let _ = done_tx
                    .send(BackupDone {
                        save_id: save.save_id.clone(),
                        new_set_hash: Some(signature),
                        // NOT a commit: nothing reached the server on this pass, and
                        // moving the min-interval anchor with a no-op is the R.E.P.O.
                        // regression (D.8.2). The version is adopted, though.
                        committed: false,
                        version_num: Some(version_num),
                        landed: true,
                    })
                    .await;
                return;
            }
            Ok(BackupResult::Uploaded {
                outcome: o,
                signature,
            }) => {
                let _ = events_tx
                    .send(AgentEvent::BackupSuccess {
                        save_id: save.save_id.clone(),
                        version_num: o.snapshot.version_num,
                        total_bytes: o.total_bytes,
                        set_hash: Some(signature.clone()),
                        already_landed: false,
                        deliberate: origin.is_deliberate(),
                    })
                    .await;
                // Partial upload: the save was over the plan's per-save cap so
                // only the newest files went up. Fire a second event *after*
                // success so the UI's amber "plan too small" state wins over the
                // green "ok": the backup worked, but the user must know Free
                // isn't enough for this save.
                if let Some(t) = &o.trimmed {
                    let _ = events_tx
                        .send(AgentEvent::BackupTrimmed {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            label: save.label.clone(),
                            kept_files: t.kept_files as u64,
                            omitted_files: t.omitted_files as u64,
                            omitted_bytes: t.omitted_bytes,
                            plan: t.plan.clone(),
                            limit_bytes: t.limit_bytes,
                        })
                        .await;
                }
                // Partial for another reason: there were files whose bytes would not
                // be read and the upload carried on without them. It is counted like
                // the plan trim, after the success so amber beats green, because the
                // deal is the same: the copy is useful, but what is not inside it
                // cannot be hidden from the user.
                if let Some(first) = o.unreadable.first() {
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        count = o.unreadable.len(),
                        kept_files = o.file_count,
                        path = %first.relative_path,
                        error = %first.error,
                        "agent: snapshot uploaded without files it couldn't read"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupFilesUnreadable {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            label: save.label.clone(),
                            count: o.unreadable.len() as u64,
                            kept_files: o.file_count as u64,
                            sample_path: first.relative_path.clone(),
                            sample_error: first.error.clone(),
                            uploaded: true,
                        })
                        .await;
                }
                // Tell the agent loop to clear `in_flight` and `has_pending`
                // and cache the new signature. Always await so a full channel
                // never drops completion and leaves `in_flight` wedged.
                let _ = done_tx
                    .send(BackupDone {
                        save_id: save.save_id.clone(),
                        new_set_hash: Some(signature),
                        committed: true,
                        version_num: Some(o.snapshot.version_num),
                        landed: false,
                    })
                    .await;
                return;
            }
            Err(e) => {
                // Fast-forward conflict (409 non_fast_forward): another device
                // advanced this save past our `base_version`. Re-pushing our
                // stale content with a backoff is exactly how a behind device
                // used to bury a sibling's version. Instead reconcile: pull the
                // remote head with the conflict-aware merge (local-newer files
                // survive, remote-newer overwrite with a backup) and then retry the
                // upload fast-forwarding from the new head. So on a newer remote
                // head, restore wins; only genuinely-newer-or-additional local
                // content goes up afterwards (a purely-stale device matches head
                // and settles). Bounded by MAX_CONFLICT_RECONCILES.
                // Only a *non-fast-forward* 409 means "you're behind, reconcile
                // first", which is the single 409 the upload path emits today
                // (`init_upload`/`cas_init`), and the server tags it in the body
                // (`code: "non_fast_forward"`). A tagged body arrives typed and
                // carries the head we have to reconcile against; the message
                // fallback is for a server too old to send the code, which
                // leaves us knowing only *that* we diverged.
                let nff = e.chain().find_map(|c| {
                    match c.downcast_ref::<crate::api::ApiError>() {
                        Some(crate::api::ApiError::NonFastForward(d)) => Some(Some(d)),
                        // Untagged: still a divergence, just a mute one.
                        Some(crate::api::ApiError::Conflict(m))
                            if m.contains("non-fast-forward") =>
                        {
                            Some(None)
                        }
                        _ => None,
                    }
                });
                if let Some(detail) = nff {
                    if conflict_reconciles >= MAX_CONFLICT_RECONCILES {
                        let chain = format!("{e:#}");
                        tracing::warn!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            conflict_reconciles,
                            error = %chain,
                            "agent: backup conflict, remote head kept moving; giving up after reconcile retries"
                        );
                        let _ = events_tx
                            .send(AgentEvent::BackupFailed {
                                save_id: save.save_id.clone(),
                                game_slug: save.game_slug.clone(),
                                error: chain,
                                will_retry: false,
                            })
                            .await;
                        let _ = cmd_tx
                            .send(AgentCommand::RetryBackupAfterFailure(save.save_id.clone()))
                            .await;
                        return;
                    }
                    conflict_reconciles += 1;
                    // The head the server named, when it named one. It is the
                    // whole point of reading the 409's body: without it the only
                    // way to learn where the line went is to ask a second
                    // endpoint, and when that second answer disagreed (a row we
                    // couldn't resolve, a head that raced) the conflict got
                    // parked with the number sitting unread in the rejection.
                    let server_head = detail.and_then(|d| d.head());
                    tracing::info!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        base_version = ?base_version,
                        server_head = ?server_head,
                        cloud_save_id = ?detail.and_then(|d| d.canonical_id_for(&save.save_id)),
                        conflict_reconciles,
                        "agent: backup rejected (non-fast-forward), reconciling remote head before retry"
                    );
                    let retention =
                        Duration::from_secs(u64::from(conflict_retention_days) * 86_400);
                    // Pass our stale `base_version` as known_version (so the
                    // version-gate won't trip, since remote is strictly ahead) and
                    // `None` cached_latest / shared_manifest so we fetch the
                    // authoritative head rather than trust a cache that may
                    // itself be stale.
                    match run_auto_restore(
                        &api,
                        &save,
                        conflict_root.as_deref(),
                        retention,
                        base_version,
                        // The server turned a backup down: local has something
                        // the cloud lacks, and its copies are kept.
                        None,
                        None,
                        None,
                    )
                    .await
                    {
                        Ok(AutoRestorePull::Merged(outcome)) => {
                            let touched = outcome.files_written;
                            if touched > 0 {
                                let _ = events_tx
                                    .send(AgentEvent::SaveAutoRestored {
                                        save_id: save.save_id.clone(),
                                        game_slug: save.game_slug.clone(),
                                        version_num: outcome.version_num,
                                        files_extracted: touched,
                                        bytes_extracted: outcome.bytes_extracted,
                                        set_hash: (!outcome.local_diverged)
                                            .then(|| outcome.disk_set_hash.clone())
                                            .flatten(),
                                    })
                                    .await;
                                if outcome.conflicts_backed_up > 0 {
                                    if let Some(dir) = outcome.conflict_dir.clone() {
                                        let _ = events_tx
                                            .send(AgentEvent::SaveConflictsBackedUp {
                                                save_id: save.save_id.clone(),
                                                game_slug: save.game_slug.clone(),
                                                count: outcome.conflicts_backed_up,
                                                conflict_dir: dir,
                                            })
                                            .await;
                                    }
                                }
                                // The merge wrote into the live folder, so re-arm
                                // the watcher so the slot tracks the new state.
                                let _ = cmd_tx
                                    .send(AgentCommand::RearmWatcher(save.save_id.clone()))
                                    .await;
                            }
                            if !outcome.local_diverged {
                                // The merged tree equals the head we just pulled:
                                // re-uploading would only mint head+1 with identical
                                // bytes (and fan a no-op realtime push out to every
                                // other device). Settle instead. In the inverted model
                                // we signal ONE termination: a non-committed
                                // `BackupDone` that CARRIES the settled version
                                // (`version_num`) and the post-merge signature. The
                                // shell (the `done_rx` branch) treats it like the
                                // 409-settle: it advances `known_version`, adopts the
                                // fingerprint, stamps `last_restore_at` (the merge
                                // wrote like a restore) and clears has_pending,
                                // without crossing a restore `OpResult` with a backup
                                // `in_flight`.
                                tracing::info!(
                                    save_id = %save.save_id,
                                    game_slug = %save.game_slug,
                                    version_num = outcome.version_num,
                                    "agent: backup conflict reconciled to head with no local divergence, settled without re-upload"
                                );
                                // No `BackupSuccess` follows the `BackupStarted` this
                                // attempt sent, so the "uploading" pill is closed here,
                                // and the version is kept when the merge wrote nothing
                                // (`SaveAutoRestored` above keeps it otherwise).
                                if touched == 0 {
                                    let _ = events_tx
                                        .send(AgentEvent::SaveSynced {
                                            save_id: save.save_id.clone(),
                                            game_slug: save.game_slug.clone(),
                                            version_num: outcome.version_num,
                                            set_hash: outcome.disk_set_hash.clone(),
                                        })
                                        .await;
                                }
                                let _ = events_tx
                                    .send(AgentEvent::BackupUnchanged {
                                        save_id: save.save_id.clone(),
                                    })
                                    .await;
                                let _ = done_tx
                                    .send(BackupDone {
                                        save_id: save.save_id.clone(),
                                        new_set_hash: outcome.disk_set_hash.clone(),
                                        committed: false,
                                        version_num: Some(outcome.version_num),
                                        landed: false,
                                    })
                                    .await;
                                return;
                            }
                            // Local content survived the merge that head lacks, so
                            // fast-forward from the head we just reconciled to and
                            // retry so genuinely new local data goes up.
                            // `known_version` will advance in the commit's final
                            // `BackupDone`; no intermediate `AutoRestoreFinished` is
                            // needed (the gate arms on completion). `last_set_hash` is
                            // left stale so the retry sees the divergence and
                            // uploads.
                            base_version = Some(outcome.version_num);
                            continue;
                        }
                        // The reconcile pulled nothing because this folder
                        // already holds the server's head. That is not a dead
                        // end: it is the one case where fast-forwarding is
                        // provably safe: our tree contains everything the head
                        // has, so pushing head+1 buries nobody, and the version
                        // we descend from stays in history either way.
                        //
                        // It needs the server's own number to do it. Asking the
                        // manifest a second time is what used to fail here: on a
                        // save whose local id isn't the cloud's, the lookup
                        // missed and this arm read it as "nothing to pull" and
                        // parked a conflict that could never clear itself.
                        // Both answers have to name the same version. They come
                        // from two reads of the server a moment apart, and a
                        // manifest that lags (or leads) the rejection describes a
                        // head this folder was never checked against, so rebasing
                        // onto that is how you push over content you never saw.
                        Ok(AutoRestorePull::AlreadyAtHead { version_num })
                            if server_head == Some(version_num) =>
                        {
                            tracing::info!(
                                save_id = %save.save_id,
                                game_slug = %save.game_slug,
                                head = version_num,
                                "agent: backup conflict: the local tree already holds head; fast-forwarding the base and retrying"
                            );
                            base_version = Some(version_num);
                            continue;
                        }
                        // The server named head 0: the save it is holding for
                        // us has no versions at all. Nobody advanced past us;
                        // the history our cursor descends from is gone (the row
                        // was deleted while this folder kept its number, e.g. a
                        // game un-archived and dropped). Descending from 0 buries
                        // nothing, because there is nothing there, and it is the
                        // only base the server will accept from here: our own
                        // number can never come back down on its own, so without
                        // this the save retries into its conflict budget and
                        // parks forever. Servers old enough not to send a head
                        // fall through to the arm below.
                        Ok(AutoRestorePull::AlreadyAtHead { .. })
                        | Ok(AutoRestorePull::NothingRemote)
                            if server_head == Some(0) =>
                        {
                            tracing::warn!(
                                save_id = %save.save_id,
                                game_slug = %save.game_slug,
                                base_version = ?base_version,
                                "agent: backup conflict: the server has no history for this save; restarting from version 1"
                            );
                            base_version = Some(0);
                            continue;
                        }
                        Ok(AutoRestorePull::AlreadyAtHead { .. })
                        | Ok(AutoRestorePull::NothingRemote) => {
                            // 409 said we're behind, yet the reconcile found
                            // nothing newer to pull and the server didn't name a
                            // head we can rebase onto (an old server, a purged
                            // remote, a row we can't resolve). We can't pick a
                            // safe new base, so surface the conflict rather than
                            // risk pushing over content we never saw.
                            let chain = format!("{e:#}");
                            tracing::warn!(
                                save_id = %save.save_id,
                                error = %chain,
                                "agent: backup conflict but reconcile found nothing to pull; surfacing"
                            );
                            let _ = events_tx
                                .send(AgentEvent::BackupFailed {
                                    save_id: save.save_id.clone(),
                                    game_slug: save.game_slug.clone(),
                                    error: chain.clone(),
                                    will_retry: false,
                                })
                                .await;
                            // Hand the retry back to the loop: it clears `in_flight`
                            // and restores `next_backup_at` (keeping has_pending,
                            // since the local changes never reached a version).
                            // Without this the op would stay "in flight" forever.
                            //
                            // Down its own lane rather than an ordinary failure's:
                            // this is not a fault time cures, so the reducer escalates
                            // it and eventually stops. The `RetryBackupAfterFailure`
                            // that used to be here restored the attempt every ten
                            // minutes with no counter at all, right under a comment
                            // that said it was avoiding the loop.
                            let _ = cmd_tx
                                .send(AgentCommand::ParkBackupConflict {
                                    id: save.save_id.clone(),
                                    error: chain,
                                })
                                .await;
                            return;
                        }
                        Err(re) => {
                            if let Some(moved) = follow_the_copies(&save, &re).await {
                                // Closes the "uploading" pill this attempt opened.
                                let _ = events_tx
                                    .send(AgentEvent::BackupUnchanged {
                                        save_id: save.save_id.clone(),
                                    })
                                    .await;
                                let _ = cmd_tx.send(AgentCommand::AddSave(moved)).await;
                                return;
                            }
                            let chain = format!("{re:#}");
                            let why = merge_failure(&re);
                            tracing::warn!(
                                save_id = %save.save_id,
                                error = %chain,
                                ?why,
                                "agent: backup conflict; reconcile failed, surfacing"
                            );
                            let id = save.save_id.clone();
                            let (event, next) = match why {
                                MergeFailure::Throttled { retry_after_secs } => (
                                    AgentEvent::BackupThrottled {
                                        save_id: id.clone(),
                                        game_slug: save.game_slug.clone(),
                                        label: save.label.clone(),
                                        retry_after_secs,
                                    },
                                    AgentCommand::ParkBackupThrottled {
                                        id,
                                        retry_after_secs,
                                    },
                                ),
                                MergeFailure::Connection => (
                                    AgentEvent::BackupFailed {
                                        save_id: id.clone(),
                                        game_slug: save.game_slug.clone(),
                                        error: chain,
                                        will_retry: true,
                                    },
                                    AgentCommand::RetryBackupAfterFailure(id),
                                ),
                                MergeFailure::Stuck => (
                                    AgentEvent::BackupFailed {
                                        save_id: id.clone(),
                                        game_slug: save.game_slug.clone(),
                                        error: chain.clone(),
                                        will_retry: false,
                                    },
                                    AgentCommand::ParkBackupConflict { id, error: chain },
                                ),
                            };
                            let _ = events_tx.send(event).await;
                            let _ = cmd_tx.send(next).await;
                            return;
                        }
                    }
                }
                // An impossible root (a whole profile, a complete Proton prefix): not
                // a transient failure, and retrying does not fix it, so it settles
                // without marking red or re-arming the backoff. It is shouted with the
                // path and the reason in front, which is the only thing that lets the
                // user understand why their game is not uploading: the structural
                // guard already existed but only ran on adding, and a row poisoned
                // before that never went through it again. Reported aug-2026 (a Steam
                // Deck uploading the `pfx`).
                let unsafe_src = e
                    .chain()
                    .find_map(|c| c.downcast_ref::<crate::backup::UnsafeSource>())
                    .map(|src| (src.path.clone(), src.reason.clone()));
                if let Some((path, reason)) = unsafe_src {
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        path = %path.display(),
                        reason = %reason,
                        "agent: refusing to back up this save, the tracked folder can't be a \
                         game's save folder; re-point it at the folder inside"
                    );
                    crate::telemetry::rejected_root(&save.game_slug, &path, &reason);
                    let _ = done_tx
                        .send(BackupDone {
                            save_id: save.save_id.clone(),
                            new_set_hash: None,
                            committed: false,
                            version_num: None,
                            landed: false,
                        })
                        .await;
                    return;
                }
                // Empty source (no regular files to upload): not a failure.
                // Pushing an empty snapshot would clobber the last good server
                // copy, so we skip exactly like the up-front empty-folder guard.
                // Reached when the folder holds only subdirs / no files (e.g. an
                // empty `Repo/saves`). Clear has_pending so a later write isn't
                // blocked, and settle without a red failure row.
                if e.chain().any(|c| c.is::<crate::backup::EmptySource>()) {
                    // It has never uploaded anything AND it is empty: almost always a
                    // wrongly detected path (the native folder tracked while the game
                    // runs under Proton, the container instead of its `remote/`, a
                    // phase-4 guess). It is said loudly, with the path in front, rather
                    // than left in an INFO nobody reads. If it had uploaded before,
                    // becoming empty is a legitimate state change and the user is not
                    // bothered.
                    let likely_wrong_path = save.known_version.is_none();
                    let waiting = crate::learned::folder_for(&save.local_path).is_some();
                    if waiting {
                        // Learn mode with nothing learned yet and nothing the
                        // catalogue names: the folder is right, the game has
                        // just not been seen playing.
                        tracing::info!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            "agent: backup waits; nothing in this folder is known to be a save until the game is seen playing"
                        );
                    } else if likely_wrong_path {
                        tracing::warn!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            path = %save.local_path.display(),
                            "agent: nothing to back up and this save has never had a snapshot: \
                             the tracked folder is probably not where the game saves"
                        );
                        // The warning above is for the human opening their machine's
                        // log; this one is the one that can be counted.
                        crate::telemetry::no_snapshots(&save.game_slug, &save.local_path);
                    } else {
                        tracing::info!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            "agent: backup skipped, the source has no files to upload"
                        );
                    }
                    let _ = done_tx
                        .send(BackupDone {
                            save_id: save.save_id.clone(),
                            new_set_hash: None,
                            committed: false,
                            version_num: None,
                            landed: false,
                        })
                        .await;
                    let _ = events_tx
                        .send(AgentEvent::BackupSkippedEmpty {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            likely_wrong_path,
                        })
                        .await;
                    return;
                }
                // Not one file in the folder would be read, so there is no snapshot to
                // upload: an empty version would delete the last good copy in the
                // cloud. `BackupDone` is NOT sent (the local changes are still
                // unversioned and clearing `has_pending` would let a restore walk over
                // them) and it re-arms on the long backoff, which is exactly what is
                // needed: the known trigger, a stalled on-demand file provider, heals
                // itself as soon as the provider starts, and then the next pass
                // uploads. What no longer happens is it doing so in silence: the event
                // leaves a persistent warning on the game's card. It is copied out of
                // the chain before awaiting anything: an `anyhow::Chain` is not `Send`
                // and this future goes to `tokio::spawn`.
                let unreadable_src = e
                    .chain()
                    .find_map(|c| c.downcast_ref::<crate::backup::UnreadableSource>())
                    .map(|src| (src.path.clone(), src.count, src.first.clone()));
                if let Some((path, count, first)) = unreadable_src {
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        path = %path.display(),
                        count,
                        error = %first,
                        "agent: nothing backed up, not one file in the save folder could be read"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupFilesUnreadable {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            label: save.label.clone(),
                            count: count as u64,
                            kept_files: 0,
                            sample_path: path.display().to_string(),
                            sample_error: first,
                            uploaded: false,
                        })
                        .await;
                    let _ = cmd_tx
                        .send(AgentCommand::RetryBackupAfterFailure(save.save_id.clone()))
                        .await;
                    return;
                }
                // Archived game (403 `save_archived`): the user parked this save
                // in the server-side "caja negra". Re-uploading would revive its
                // frozen blobs and undo the quota it freed, so never retry:
                // settle quietly (clear has_pending, no red failure row). The local
                // save stays put; the desktop learns the archived state from
                // `/v1/cloud/storage/games` and surfaces it there.
                let is_archived = e.chain().any(|c| {
                    matches!(
                        c.downcast_ref::<crate::api::ApiError>(),
                        Some(crate::api::ApiError::Archived)
                    )
                });
                if is_archived {
                    tracing::info!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        "agent: backup skipped, the game is archived on the server"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupUnchanged {
                            save_id: save.save_id.clone(),
                        })
                        .await;
                    let _ = done_tx
                        .send(BackupDone {
                            save_id: save.save_id.clone(),
                            new_set_hash: None,
                            committed: false,
                            version_num: None,
                            landed: false,
                        })
                        .await;
                    return;
                }
                // A 404 on upload: the server does not know this `save_id`. Retrying
                // will not resurrect it (`library::reconcile_with_server` repairs it
                // when the engine starts, repointing the row at the id the server has
                // now) so it settles like the other terminals. Without this cut-off, a
                // rebuilt database leaves the engine retrying every 600 s forever:
                // 1,353 failed uploads in three days in the aug-2026 case.
                let gone = e.chain().any(|c| {
                    matches!(
                        c.downcast_ref::<crate::api::ApiError>(),
                        Some(crate::api::ApiError::NotFound)
                    )
                });
                if gone {
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        "agent: backup abandoned, the server doesn't know this save; it'll be re-linked on the next engine start"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupUnchanged {
                            save_id: save.save_id.clone(),
                        })
                        .await;
                    let _ = done_tx
                        .send(BackupDone {
                            save_id: save.save_id.clone(),
                            new_set_hash: None,
                            committed: false,
                            version_num: None,
                            landed: false,
                        })
                        .await;
                    return;
                }
                // Per-save size cap (413 `save_too_large`): the upload can never
                // succeed as-is, so retrying just burns the budget and spams the feed.
                // Emit a dedicated, actionable event and settle (clearing has_pending)
                // so it does not re-fire until the folder actually changes: no red
                // failure, no retry loop.
                let too_large = e
                    .chain()
                    .find_map(|c| c.downcast_ref::<crate::api::ApiError>())
                    .and_then(|api_err| match api_err {
                        crate::api::ApiError::TooLarge(d) => Some(d.clone()),
                        _ => None,
                    });
                if let Some(detail) = too_large {
                    // A 413 can come from three places and each is fixed somewhere
                    // else: the plan's cap on Cloud, a self-hosted server's
                    // `max_snapshot_size_mb`, or a proxy in front that is not even
                    // Hoard. `kind()` decides and `human()` words it; claiming "plan
                    // cap" with nothing behind it is what sent a self-hoster looking
                    // in the wrong place (aug-2026).
                    let kind = detail.kind();
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        kind = ?kind,
                        plan = %detail.plan,
                        limit_bytes = detail.limit_bytes,
                        actual_bytes = detail.actual_bytes,
                        received_bytes = detail.received_bytes,
                        detail = %detail.human(),
                        "agent: backup rejected, the upload was refused as too large"
                    );
                    let _ = done_tx
                        .send(BackupDone {
                            save_id: save.save_id.clone(),
                            new_set_hash: None,
                            committed: false,
                            version_num: None,
                            landed: false,
                        })
                        .await;
                    let _ = events_tx
                        .send(AgentEvent::BackupTooLarge {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            label: save.label.clone(),
                            kind,
                            plan: detail.plan.clone(),
                            limit_bytes: detail.limit_bytes,
                            actual_bytes: detail.actual_bytes,
                            received_bytes: detail.received_bytes,
                        })
                        .await;
                    return;
                }
                // Account out of storage (402 `quota_exceeded`): nothing about
                // this save is wrong and nothing will change by retrying: the
                // next attempt, and every other save's, hits the same wall until
                // a human frees space or upgrades. Park it for an hour and say
                // so once, account-wide. Deliberately **no** `BackupDone`: the
                // bytes are still only on disk, so `has_pending` must survive
                // (same contract as the exhausted-retries path below).
                let quota = e
                    .chain()
                    .find_map(|c| c.downcast_ref::<crate::api::ApiError>())
                    .and_then(|api_err| match api_err {
                        crate::api::ApiError::QuotaExceeded(d) => Some(d.clone()),
                        _ => None,
                    });
                if let Some(detail) = quota {
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        plan = %detail.plan,
                        used_bytes = detail.used_bytes,
                        limit_bytes = detail.limit_bytes,
                        over_bytes = detail.over_bytes(),
                        "agent: backup parked, the cloud account is out of storage"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupQuotaFull {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            label: save.label.clone(),
                            plan: detail.plan.clone(),
                            used_bytes: detail.used_bytes,
                            limit_bytes: detail.limit_bytes,
                        })
                        .await;
                    let _ = cmd_tx
                        .send(AgentCommand::ParkBackupQuotaFull(save.save_id.clone()))
                        .await;
                    return;
                }
                // Bandwidth throttle (429): wait the server's exact
                // window-slide time and retry without consuming the
                // network-flake budget. Kept out of the failure feed path,
                // we emit an amber "en espera" entry instead.
                //
                // Only the blob PUTs get retried in place (`backup::put_blob_paced`);
                // a 429 that reaches here came from a single request, the init or
                // the commit, so waiting and re-running the whole backup is right
                // for either kind. The kind still travels because the log line has
                // to say which one it was: "bandwidth limit" on what was really the
                // server asking this machine to slow down is what sent a whole
                // investigation looking at plan quotas.
                let throttle = e
                    .chain()
                    .find_map(|c| c.downcast_ref::<crate::api::ApiError>())
                    .and_then(|api_err| match api_err {
                        crate::api::ApiError::RateLimited {
                            kind,
                            retry_after_seconds,
                            body,
                        } => Some((*kind, *retry_after_seconds, body.clone())),
                        _ => None,
                    });
                if let Some((kind, retry_after, body)) = throttle {
                    // A budget 429 is the server saying this operation does not
                    // fit right now: the bandwidth window, the storage quota,
                    // or the loop brake. Sitting on it inside the backup task is
                    // the wrong shape twice over: it holds the task open for
                    // whatever the server asked (an hour, for a full account),
                    // and the cap that stopped it doing so silently shortened
                    // the wait to five minutes, which is how one account
                    // collected ~170 refusals an hour for four days against a
                    // brake that had already told it to come back in one.
                    //
                    // So we don't wait here at all: give up on the attempt and
                    // hand the server's own deadline to the reducer, which
                    // parks the slot and keeps `has_pending` (the bytes are
                    // still only on disk). Same contract as the 402 path.
                    if kind == crate::api::RateLimitKind::Budget {
                        // A full account gets the plain 402 for its first few
                        // refusals and this paced 429 afterwards, and the two
                        // mean the same thing to whoever has to act on it. Say
                        // the same thing, then: the quota event is what puts
                        // "free up space / go Pro" in front of them, and
                        // answering the brake with a wordless wait meant the
                        // one moment worth explaining went quiet exactly when
                        // it started repeating.
                        let quota = crate::api::paced_quota_detail(&body);
                        tracing::info!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            retry_after,
                            full = quota.is_some(),
                            "agent: backup parked, the server asked for a wait before trying again"
                        );
                        let event = match &quota {
                            Some(detail) => AgentEvent::BackupQuotaFull {
                                save_id: save.save_id.clone(),
                                game_slug: save.game_slug.clone(),
                                label: save.label.clone(),
                                plan: detail.plan.clone(),
                                used_bytes: detail.used_bytes,
                                limit_bytes: detail.limit_bytes,
                            },
                            None => AgentEvent::BackupThrottled {
                                save_id: save.save_id.clone(),
                                game_slug: save.game_slug.clone(),
                                label: save.label.clone(),
                                retry_after_secs: retry_after,
                            },
                        };
                        let _ = events_tx.send(event).await;
                        let _ = cmd_tx
                            .send(AgentCommand::ParkBackupThrottled {
                                id: save.save_id.clone(),
                                retry_after_secs: retry_after,
                            })
                            .await;
                        return;
                    }
                    if throttle_waits < MAX_THROTTLE_WAITS {
                        // Pacing only, now: *this request* arrived too fast and
                        // the wait is milliseconds to seconds. The cap stays
                        // because that number comes from a per-IP limiter or a
                        // proxy in front rather than from one of our handlers;
                        // +2s jitter avoids a thundering herd of saves all
                        // retrying on the same tick.
                        let wait = (u64::from(retry_after)).clamp(1, 300) + 2;
                        tracing::info!(
                            save_id = %save.save_id,
                            game_slug = %save.game_slug,
                            throttle_waits,
                            retry_after,
                            wait,
                            %kind,
                            "agent: backup throttled (429), waiting to retry"
                        );
                        let _ = events_tx
                            .send(AgentEvent::BackupThrottled {
                                save_id: save.save_id.clone(),
                                game_slug: save.game_slug.clone(),
                                label: save.label.clone(),
                                retry_after_secs: retry_after,
                            })
                            .await;
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                        throttle_waits += 1;
                        continue;
                    }
                    // Exhausted our patience for the window, so fall through and
                    // surface it as a normal failure below.
                }
                // The storage endpoint never answered. Not a flake: the
                // connection didn't open, and it won't open on the next attempt
                // either: the retry budget just spends six connect timeouts
                // (~21 s each on Windows) before parking, then re-arms and
                // spends them again. One user's ISP stopped routing to the two
                // anycast addresses R2's S3 endpoint resolves to, and every
                // round burned four minutes to learn the same thing.
                //
                // So park on the first one, with the same no-`BackupDone`
                // contract as the exhausted-retries path below: the bytes are
                // still only on disk, `has_pending` has to survive, and the long
                // backoff is the recovery that doesn't need a new fs event.
                let unreachable =
                    e.chain()
                        .find_map(|c| match c.downcast_ref::<crate::api::ApiError>() {
                            Some(crate::api::ApiError::StorageUnreachable { host, .. }) => {
                                Some(host.clone())
                            }
                            _ => None,
                        });
                if let Some(host) = unreachable {
                    let chain = format!("{e:#}");
                    tracing::warn!(
                        save_id = %save.save_id,
                        game_slug = %save.game_slug,
                        %host,
                        error = %chain,
                        "agent: backup parked, the storage endpoint can't be reached from this machine"
                    );
                    let _ = events_tx
                        .send(AgentEvent::BackupFailed {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            error: chain,
                            will_retry: true,
                        })
                        .await;
                    let _ = cmd_tx
                        .send(AgentCommand::RetryBackupAfterFailure(save.save_id.clone()))
                        .await;
                    return;
                }
                let will_retry = attempt < max_retries;
                // `{:#}` renders the whole anyhow context chain; `.to_string()`
                // alone collapses it to the outermost label ("cloud cas init"),
                // which is what made this failure undiagnosable from the feed.
                let chain = format!("{e:#}");
                let backoff_secs = (1u64 << attempt.min(8)).min(300);
                tracing::warn!(
                    save_id = %save.save_id,
                    game_slug = %save.game_slug,
                    attempt,
                    max_retries,
                    will_retry,
                    backoff_secs = if will_retry { backoff_secs } else { 0 },
                    error = %chain,
                    "agent: backup attempt failed"
                );
                // A feed-visible failure only when the retries are exhausted;
                // intermediate attempts stay in the log, or one flaky burst paints the
                // feed with a dozen failure rows.
                if !will_retry {
                    let still_writing = e.chain().any(|c| c.is::<crate::backup::FileChanged>());
                    let _ = events_tx
                        .send(AgentEvent::BackupFailed {
                            save_id: save.save_id.clone(),
                            game_slug: save.game_slug.clone(),
                            error: chain,
                            will_retry: still_writing,
                        })
                        .await;
                    // Out of retries, but the slot must not be left wedged. We
                    // deliberately send no `BackupDone`: the local changes never
                    // made it to a version, so `has_pending` has to stay set or
                    // a later restore would overwrite them. That also means the
                    // slot is now vetoed from every pull *and* has nothing left
                    // that would re-fire the upload: until this returned, only
                    // a fresh fs event could break the deadlock, so a save whose
                    // game was already closed just sat there. Hand the retry
                    // back to the agent loop instead.
                    let id = save.save_id.clone();
                    let _ = cmd_tx
                        .send(if still_writing {
                            AgentCommand::RetryBackupWhenQuiet(id)
                        } else {
                            AgentCommand::RetryBackupAfterFailure(id)
                        })
                        .await;
                    return;
                }
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                attempt += 1;
            }
        }
    }
}

// `accept_correlation_signals` (the phantom-hours filter) lives in the leaf kernel,
// at `hoard_core::kernel::correlation`, and is imported above. It was already a pure
// function, so the kernel is its natural home.

/// The minimum length of an identity token for it to count in the generic match.
/// Below that (`gta`, `ori`, `ff`) it is too short and collides with any old folder
/// or process name.
use hoard_core::ids::MIN_IDENTITY_TOKEN_LEN;

/// The canonical identity token (see [`hoard_core::ids::canon_token`]). It lives in
/// the leaf kernel because `GameSlug::repair` uses it to detect degenerate slugs and
/// the two checks have to be the same one.
use hoard_core::ids::canon_token;

/// Tokens VETOED in the generic identity match: components of the user profile and
/// of install plumbing. A degenerate slug equal to one of these turns arbitrary
/// processes into a strong "you are playing" signal. The real case from jul-2026: one
/// save ended up tracked with its slug set to the Windows account name, and since the
/// username is a path component of EVERY exe under `C:\Users\<user>\...`, any app
/// in the profile fired GameStarted (and the "one game at a time" guard switched the
/// real games off as a side effect). The static list covers the common plumbing; the
/// real home's components, the username included, are added dynamically.
pub(crate) fn is_generic_identity_token(tok: &str) -> bool {
    static HOME_TOKENS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let home = HOME_TOKENS.get_or_init(|| {
        directories::UserDirs::new()
            .map(|u| {
                u.home_dir()
                    .components()
                    .filter_map(|c| match c {
                        std::path::Component::Normal(s) => s.to_str().map(canon_token),
                        _ => None,
                    })
                    .filter(|t| t.len() >= MIN_IDENTITY_TOKEN_LEN)
                    .collect()
            })
            .unwrap_or_default()
    });
    hoard_core::ids::GENERIC_IDENTITY_TOKENS.contains(&tok) || home.iter().any(|h| h == tok)
}

/// A tracked save's identity tokens, derived from data we already have (the slug
/// plus the display name), with NO curated list. They are the keys each live process
/// is compared against. Generic and profile tokens are vetoed
/// ([`is_generic_identity_token`]): a game named that badly loses the token match
/// (it still has the other signals) rather than matching everything.
fn game_identity_tokens(slug: &str, display: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::with_capacity(2);
    for raw in [slug, display] {
        let t = canon_token(raw);
        if t.len() >= MIN_IDENTITY_TOKEN_LEN && !is_generic_identity_token(&t) && !v.contains(&t) {
            v.push(t);
        }
    }
    v
}

/// A live process's identity candidates, list-free and cross-platform: the
/// executable's basename (`.../Stellaris/stellaris` gives `stellaris`), the process
/// name, and each component of the executable's PATH, because the install folder
/// almost always carries the game's name (`steamapps/common/The Witcher 3 Wild
/// Hunt/...`, `GOG Games/...`, macOS's `.app`). With that, a game whose exe is
/// abbreviated (`witcher3.exe`) matches through its folder anyway. The comparison is
/// exact equality of canonical tokens, so a generic component (`common`, `bin`,
/// `x64`) does not collide with a real slug.
fn process_identity_candidates(name: &str, exe: Option<&Path>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let push = |s: &str, v: &mut Vec<String>| {
        let t = canon_token(s);
        if t.len() >= MIN_IDENTITY_TOKEN_LEN && !is_generic_identity_token(&t) && !v.contains(&t) {
            v.push(t);
        }
    };
    push(name, &mut v);
    if let Some(exe) = exe {
        if let Some(base) = exe.file_stem().and_then(|s| s.to_str()) {
            push(base, &mut v);
        }
        for comp in exe.components() {
            if let std::path::Component::Normal(c) = comp {
                if let Some(s) = c.to_str() {
                    push(s, &mut v);
                }
            }
        }
    }
    v
}

/// What a live process is compared against the tracked games with, or nothing when
/// it is no game at all. A game-like process brings its name, its executable's
/// basename and every folder of its path ([`process_identity_candidates`]), plus the
/// title the manifest gives that executable when only one game ships it, which
/// reaches the code-named exes whose name and folder say nothing.
///
/// A game a distro packages (`/usr/games/supertuxkart`) fails the system-path half
/// of `is_game_like`, so it brings its own name and nothing else: the folders of a
/// system path are plumbing, and comparing them for every daemon on the box is how a
/// degenerate slug would end up "running" for good.
fn identity_candidates_for(name: &str, exe: Option<&Path>) -> Vec<String> {
    if crate::correlation::is_game_like(name, exe) {
        let mut v = process_identity_candidates(name, exe);
        if let Some(t) = manifest_title_token(name, exe) {
            if !v.contains(&t) {
                v.push(t);
            }
        }
        return v;
    }
    match exe {
        Some(e) if e.starts_with("/usr/") && crate::correlation::is_named_like_game(name, exe) => {
            process_identity_candidates(name, e.file_name().map(Path::new))
        }
        _ => Vec::new(),
    }
}

/// The manifest's title for this executable, as an identity token. Only once the
/// catalog is in memory: it is about 50 MB, the detection scan or the first heavy
/// process loads it, and a poll that runs every few seconds must not be the one to
/// pay for it on a machine that never asked.
fn manifest_title_token(name: &str, exe: Option<&Path>) -> Option<String> {
    if !hoard_manifest::ludusavi::is_loaded() {
        return None;
    }
    let base = exe.and_then(|e| e.file_name()).and_then(|n| n.to_str());
    let title = base
        .and_then(hoard_manifest::ludusavi::title_for_exe)
        .or_else(|| hoard_manifest::ludusavi::title_for_exe(name))?;
    let t = canon_token(title);
    (t.len() >= MIN_IDENTITY_TOKEN_LEN && !is_generic_identity_token(&t)).then_some(t)
}

/// The paths (fds plus cwd) the `pid` process has open that fall INSIDE one of
/// `folders`. A launch signal agnostic of the installer and of the exe's name: if a
/// game process has a file from the save folder open (or its cwd is there), that
/// process is that save's game, with no catalogue, no Steam and no waiting for it to
/// write (having it open is enough, when listing saves in the load menu or mapping
/// the save into memory). It returns the matched `save_id`s.
///
/// Linux and SteamOS only today (through `/proc/<pid>/fd` and `/proc/<pid>/cwd`,
/// which need no privileges for our own processes). Windows and macOS return empty
/// for now; their equivalent (enumerating handles, `proc_pidfdinfo`) is still to
/// come, and there detection leans on name, folder and correlation.
#[cfg(target_os = "linux")]
fn open_paths_matching(pid: Pid, folders: &[(&str, &Path)]) -> Vec<String> {
    let mut hits: Vec<String> = Vec::new();
    if folders.is_empty() {
        return hits;
    }
    let check = |p: &Path, hits: &mut Vec<String>| {
        for (id, folder) in folders {
            if p.starts_with(folder) && !hits.iter().any(|h| h == id) {
                hits.push((*id).to_string());
            }
        }
    };
    let base = std::path::PathBuf::from(format!("/proc/{pid}"));
    if let Ok(cwd) = std::fs::read_link(base.join("cwd")) {
        check(&cwd, &mut hits);
    }
    if let Ok(entries) = std::fs::read_dir(base.join("fd")) {
        for entry in entries.flatten() {
            if hits.len() == folders.len() {
                break; // ya casaron todos; no sigas leyendo fds
            }
            if let Ok(target) = std::fs::read_link(entry.path()) {
                check(&target, &mut hits);
            }
        }
    }
    hits
}

#[cfg(not(target_os = "linux"))]
fn open_paths_matching(_pid: Pid, _folders: &[(&str, &Path)]) -> Vec<String> {
    Vec::new()
}

/// Of all the saves declaring the same executable, is THIS the one being played?
///
/// The process name cannot answer: ten titles from an emulated console share it.
/// What does distinguish them is which one receives the saves, so the proof is a
/// recent write to its own folder. With no writes nothing is claimed, which is
/// right: losing a session's start only costs a few minutes of counted hours, while
/// taking it as true for all of them would invent a whole session in the other nine
/// saves.
fn shared_process_is_corroborated(
    last_fs_event_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> bool {
    last_fs_event_at.is_some_and(|t| now - t <= SHARED_PROCESS_ACTIVITY)
}

/// What `idx` holds for this process's name. The poll sees whole names (see
/// [`crate::process_image`]), but a name picked from the process list or learned
/// by correlation before that was stored the way Linux cut it, so a long name
/// also tries its first 15 bytes. That cut matched those same processes before,
/// so nothing new can match through it.
fn by_process_name<'m, V>(idx: &'m HashMap<String, V>, name: &str) -> Option<&'m V> {
    idx.get(name)
        .or_else(|| crate::process_image::comm_cut(name).and_then(|cut| idx.get(cut)))
}

/// The PS5 game this executable is, when AnyPS5 converted it.
fn converted_ps5_game(exe: Option<&Path>) -> Option<crate::anyps5::Game> {
    crate::anyps5::Game::at(exe?.parent()?)
}

/// Spacewar, the AppID Steam's own samples use.
const SHARED_APP_ID: u64 = 480;

/// How long a write to its folder vouches for a weak signal next to a strong one.
const WEAK_SIGNAL_PROOF: time::Duration = time::Duration::minutes(30);

/// Whether a WEAK signal (folder-to-process correlation) counts this tick.
///
/// On its own it does. Beside another game seen on a STRONG signal it is doubted:
/// hardly anybody plays two at once, and a correlation stuck to a background process
/// kept a closed game "started" for 35 minutes; starting the next game switches that
/// phantom off. A second game that is really being played writes its saves, a phantom
/// does not, so a write newer than the other game clears the doubt for a while.
fn weak_signal_stands(
    slots: &HashMap<String, SaveSlot>,
    strong: &HashSet<String>,
    id: &str,
    now: OffsetDateTime,
) -> bool {
    let Some(slot) = slots.get(id) else {
        return false;
    };
    let beside: Vec<&SaveSlot> = strong.iter().filter_map(|id| slots.get(id)).collect();
    if beside.is_empty()
        || beside
            .iter()
            .any(|s| s.save.game_slug == slot.save.game_slug)
    {
        return true;
    }
    let began = beside.iter().filter_map(|s| s.strong_since).min();
    match (slot.last_fs_event_at, began) {
        (Some(wrote), Some(began)) => wrote > began && now - wrote < WEAK_SIGNAL_PROOF,
        _ => false,
    }
}

/// One sweep of the process table. It emits transitions and schedules a post-game
/// backup when a watched game stops running.
///
/// Since 1.4 this no longer touches the fs watcher: the watcher is armed in
/// `handle_add` and lives for the slot's lifetime. `process_poll` is pure UI signal
/// (the Dashboard pill, the "the game just closed, so flush" hint).
///
/// It returns whether any tracked game is currently running, so the caller can
/// throttle the poll cadence (fast while a game is up, slow when idle).
#[allow(clippy::too_many_arguments)]
fn process_poll(
    sys: &mut System,
    slots: &mut HashMap<String, SaveSlot>,
    events_tx: &mpsc::Sender<AgentEvent>,
    config: &AgentConfig,
    playtime: &mut crate::playtime::PlaytimeStore,
    playtime_path: Option<&std::path::Path>,
    reported_heavy: &mut HashSet<Pid>,
    // Mutable: stop transitions pass phantom-session strikes to the correlation
    // observations (and discard them on reaching the cap).
    corr_store: &mut crate::correlation::CorrelationStore,
    corr_path: Option<&std::path::Path>,
    steam_index: &crate::playtime_index::SteamPlaytimeIndex,
    steam_log: &mut crate::steam_log::SteamLog,
    prev_pids: &mut HashSet<Pid>,
    corr_running: &mut HashMap<String, (Pid, u64)>,
) -> bool {
    // Slice 2b (ADR 0021 C.1): `process_poll` is the world's sampler. Process
    // detection, `is_running` (with its 6 s sticky), the GameStarted and GameStopped
    // events, playtime, the heavy, correlation and probe passes. It NO LONGER takes
    // sync decisions (barrier, final flush, deferred pull): the reducer emits those in
    // the `reconcile_all` that follows this poll. That is why it stopped receiving
    // `api`, `done_tx`, `cmd_tx` and `latest_versions`.
    // Refresh every process. The `true` flag asks sysinfo to remove entries for
    // processes that have exited since the last refresh, which is exactly what we need
    // to detect "game stopped".
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, proc_refresh_kind());

    // Build a set of "currently running" save_ids. Two matchers cooperate:
    // process-name match (manifest-driven, storefront-agnostic) takes
    // precedence; install-dir match is the legacy v0.2 fallback for
    // saves registered without a manifest.
    //
    // Single pass over the process table: invert the slots into a name→ids
    // index up front so the scan is O(procs + slots) instead of O(procs ×
    // slots): the old nested loop re-scanned every process for every slot and
    // rebuilt a HashSet per slot per tick, which got worse now that playtime-
    // only games add up to ~16 extra slots.
    let mut name_index: HashMap<String, Vec<&str>> = HashMap::new();
    // Saves whose process names are shared with other saves (an emulated console
    // split into one folder per game). They go into a separate index because the name
    // does NOT identify them: ten titles from the same machine list the same
    // executable, and putting them in `name_index` would mark all ten as "playing" the
    // moment the emulator starts. Only candidates are collected here; they get
    // corroborated below against EACH folder's activity.
    let mut shared_name_index: HashMap<String, Vec<&str>> = HashMap::new();
    // Shared-process saves with recent writes in their folder. It is the only evidence
    // of "this one of the ten is the one being played" that works on all three
    // systems: open handles can only be read on Linux (`/proc`). The cost: an emulated
    // title's hours start counting on its first save rather than when the emulator
    // starts. Losing that start is preferred to inventing hours in the other nine
    // saves.
    let mut shared_fs_active: HashSet<&str> = HashSet::new();
    // The generic identity index (slug or name to save_ids), list-free and
    // cross-platform. It is the route that fixes games with no configured processes
    // (Stellaris, Victoria): they used to match only through cold correlation or
    // `steam_install_dir`, so the first session fired neither "it started" nor
    // auto-restore even when the save was detected. Now they match through their own
    // name or folder without depending on Steam or on a curated list.
    let mut token_index: HashMap<String, Vec<&str>> = HashMap::new();
    // The tracked save folders, `(save_id, local_path)`. Used by OPEN-HANDLE
    // detection: a game process with a file open inside one of these folders IS that
    // save's game, agnostic of the installer and of the exe's name (it resolves
    // code-named exes with no catalogue and no Steam). `track_only` ones are skipped
    // (they have no real save).
    let mut save_folders: Vec<(&str, &Path)> = Vec::new();
    let mut dir_slots: Vec<(&str, &Path)> = Vec::new();
    // Converted PS5 games. Whatever runs in one of these folders is that game, and
    // comparing its name would also start the PC version when that is tracked too.
    let mut ps5_dirs: Vec<&Path> = Vec::new();
    // Candidate correlation signals `(proc_name_lower, save_id, game_slug)`, collected
    // separately so the ambiguous ones can be vetoed BEFORE they count hours (see
    // `accept_correlation_signals`).
    let mut corr_candidates: Vec<(String, &str, &str)> = Vec::new();
    let picked = crate::launch::picked::Picked::load();
    let mut saves_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for slot in slots.values() {
        saves_of
            .entry(slot.save.game_slug.as_str())
            .or_default()
            .push(slot.save.save_id.as_str());
        // Generic identity: it counts for EVERY slot (with or without configured
        // processes, `track_only` included). It is additive over a HashSet, so
        // overlapping with `name_index` is harmless.
        //
        // Except the shared-process ones: their identity is exactly what does NOT tell
        // one save from another, and letting them in here would reopen "the emulator
        // starts and all ten titles run" through this door.
        for tok in if slot.save.shared_processes {
            Vec::new()
        } else {
            game_identity_tokens(&slot.save.game_slug, &slot.save.display_name)
        } {
            token_index
                .entry(tok)
                .or_default()
                .push(slot.save.save_id.as_str());
        }
        if !slot.save.track_only {
            save_folders.push((slot.save.save_id.as_str(), slot.save.local_path.as_path()));
        }
        if slot.save.processes.is_empty() {
            // The correlation-learned launch signal (ADR 0020, storefront- and
            // game-agnostic): if Hoard has already seen some GAME process writing into
            // this save's folder, that process is the "you are playing" signal.
            // Without it, a game off the list (say one under Proton whose exe does not
            // fall under `steam_install_dir`) never enters `running` and accrues no
            // hours. BUT folder-to-process attribution is noisy: if something in the
            // background rewrites ANOTHER game's save folder while this one runs, that
            // folder ends up correlated with this process. For detection that is
            // harmless (it can be reviewed); for PLAYTIME it would accrue phantom
            // hours. So only candidates are collected here and filtered below.
            if let Some(obs) = corr_store.signal_for(&slot.save.local_path) {
                // Re-validate the observation against the CURRENT rules and demand an
                // exe on disk: it guards against junk entries recorded by earlier
                // versions with looser filters (a kernel worker with no exe, living
                // 24/7, would accrue hours forever). As soon as the correlation is
                // re-recorded during a real session it is corrected and trusted.
                if obs.exe.is_some()
                    && crate::correlation::is_game_like(&obs.process_name, obs.exe.as_deref())
                {
                    corr_candidates.push((
                        obs.process_name.to_lowercase(),
                        slot.save.save_id.as_str(),
                        slot.save.game_slug.as_str(),
                    ));
                }
            }
            // Legacy fallback only when no process names are configured.
            if let Some(dir) = slot.save.steam_install_dir.as_deref() {
                dir_slots.push((slot.save.save_id.as_str(), dir));
                if crate::anyps5::is_slug(&slot.save.game_slug) {
                    ps5_dirs.push(dir);
                }
            }
            continue;
        }
        let index = if slot.save.shared_processes {
            if shared_process_is_corroborated(slot.last_fs_event_at, OffsetDateTime::now_utc()) {
                shared_fs_active.insert(slot.save.save_id.as_str());
            }
            &mut shared_name_index
        } else {
            &mut name_index
        };
        for p in &slot.save.processes {
            index
                .entry(p.to_lowercase())
                .or_default()
                .push(slot.save.save_id.as_str());
        }
    }

    // Correlation signals are NOT mixed with the manifest's process names: they go
    // into a separate index because a correlation match only counts as "playing" when
    // the process has real CPU on this tick (see `CORRELATION_MIN_CPU_PCT`). Only the
    // ones surviving the phantom-hours filter are injected (the configured process
    // names belong to games with a manifest).
    let configured: HashSet<String> = name_index.keys().cloned().collect();
    let mut corr_index: HashMap<String, Vec<&str>> = HashMap::new();
    for (pname, save_id) in accept_correlation_signals(&corr_candidates, &configured) {
        corr_index.entry(pname).or_default().push(save_id);
    }

    // The three indexes above all answer "which save is this process?" by
    // process NAME, and a save only appears in them if something ever wrote its
    // `processes` list. Plenty never did: they were tracked by folder and the
    // list is empty. That's fine for "is this game running", since the identity and
    // correlation paths cover it, but not for the heavy-process warning, which
    // reads an empty list as "not tracked". Stellaris has been tracked for
    // months with `processes: []`, so every launch asked for a detection scan
    // for a game that was already in. Hence a second check by identity: the
    // slug of the title the manifest gives this executable, against the slugs
    // already tracked.
    let tracked_slugs: HashSet<&str> = slots
        .values()
        .map(|s| s.save.game_slug.as_str())
        .filter(|s| !s.is_empty())
        .collect();

    // The WEAK signal is a PID transition, not presence plus CPU. `first_tick` (there
    // was no previous snapshot) marks the agent's start: on it we do NOT fire "it
    // started" from correlation, adopting whatever was running as pre-existing, so a
    // resident alive since boot is not confused with a launch. `cur_pids` becomes the
    // next tick's snapshot.
    let first_tick = prev_pids.is_empty();
    let mut cur_pids: HashSet<Pid> = HashSet::with_capacity(sys.processes().len());

    // STRONG signals: the process carries the game's name or identity, runs from its
    // install folder, or has one of its save's files open. All of them demand that the
    // game's real executable EXIST right now and that the process still be ALIVE
    // (`is_defunct`): the exe existing was not enough, since a Proton game that dies
    // badly leaves a zombie with the same name and exe, and that kept the game
    // "running" indefinitely.
    let mut running: HashSet<String> = HashSet::new();
    // WEAK signals (folder-to-process correlation): they do not demand the game's real
    // exe, only that "some game process" touched its folder at some point. A
    // misattributed background process can keep them alive indefinitely (one case ran
    // 35 minutes without closing). They are resolved separately so the "one game at a
    // time" guard below can be applied to them.
    let mut weak_running: HashSet<String> = HashSet::new();
    // Playtime "only what you play": slugs of games that are running, by Steam's word or
    // because Hoard opened them, and may be tracked by no slot (neither a real save nor
    // the catalogue). They count for the Wrapped anyway; see `steam_index` and the
    // attribution below.
    let mut slotless_running: HashSet<String> = HashSet::new();
    for (pid, proc) in sys.processes() {
        // Under Wine the kernel names the loader, not the game: see `process_image`.
        let image = crate::process_image::Image::of(*pid, proc);
        let exe = image.exe();
        let name = image.name().to_lowercase();
        // A defunct process keeps its name, exe and `start_time`, so it would match
        // the STRONG signals just like a live one and keep the slot "running" forever
        // (see `is_defunct`). It cannot be writing a save, so it stays out of all four.
        // The WEAK one does not want it either: although it only STARTS on a PID being
        // born, its "same PID still alive" arm accepted the zombie tick after tick (a
        // Proton game that dies badly leaves the zombie with the same `rpid` and
        // `rst`), and the slot never left "running" until a reboot, since a zombie
        // cannot be killed and a force quit generates no transition. See the PoP 2008
        // incident, jul-2026.
        let defunct = is_defunct(proc.status());
        let mut matched_tracked = false;
        // Name match: works on every storefront on Windows, and on
        // Proton/Wine where the wineprefix process keeps the .exe name.
        if !defunct && !name_index.is_empty() {
            if let Some(ids) = by_process_name(&name_index, &name) {
                matched_tracked = true;
                running.extend(ids.iter().map(|id| id.to_string()));
            }
        }
        // A shared process: the name alone does not choose between the saves listing
        // it, so only the one also receiving writes counts. Open handles, where they
        // can be read, resolve the same thing a little earlier and come in through
        // their own branch below.
        if !defunct && !shared_name_index.is_empty() {
            if let Some(ids) = by_process_name(&shared_name_index, &name) {
                matched_tracked = true;
                running.extend(
                    ids.iter()
                        .filter(|id| shared_fs_active.contains(*id))
                        .map(|id| id.to_string()),
                );
            }
        }
        // The generic identity match (list-free): the process carries the game's name
        // or runs from its install folder. With no CPU gate, since exact equality with
        // the game's slug or name is a strong signal on its own, and that way a paused
        // game (a Paradox menu at 0% CPU) still counts as running. `is_game_like`
        // discards system processes and launchers.
        let is_ps5 = exe.is_some_and(|e| ps5_dirs.iter().any(|dir| e.starts_with(dir)));
        if !defunct && !is_ps5 && !token_index.is_empty() {
            for cand in identity_candidates_for(&name, exe) {
                if let Some(ids) = token_index.get(&cand) {
                    matched_tracked = true;
                    running.extend(ids.iter().map(|id| id.to_string()));
                }
            }
        }
        // The OPEN-HANDLE match (agnostic of installer and exe name): if a game process
        // has a file from the save folder open, it is that save's game. It resolves the
        // code-named and abbreviated exes that neither the name nor the folder gives
        // away, with no catalogue and no Steam. Only for processes that look like
        // games, to bound the cost of reading `/proc/<pid>/fd`.
        if !defunct && !save_folders.is_empty() && crate::correlation::is_game_like(&name, exe) {
            for id in open_paths_matching(*pid, &save_folders) {
                matched_tracked = true;
                running.insert(id);
            }
        }
        cur_pids.insert(*pid);
        // The correlation match (the WEAK signal) by PID TRANSITION: the slot runs
        // while the PID that started it lives, and it only starts when a PID matching
        // its name is BORN this tick (it was not there on the previous one). With no
        // CPU gate: a resident correlated by mistake never "appears", so no CPU spike
        // can fire it. It goes to `weak_running`; the "one game at a time" guard still
        // discards it when another game runs on a strong signal (see below).
        if !defunct && !corr_index.is_empty() {
            if let Some(ids) = by_process_name(&corr_index, &name) {
                matched_tracked = true;
                let st = proc.start_time();
                for id in ids {
                    match corr_running.get(*id) {
                        // It is the PID that already kept this slot alive and still
                        // is.
                        Some((rpid, rst)) if *rpid == *pid && *rst == st => {
                            weak_running.insert(id.to_string());
                        }
                        // A different PID (or a stopped slot): it only counts when it
                        // has just been born. On the first tick after the agent starts
                        // nothing is "new"; a game already open is detected by a strong
                        // signal anyway, and correlation picks it up on relaunch.
                        _ => {
                            if !first_tick && !prev_pids.contains(pid) {
                                weak_running.insert(id.to_string());
                                corr_running.insert(id.to_string(), (*pid, st));
                            }
                        }
                    }
                }
            }
        }
        // The program the user picked for Play is the game by their own word.
        if !defunct {
            let slug = picked.game_of(image.name(), exe);
            if let (Some(slug), Some(exe)) = (slug, exe) {
                // Past its splash screen, when it already looks like what it is.
                if proc.run_time() >= crate::ai::process::watch::MIN_AGE.as_secs() {
                    crate::ai::process::compare_with_pick(sys, *pid, proc, &name, exe, slug);
                }
            }
            if let Some(ids) = slug.and_then(|slug| saves_of.get(slug)) {
                matched_tracked = true;
                running.extend(ids.iter().map(|id| id.to_string()));
            }
        }
        // Legacy install-dir fallback for slots without process names.
        if !defunct && !dir_slots.is_empty() {
            if let Some(exe) = exe {
                for (id, dir) in &dir_slots {
                    if exe.starts_with(dir) {
                        matched_tracked = true;
                        running.insert(id.to_string());
                    }
                }
            }
        }

        // Playtime "only what you play" (the recap, Steam): it counts hours for Steam
        // games even when they are not tracked. It is ONLY for the Wrapped, not for
        // detecting launches; "running" detection is installer-agnostic (name, folder,
        // open handles and correlation) and never touches Steam. We demand real CPU,
        // not being a thread, and looking like a game, so background tools under
        // `steamapps/common` are not added up.
        if !steam_index.is_empty()
            && proc.thread_kind().is_none()
            && proc.cpu_usage() >= CORRELATION_MIN_CPU_PCT
        {
            if let Some(exe) = exe {
                if crate::correlation::is_game_like(&name, Some(exe)) {
                    if let Some(slug) = steam_index.slug_for_exe(exe) {
                        slotless_running.insert(slug.to_string());
                    }
                }
            }
        }

        // Immediate-scan trigger: a process burning real CPU that looks like a
        // game but matches no tracked save's process name is probably a
        // just-launched, not-yet-tracked game. Flag it once (deduped by PID) so
        // the desktop fires a detection scan now instead of waiting out the
        // 10-min timer. Cheap: `cpu_usage` and `name` come from the same
        // `/proc/<pid>/stat` already parsed above. Tracked games are skipped
        // via `name_index` (their launch is already handled by the barrier).
        // Not a thread either: Linux lists every thread as a task, and a busy
        // `tokio-rt-worker` in some server passed for a game.
        if !defunct
            && !matched_tracked
            && exe.is_some()
            && proc.cpu_usage() >= HEAVY_PROCESS_CPU_PCT
            && proc.thread_kind().is_none()
            && by_process_name(&name_index, &name).is_none()
            && by_process_name(&shared_name_index, &name).is_none()
            && by_process_name(&corr_index, &name).is_none()
            && !reported_heavy.contains(pid)
            && (converted_ps5_game(exe).is_some()
                || crate::correlation::is_game_like_live(sys, *pid, proc, &name, exe))
        {
            // The notice shows the TITLE when the manifest recognises the executable
            // (18k games declare it in `launch:`) and only falls back to the raw
            // process name otherwise. "Possible game detected: Hollow Knight" rather
            // than "hollow_knight.x86_64". The real name is still on the log line next
            // to it for diagnostics.
            let raw = image.name().to_string();
            let exe_name = exe.and_then(|e| e.file_name()).and_then(|e| e.to_str());
            // An emulator gets its own name. The manifest knows some of their
            // executables as other games' (`eden.exe` is PixelJunk Eden's, Oct 2026),
            // and the saves it writes are `emu-<id>` rows: one of those tracked
            // already accounts for it.
            let emulator = crate::emulators::by_process(&raw)
                .or_else(|| exe_name.and_then(crate::emulators::by_process));
            if let Some(emu) = emulator {
                let slug = format!("emu-{}", emu.id);
                let per_title = format!("{slug}-");
                if tracked_slugs
                    .iter()
                    .any(|s| *s == slug || s.starts_with(&per_title))
                {
                    tracing::debug!(
                        process = %name,
                        emulator = emu.id,
                        "agent: heavy process is an emulator we already track; no scan needed"
                    );
                    reported_heavy.insert(*pid);
                    continue;
                }
            }
            let ps5 = converted_ps5_game(exe);
            let title = match (emulator, &ps5) {
                (_, Some(game)) => Some(game.title.clone()),
                (Some(emu), None) => Some(emu.display_name.to_string()),
                (None, None) => hoard_manifest::ludusavi::title_for_exe(&raw)
                    .or_else(|| exe_name.and_then(hoard_manifest::ludusavi::title_for_exe))
                    .map(str::to_string),
            };
            // Where the exe lives is where the game is installed, which no launcher
            // may know (copied into `C:\Games`, unpacked, a repack). Record it even
            // for already-tracked games so the launcher learns the executable on
            // the first play session.
            if let Some(exe) = exe.filter(|_| emulator.is_none()) {
                if (ps5.is_some()
                    || hoard_manifest::ludusavi::find_by_exe(&exe.to_string_lossy()).is_some())
                    && corr_store.record_launch(exe)
                {
                    if let Some(p) = corr_path {
                        if let Err(e) = corr_store.save(p) {
                            tracing::debug!(error = %e, "agent: failed to persist correlation store (launch)");
                        }
                    }
                }
            }
            // Last check before bothering anyone: if the title the manifest
            // puts on this executable is already one of the tracked slugs, the
            // game is in and all it's missing is a process list. Scanning for
            // it finds nothing new, and the desktop repeats it on every launch,
            // forever.
            let slug = ps5
                .map(|game| game.slug)
                .or_else(|| title.as_deref().map(hoard_core::ids::slugify));
            if let Some(slug) = slug {
                if tracked_slugs.contains(slug.as_str()) {
                    tracing::debug!(
                        process = %name,
                        %slug,
                        "agent: heavy process belongs to a save we already track; no scan needed"
                    );
                    reported_heavy.insert(*pid);
                    continue;
                }
            }
            tracing::info!(
                process = %name,
                title = %title.as_deref().unwrap_or("-"),
                cpu = proc.cpu_usage(),
                "agent: heavy untracked game-like process; requesting detection scan"
            );
            let _ = events_tx.try_send(AgentEvent::HeavyProcessDetected {
                name: title.unwrap_or(raw),
            });
            reported_heavy.insert(*pid);
        }
    }
    // What Steam says it is running. Steam's word counts as a strong signal: its
    // "removed" line is as exact as a process exiting, and the stale cases are
    // cleared in `steam_log`. Where the process table sees Steam's own processes,
    // a session also needs the client alive this tick: a Steam that crashed with
    // a game in its log would otherwise hold that game "running" until it next
    // starts.
    let under_flatpak = crate::install::running_under_flatpak();
    let sessions = steam_log.running();
    let steam_up = under_flatpak
        || sessions.is_empty()
        || sys
            .processes()
            .values()
            .any(|p| crate::launch::steam::is_client(p.name()));
    if steam_up {
        for session in sessions {
            // 480 is Valve's sample app, borrowed by games that ship without an
            // AppID of their own: the executable says which game it is.
            let slug = (session.app_id != SHARED_APP_ID)
                .then(|| steam_index.slug_for_app_id(session.app_id))
                .flatten();
            let mut tokens: Vec<String> = slug.map(canon_token).into_iter().collect();
            if let Some(image) = session.image() {
                let name = image
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                tokens.extend(identity_candidates_for(&name, Some(&image)));
            }
            for tok in tokens {
                if let Some(ids) = token_index.get(&tok) {
                    running.extend(ids.iter().map(|id| id.to_string()));
                }
            }
            if let Some(slug) = slug {
                slotless_running.insert(slug.to_string());
            }
        }
    }
    // The same for Lutris, by the name it gives the game.
    if under_flatpak {
        if let Some(name) = crate::lutris::now_playing() {
            let tok = canon_token(&name);
            if tok.len() >= MIN_IDENTITY_TOKEN_LEN && !is_generic_identity_token(&tok) {
                if let Some(ids) = token_index.get(&tok) {
                    running.extend(ids.iter().map(|id| id.to_string()));
                }
            }
        }
    }
    // What Hoard itself opened and still waits for is being played. No name to match,
    // no guess to make.
    for slug in crate::launch::opened::slugs() {
        if let Some(ids) = saves_of.get(slug.as_str()) {
            running.extend(ids.iter().map(|id| id.to_string()));
        }
        slotless_running.insert(slug);
    }
    // Forget PIDs that have exited so a relaunch of the same game re-triggers.
    reported_heavy.retain(|pid| sys.processes().contains_key(pid));
    // Release the weak attribution of slots whose PID no longer lives, and store the
    // PID snapshot so the next tick knows which were born.
    corr_running.retain(|_, (pid, _)| cur_pids.contains(pid));
    *prev_pids = cur_pids;

    // Stop-debounce for STRONG signals only: a name or handle match can drop for one
    // tick on a process-refresh race. The WEAK signals are already exact (a PID
    // transition: their "stopped" is the PID's death) so they do NOT enter the sticky.
    // Without them here the 90 s cycle and the "35 minutes without closing" disappear.
    // It refreshes the stamp of live strong slots and re-adds the ones that fell inside
    // the grace window.
    let now_inst = TokioInstant::now();
    for id in running.iter() {
        if let Some(slot) = slots.get_mut(id) {
            slot.last_running_seen = Some(now_inst);
            // A strong signal corroborates the session: it is no longer weak-only.
            slot.weak_session = false;
            slot.strong_since
                .get_or_insert_with(OffsetDateTime::now_utc);
        }
    }
    // A snapshot of the ids with a STRONG signal this tick, BEFORE weak and sticky are
    // mixed in: the transitions below use it to know whether a start was
    // correlation-only (a phantom-session candidate).
    let strong_now: HashSet<String> = running.iter().cloned().collect();
    let sticky = Duration::from_secs(
        config
            .poll_secs
            .saturating_mul(RUNNING_STICKY_POLLS)
            .max(STRONG_STOP_GRACE_FLOOR_SECS),
    );
    let readd: Vec<String> = slots
        .iter()
        .filter(|(id, slot)| {
            slot.is_running
                && !strong_now.contains(id.as_str())
                && slot
                    .last_running_seen
                    .is_some_and(|seen| now_inst.duration_since(seen) < sticky)
        })
        .map(|(id, _)| id.clone())
        .collect();
    let (weak, doubted): (Vec<String>, Vec<String>) = {
        let now = OffsetDateTime::now_utc();
        weak_running
            .into_iter()
            .partition(|id| weak_signal_stands(slots, &strong_now, id, now))
    };
    for id in doubted.iter().filter(|id| !readd.contains(id)) {
        tracing::debug!(
            save_id = %id,
            "agent: weak signal discarded, another game is running on a strong signal"
        );
    }
    // The grace is for games a strong signal saw a moment ago, whatever else is open.
    running.extend(readd);
    running.extend(weak);

    // Playtime: attribute this tick's interval to the live games, tracked or not. The
    // cap is four times the poll (30 s minimum) so a suspend and resume is not counted
    // as play.
    let mut playing: BTreeSet<String> = running
        .iter()
        .filter_map(|id| slots.get(id).map(|s| s.save.game_slug.clone()))
        .chain(slotless_running.iter().cloned())
        .collect();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    // A game the user switched off is still watched for its save, just not timed.
    playing.retain(|slug| !crate::playtime::is_excluded(slug));
    let max_step = config.poll_secs.saturating_mul(4).max(30);
    crate::ai::compress::set_game_active(!playing.is_empty());
    playtime.accrue(playing, now_ms, max_step);

    // Diff against previous tick to fire transition events.
    // We collect first, then mutate, to keep the borrow-checker happy.
    let transitions: Vec<(String, bool)> = slots
        .keys()
        .map(|id| (id.clone(), running.contains(id)))
        .filter(|(id, now)| slots.get(id).map(|s| s.is_running != *now).unwrap_or(false))
        .collect();
    // Persist eagerly when a game just stopped (fresh recap on quit); otherwise
    // throttle to avoid writing the JSON on every poll.
    let any_stop = transitions.iter().any(|(_, now)| !*now);

    for (id, now_running) in transitions {
        let (game_slug, local_path, had_pending) = {
            let slot = match slots.get(&id) {
                Some(s) => s,
                None => continue,
            };
            (
                slot.save.game_slug.clone(),
                slot.save.local_path.clone(),
                slot.has_pending,
            )
        };

        if now_running {
            // A weak-only start? No strong signal corroborates it this tick, so it
            // is a phantom-session candidate (see `SaveSlot::weak_session`).
            let weak_start = !strong_now.contains(id.as_str());
            if let Some(slot) = slots.get_mut(&id) {
                slot.is_running = true;
                slot.weak_session = weak_start;
                // A new session earns a new "update waiting" notice if a pull
                // gets deferred again. `pull_pending` itself survives: an
                // update that arrived while the game was closed but couldn't
                // land (a restore in flight, un-flushed changes) is still owed.
                slot.deferred_notified = false;
            }
            // The correlated process's name goes into the log: without it a phantom
            // GameStarted is undiagnosable (the MOUSE case, jul-2026: days of hourly
            // starts with no way of knowing which process caused them).
            let corr_process = if weak_start {
                corr_store.attributed_name(&local_path)
            } else {
                None
            };
            tracing::info!(
                save_id = %id,
                game_slug = %game_slug,
                path = %local_path.display(),
                signal = if weak_start { "correlation" } else { "strong" },
                corr_process = %corr_process.as_deref().unwrap_or("-"),
                "agent: GameStarted"
            );
            // A folder in learn mode is noted as it is now, off this loop: it
            // reads the small files.
            let root = local_path.clone();
            tokio::task::spawn_blocking(move || crate::learned::session_started(&root));
            let _ = events_tx.try_send(AgentEvent::GameStarted {
                save_id: id.clone(),
                game_slug,
            });
            // The old "pre-launch sync barrier" (an edge-triggered pull at the moment
            // of launch) disappears with the inverted authority (ADR 0021 C.1): the
            // model is level-triggered, so the reducer already restored any
            // cross-device delta on a quiet tick BEFORE launching, and the
            // `reconcile_all` that follows this poll defers (with a flush) the pull if
            // the cloud moved ahead right at launch. Some latency is lost in the narrow
            // "bump less than a tick before launching" window (it lands on close); see
            // the slice's summary.
        } else {
            let was_weak_session = slots.get(&id).map(|s| s.weak_session).unwrap_or(false);
            if let Some(slot) = slots.get_mut(&id) {
                slot.is_running = false;
                slot.weak_session = false;
                slot.strong_since = None;
            }
            // A phantom session: it started on correlation alone and died without ONE
            // write to the folder. A real game writes while being played (and every
            // write re-records the observation and absolves it), so this only
            // accumulates over poisoned attributions, such as the hourly task that had
            // one save "mid-session" for days. On the second strike the observation
            // falls and the weak signal dies with it.
            if was_weak_session && !had_pending {
                match corr_store.strike_phantom(&local_path) {
                    Some(true) => {
                        tracing::warn!(
                            save_id = %id,
                            game_slug = %game_slug,
                            "agent: correlation observation discarded, repeated \
                             phantom sessions with no writes"
                        );
                        if let Some(p) = corr_path {
                            if let Err(e) = corr_store.save(p) {
                                tracing::debug!(error = %e, "agent: failed to persist correlation store");
                            }
                        }
                    }
                    Some(false) => {
                        tracing::info!(
                            save_id = %id,
                            game_slug = %game_slug,
                            "agent: phantom session (correlation with no writes), striking the observation"
                        );
                    }
                    None => {}
                }
            } else if had_pending {
                // The session wrote: the attribution is legitimate, so clear the
                // strikes.
                corr_store.absolve(&local_path);
            }
            tracing::info!(
                save_id = %id,
                game_slug = %game_slug,
                had_pending,
                "agent: GameStopped"
            );
            // Learned here, before the `reconcile_all` that follows takes the
            // final backup, so that backup carries what the game just wrote.
            crate::learned::session_stopped(
                &local_path,
                &crate::savefilter::shields_for_slug(&game_slug),
            );
            let _ = events_tx.try_send(AgentEvent::GameStopped {
                save_id: id.clone(),
                game_slug,
            });
            // The final flush when the game closes and the deferred pull's landing are
            // NO LONGER launched here: they are sync decisions the reducer emits in the
            // `reconcile_all` that follows this poll. Clearing `is_running` above lifts
            // the session veto (past the sticky grace) and the reducer sees
            // `has_pending` plus a quiet folder, so a backup (the final flush), and
            // `pull_pending` or cloud-ahead plus quiet, so a restore (the deferred pull
            // lands). `process_poll` only samples the world (ADR 0021 C.1).
            // `had_pending` now only feeds the phantom-session striking above.
        }
    }

    // Playtime to disk: at once when a game stops, throttled otherwise.
    if any_stop {
        playtime.flush(playtime_path, now_ms);
    } else {
        playtime.flush_if_due(playtime_path, now_ms);
    }

    // An untracked game that is running also keeps the fast cadence: otherwise
    // the idle interval could exceed `accrue`'s cap and undercount its hours.
    !running.is_empty() || !slotless_running.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn canon_token_unifies_slug_name_and_exe() {
        // All three shapes of the same game collapse to one token.
        assert_eq!(canon_token("victoria-3"), "victoria3");
        assert_eq!(canon_token("Victoria 3"), "victoria3");
        assert_eq!(canon_token("victoria3.exe"), "victoria3exe");
        assert_eq!(canon_token("stellaris"), "stellaris");
    }

    #[test]
    fn game_tokens_drop_short_and_dedup() {
        // A slug and a display name that collapse to the same token give one.
        assert_eq!(
            game_identity_tokens("stellaris", "Stellaris"),
            ["stellaris"]
        );
        // A token that is too short is discarded (it collides with any folder).
        assert!(game_identity_tokens("gta", "GTA").is_empty());
    }

    #[test]
    fn process_matches_game_by_exe_basename() {
        // The Stellaris and Victoria case: the exe carries the game's name.
        let cands = process_identity_candidates(
            "victoria3",
            Some(Path::new(
                "/home/u/.steam/steamapps/common/Victoria 3/binaries/victoria3",
            )),
        );
        assert!(cands.contains(&"victoria3".to_string()));
    }

    #[test]
    fn process_matches_game_by_install_folder() {
        // An abbreviated exe (`witcher3`) but the FOLDER carries the full name: the
        // slug matches through the path component rather than the basename.
        let cands = process_identity_candidates(
            "witcher3",
            Some(Path::new(
                "/games/GOG Games/The Witcher 3 Wild Hunt/bin/x64/witcher3.exe",
            )),
        );
        assert!(cands.contains(&canon_token("the-witcher-3-wild-hunt")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn open_handle_detects_process_holding_a_save_file() {
        // A file open inside the save folder gives its owning process away, without
        // depending on the exe's name.
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("Save Games");
        std::fs::create_dir_all(&save).unwrap();
        let f = std::fs::File::create(save.join("autosave.sav")).unwrap();
        let pid = Pid::from_u32(std::process::id());
        let folders: Vec<(&str, &Path)> = vec![("save-eu5", save.as_path())];
        let hits = open_paths_matching(pid, &folders);
        assert!(hits.contains(&"save-eu5".to_string()));
        drop(f);
        // With the file closed, it no longer matches.
        let hits2 = open_paths_matching(pid, &folders);
        assert!(!hits2.contains(&"save-eu5".to_string()));
    }

    #[test]
    fn a_distro_packaged_game_matches_by_its_own_name_only() {
        let cands =
            identity_candidates_for("supertuxkart", Some(Path::new("/usr/games/supertuxkart")));
        assert!(cands.contains(&"supertuxkart".to_string()));
        // The folders of a system path never become identity.
        let cands = identity_candidates_for(
            "soffice.bin",
            Some(Path::new("/usr/lib/libreoffice/program/soffice.bin")),
        );
        assert!(!cands.contains(&"libreoffice".to_string()));
        // A system daemon stays out entirely, as does anything under Windows.
        assert!(
            identity_candidates_for("gsd-color", Some(Path::new("/usr/libexec/gsd-color")))
                .is_empty()
        );
        assert!(identity_candidates_for(
            "tabtip.exe",
            Some(Path::new("C:\\Windows\\System32\\tabtip.exe"))
        )
        .is_empty());
    }

    #[test]
    fn the_manifest_title_names_an_exe_its_folder_does_not() {
        // Only an executable a single game ships has a title; take one from the
        // catalog so the test follows whatever the manifest says today.
        let cat = hoard_manifest::ludusavi::catalog();
        let (exe, title) = cat
            .iter()
            .flat_map(|e| e.launch_exes.iter())
            .filter(|x| x.ends_with(".exe") && !x.contains('/') && !x.contains('\\'))
            .filter(|x| crate::correlation::is_game_like(x, None))
            .find_map(|x| hoard_manifest::ludusavi::title_for_exe(x).map(|t| (x.to_string(), t)))
            .filter(|(_, t)| canon_token(t).len() >= MIN_IDENTITY_TOKEN_LEN)
            .expect("the manifest names some executable");
        let path = PathBuf::from("/home/u/Games/zzqx").join(&exe);
        let want = canon_token(title);
        let cands = identity_candidates_for(&exe.to_lowercase(), Some(&path));
        assert!(cands.contains(&want), "{exe} -> {title}: {cands:?}");
    }

    #[test]
    fn generic_identity_ignores_unrelated_process() {
        // An unrelated process does not produce the game's token.
        let cands =
            process_identity_candidates("firefox", Some(Path::new("/usr/lib/firefox/firefox")));
        assert!(!cands.contains(&"stellaris".to_string()));
    }

    #[test]
    fn generic_and_profile_tokens_are_vetoed() {
        // The real jul-2026 case: a save ended up tracked with its slug set to the
        // Windows username. The username is a path component of EVERY exe in the
        // profile, so any app fired "you are playing". Plumbing tokens cannot be
        // identity, for either a game or a process.
        for t in [
            "users",
            "appdata",
            "roaming",
            "locallow",
            "savedgames",
            "games",
        ] {
            assert!(is_generic_identity_token(t), "{t} should be vetoed");
        }
        assert!(!is_generic_identity_token("eldenring"));
        assert!(!is_generic_identity_token("mousepiforhire"));
        // On the game's side: a degenerate slug produces no tokens...
        assert!(game_identity_tokens("games", "Saved Games").is_empty());
        // ...and on the process's side, the profile's components do not come out as
        // candidates (the exe and its install folder do). A path with the native
        // separator: the components are only extracted that way.
        let cands = process_identity_candidates(
            "game.exe",
            Some(Path::new("/Users/bob/AppData/Roaming/GSE Saves/game.exe")),
        );
        assert!(!cands
            .iter()
            .any(|c| c == "users" || c == "appdata" || c == "roaming"));
        assert!(cands.contains(&"gsesaves".to_string()));
        // An ordinary game keeps its identity through its install folder.
        let cands = process_identity_candidates(
            "witcher3",
            Some(Path::new(
                "/games/GOG Games/The Witcher 3 Wild Hunt/bin/x64/witcher3.exe",
            )),
        );
        assert!(cands.contains(&canon_token("the-witcher-3-wild-hunt")));
    }

    /// Same poisoning, handheld flavour (report ago-2026, Linux handheld): a
    /// save minted from an emulator front-end's `~/Emulation/storage` tree got
    /// the slug `storage`, and on an image-based distro every containerised
    /// process runs out of `…/containers/storage/overlay/<hash>/merged/…`, so
    /// that slug matched a path component of half the process table as a STRONG
    /// signal. The game was "running" forever and nothing could close it.
    #[test]
    fn handheld_plumbing_tokens_are_vetoed() {
        for t in ["storage", "emulation", "roms", "containers", "overlay"] {
            assert!(is_generic_identity_token(t), "{t} should be vetoed");
        }
        // Game side: no tokens at all, so no process can "run" it.
        assert!(game_identity_tokens("storage", "storage").is_empty());
        // Process side: a binary inside a container contributes neither
        // "storage" nor the rest of the overlay plumbing as an identity.
        let cands = process_identity_candidates(
            "gnome-shell",
            Some(Path::new(
                "/var/lib/containers/storage/overlay/2f9a1b/merged/usr/bin/gnome-shell",
            )),
        );
        assert!(
            !cands
                .iter()
                .any(|c| c == "storage" || c == "containers" || c == "overlay" || c == "merged"),
            "container plumbing can't be an identity: {cands:?}"
        );
        // And a real game under the same root keeps its own.
        let cands = process_identity_candidates(
            "hollow_knight",
            Some(Path::new(
                "/home/deck/Emulation/roms/Hollow Knight/hollow_knight.x86_64",
            )),
        );
        assert!(cands.contains(&canon_token("hollow-knight")));
    }

    #[test]
    fn config_defaults_are_sane() {
        let c = AgentConfig::default();
        assert!(c.debounce_secs >= 5, "too eager");
        assert!(c.debounce_secs <= 120, "too sleepy");
        assert!(c.poll_secs >= 1);
        assert!(c.max_retries >= 1);
    }

    /// ADR 0021 D.12: the engine observes the cloud itself, but a healthy client saves
    /// it the trip. While the feed is recent, no query of its own fires. That is what
    /// keeps the cost at ONE manifest per interval rather than two.
    #[test]
    fn self_observation_is_suppressed_by_a_live_feed_and_paced_when_blind() {
        let t0 = OffsetDateTime::UNIX_EPOCH;
        let secs = |n: i64| t0 + Duration::from_secs(n as u64);
        let due = kernel::reconcile::CLOUD_SELF_OBSERVE_AFTER_SECS;

        // A cold start: with no feed and no attempts, it observes now (the engine does
        // not wait to be spoon-fed).
        let mut heads = CloudHeads::new(t0);
        assert!(heads.due_for_self_observation(t0));

        // With a freshly arrived feed (a live poller) there is nothing to fetch...
        heads.feed(HashMap::new(), None, None, secs(10));
        assert!(!heads.due_for_self_observation(secs(10 + due - 1)));
        // ...until that feed gets old: the poller went quiet and the engine covers the
        // gap on its own.
        assert!(heads.due_for_self_observation(secs(10 + due)));

        // An attempt of its own that brought no heads (network down, a 401) paces it:
        // one retry per deadline, not one per two-second tick.
        heads.last_attempt_at = Some(secs(100));
        assert!(!heads.due_for_self_observation(secs(101)));
        assert!(heads.due_for_self_observation(secs(100 + due)));

        // Self-hosted still observes (`GET /v1/saves`). A live feed still
        // suppresses the extra GET until it goes stale.
        heads.is_cloud = Some(false);
        heads.last_attempt_at = Some(secs(100));
        heads.as_of = Some(secs(100));
        assert!(!heads.due_for_self_observation(secs(101)));
        assert!(heads.due_for_self_observation(secs(100 + due)));
    }

    #[test]
    fn merge_version_does_not_wipe_or_regress() {
        let t0 = OffsetDateTime::UNIX_EPOCH;
        let mut heads = CloudHeads::new(t0);
        heads.feed(
            HashMap::from([("a".into(), 2), ("b".into(), 1)]),
            None,
            None,
            t0,
        );
        let as_of = heads.as_of;
        heads.merge_version("b".into(), 4);
        heads.merge_version("b".into(), 3); // older must not regress
        heads.merge_version("c".into(), 1);
        assert_eq!(heads.versions.get("a"), Some(&2));
        assert_eq!(heads.versions.get("b"), Some(&4));
        assert_eq!(heads.versions.get("c"), Some(&1));
        assert_eq!(heads.as_of, as_of, "SSE merge must not suppress list_saves");
    }

    /// ADR 0021 D.11: the startup allowance's anchor only exists when there is a cloud
    /// to observe. With no resolved context nothing is claimed: declaring blindness
    /// without knowing whether there is a cloud would be inventing a fault.
    #[test]
    fn expected_since_is_anchored_only_in_cloud_context() {
        let t0 = OffsetDateTime::UNIX_EPOCH;
        let mut heads = CloudHeads::new(t0);
        assert_eq!(heads.expected_since(), None, "contexto sin resolver");

        heads.is_cloud = Some(false);
        assert_eq!(heads.expected_since(), None, "self-hosted: no hay feed");

        heads.is_cloud = Some(true);
        assert_eq!(
            heads.expected_since(),
            Some(t0),
            "cloud: the countdown runs from the moment the engine started"
        );
    }

    #[test]
    fn a_shared_process_needs_a_write_in_this_saves_own_folder() {
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::hours(10);

        // The emulator starts and nobody has saved yet: no title counts as playing.
        // This is the case that avoids inventing hours in the nine saves nobody is
        // touching.
        assert!(!shared_process_is_corroborated(None, now));

        // The title that has just saved does.
        assert!(shared_process_is_corroborated(
            Some(now - time::Duration::minutes(1)),
            now
        ));

        // Y sigue contando entre autoguardados espaciados.
        assert!(shared_process_is_corroborated(
            Some(now - time::Duration::minutes(25)),
            now
        ));

        // But a save touched this morning does not slip into the current session just
        // because the emulator is open.
        assert!(!shared_process_is_corroborated(
            Some(now - time::Duration::hours(3)),
            now
        ));
    }

    #[test]
    fn probe_seeds_baseline_then_reports_writes() {
        let dir = tempfile::tempdir().unwrap();
        let cand = dir.path().to_path_buf();
        std::fs::write(cand.join("save1.zip"), b"a").unwrap();

        let mut probes: HashMap<PathBuf, Option<std::time::SystemTime>> = HashMap::new();
        probes.insert(cand.clone(), None);

        // The first tick only seeds the baseline and reports nothing.
        assert!(probe_detect_writes(&mut probes).is_empty());
        assert!(probes[&cand].is_some());

        // A later write (a greater mtime) is reported.
        let later = std::time::SystemTime::now() + Duration::from_secs(120);
        filetime::set_file_mtime(
            cand.join("save1.zip"),
            filetime::FileTime::from_system_time(later),
        )
        .unwrap();
        let written = probe_detect_writes(&mut probes);
        assert_eq!(written, vec![cand.clone()]);

        // Sin nuevos cambios: silencio.
        assert!(probe_detect_writes(&mut probes).is_empty());
    }

    // The `accept_correlation_signals` tests (the D.4 corpus phantom-hours regression
    // included) moved with the function into the leaf kernel:
    // `hoard_core::kernel::correlation::tests`.

    /// A slot in the state a freshly added save has: nothing pending, nothing
    /// scheduled, no burst.
    fn test_slot(save: WatchedSave) -> SaveSlot {
        SaveSlot {
            save,
            watcher: None,
            watcher_rearm_at: None,
            pending: None,
            burst_since: None,
            burst_backups: 0,
            is_running: false,
            weak_session: false,
            strong_since: None,
            last_running_seen: None,
            running_since: None,
            has_pending: false,
            last_fs_event_at: None,
            last_restore_at: None,
            next_scheduled_backup_at: None,
            debounce_until: None,
            first_pending_event_at: None,
            last_backup_at: None,
            in_flight: None,
            next_backup_at: None,
            next_restore_at: None,
            restore_failures: kernel::RestoreFailures::default(),
            drive_offline: false,
            folder_watch: FolderWatch::default(),
            backup_conflict: kernel::ConflictStall::default(),
            failure_backoff_until: None,
            manual_lifts: kernel::ManualLifts::default(),
            last_set_hash: None,
            synced_fingerprint: None,
            last_l0_mtime: None,
            needs_l1: false,
            manual_requested: false,
            pending_op_result: None,
            pending_upload_landed: None,
            last_restore_error: None,
            last_conflict_error: None,
            known_version: None,
            pull_pending: false,
            deferred_notified: false,
            held_until: None,
            adopted_head: None,
            mirror: SlotMirror::default(),
        }
    }

    fn tracked(save_id: &str, game_slug: &str, label: &str) -> WatchedSave {
        WatchedSave {
            save_id: save_id.into(),
            game_slug: game_slug.into(),
            display_name: game_slug.into(),
            label: label.into(),
            local_path: PathBuf::from("/tmp/saves/x"),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        }
    }

    fn heads_with(rows: &[(&str, &str, &str, i64)]) -> CloudHeads {
        let mut versions = HashMap::new();
        let mut aliases = HashMap::new();
        for (id, slug, label, v) in rows {
            versions.insert((*id).to_string(), *v);
            aliases.insert(
                ((*slug).to_string(), (*label).to_string()),
                (*id).to_string(),
            );
        }
        let mut heads = CloudHeads::new(OffsetDateTime::UNIX_EPOCH);
        heads.feed(
            versions,
            Some(aliases),
            None,
            OffsetDateTime::UNIX_EPOCH + Duration::from_secs(1),
        );
        heads
    }

    /// A session seen only through correlation may be a background process, so
    /// "back up when the game closes" does not hold the save for it.
    #[test]
    fn a_correlation_only_session_does_not_hold_the_backup() {
        let config = AgentConfig {
            backup_on_close: true,
            ..AgentConfig::default()
        };
        let now = OffsetDateTime::now_utc();
        let mut slot = test_slot(tracked("s1", "factorio", "main"));
        slot.is_running = true;
        slot.weak_session = true;
        assert!(!state_from_slot(&slot, &config, now).backup_on_close);

        slot.weak_session = false;
        assert!(state_from_slot(&slot, &config, now).backup_on_close);
    }

    /// A save whose local id the cloud has never seen must still read its own
    /// head. This is the whole aug-2026 failure in one assertion: the lookup
    /// missed, `cloud_version` came back `None`, and a row fourteen versions
    /// behind was reported as converged, while every upload it tried was
    /// rejected as non-fast-forward by the row it couldn't see.
    #[test]
    fn a_drifted_local_id_still_reads_its_cloud_head() {
        let heads = heads_with(&[("cloud-side", "factorio", "main", 284)]);
        let save = tracked("local-only", "factorio", "main");
        assert_eq!(heads.cloud_id_for(&save), "cloud-side");
        assert_eq!(heads.version_for(&save), Some(284));
    }

    /// `hoard restore` names the save by the id the server knows. A hold sent
    /// with it has to land on this machine's slot even when the two ids
    /// drifted apart, or the restore would run unheld without anybody knowing.
    #[test]
    fn a_hold_finds_the_slot_by_either_id() {
        let heads = heads_with(&[("cloud-side", "factorio", "main", 3)]);
        let mut slots = HashMap::new();
        slots.insert(
            "local-only".to_string(),
            test_slot(tracked("local-only", "factorio", "main")),
        );
        assert_eq!(
            held_slot_id(&slots, &heads, "local-only").as_deref(),
            Some("local-only")
        );
        assert_eq!(
            held_slot_id(&slots, &heads, "cloud-side").as_deref(),
            Some("local-only")
        );
        assert_eq!(held_slot_id(&slots, &heads, "someone-else"), None);
    }

    /// 29-12-2026: Factorio opened beside Rust, the next sweep missed it, and it was
    /// "closed" four seconds in. One sweep that misses a game is not its end, whatever
    /// else is open, and neither is two folders of it two games.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_missed_sweep_does_not_close_a_game_beside_another() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("hoardrusttest");
        // Not `sleep`: where coreutils is one binary, it answers to its name only. And
        // copied by `cp`, not from here: a process another test starts meanwhile gets
        // this one's open files, and Linux runs nothing that is still open for writing.
        let copied = std::process::Command::new("cp")
            .arg("/bin/sh")
            .arg(&exe)
            .status()
            .unwrap();
        assert!(copied.success());
        let mut child = std::process::Command::new(&exe)
            .args(["-c", "read _"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();

        let mut slots = HashMap::new();
        for id in ["rust-a", "rust-b"] {
            let mut save = tracked(id, "rust", id);
            save.processes = vec!["hoardrusttest".into()];
            slots.insert(id.to_string(), test_slot(save));
        }
        for (id, seen_ago) in [("factorio", 2), ("gone", 7)] {
            let mut slot = test_slot(tracked(id, id, "main"));
            slot.is_running = true;
            slot.last_running_seen = TokioInstant::now().checked_sub(Duration::from_secs(seen_ago));
            slots.insert(id.to_string(), slot);
        }

        let (tx, mut rx) = mpsc::channel(64);
        let mut playtime = crate::playtime::PlaytimeStore::default();
        process_poll(
            &mut System::new(),
            &mut slots,
            &tx,
            &AgentConfig::default(),
            &mut playtime,
            None,
            &mut HashSet::new(),
            &mut Default::default(),
            None,
            &Default::default(),
            &mut Default::default(),
            &mut HashSet::new(),
            &mut HashMap::new(),
        );
        let _ = child.kill();
        let _ = child.wait();

        assert!(slots["rust-a"].is_running && slots["rust-b"].is_running);
        assert!(slots["factorio"].is_running);
        assert!(!slots["gone"].is_running);
        let mut stopped = vec![];
        while let Ok(ev) = rx.try_recv() {
            if let AgentEvent::GameStopped { save_id, .. } = ev {
                stopped.push(save_id);
            }
        }
        assert_eq!(stopped, ["gone"]);
        assert_eq!(playtime.live_games(), ["factorio", "rust"]);
    }

    /// Rust open and seen for sure, and a second game known only by the process that
    /// writes its folder.
    #[test]
    fn a_doubtful_game_counts_beside_another_once_it_writes() {
        let now = OffsetDateTime::now_utc();
        let ago = |mins: i64| Some(now - time::Duration::minutes(mins));
        let mut rust = test_slot(tracked("rust", "rust", "main"));
        rust.save.track_only = true;
        rust.strong_since = ago(60);
        let second = test_slot(tracked("second", "second", "main"));
        let mut slots = HashMap::from([("rust".to_string(), rust), ("second".to_string(), second)]);
        let alone = HashSet::new();
        let beside = HashSet::from(["rust".to_string()]);

        assert!(weak_signal_stands(&slots, &alone, "second", now));
        assert!(!weak_signal_stands(&slots, &alone, "gone", now));
        for (wrote, stands) in [
            (None, false),
            // Closed before Rust opened: the phantom this is here for.
            (ago(61), false),
            (ago(59), false),
            (ago(31), false),
            (ago(29), true),
            (ago(0), true),
        ] {
            slots.get_mut("second").unwrap().last_fs_event_at = wrote;
            assert_eq!(
                weak_signal_stands(&slots, &beside, "second", now),
                stands,
                "{wrote:?}"
            );
        }
        // Rust has only just opened: nothing written before it vouches for anything.
        slots.get_mut("second").unwrap().last_fs_event_at = ago(5);
        slots.get_mut("rust").unwrap().strong_since = ago(1);
        assert!(!weak_signal_stands(&slots, &beside, "second", now));
        // Another folder of the game that is open for sure.
        slots.get_mut("second").unwrap().save.game_slug = "rust".into();
        assert!(weak_signal_stands(&slots, &beside, "second", now));
    }

    /// What the slot owes once an upload of `sent` is over: whether it still has
    /// something to upload, and what the reducer does with it past the debounce.
    fn owed_after_upload(
        dir: &Path,
        sent: &str,
        committed: bool,
        written_meanwhile: bool,
    ) -> (bool, Vec<kernel::Decision>) {
        let mut save = tracked("s1", "fake-game", "main");
        save.local_path = dir.to_path_buf();
        let mut slot = test_slot(save);
        let now = OffsetDateTime::now_utc();
        slot.has_pending = true;
        slot.in_flight = Some(kernel::Op::Backup);
        slot.first_pending_event_at = written_meanwhile.then_some(now);
        // Every tick of the upload has looked at the folder's own date.
        slot.last_l0_mtime = folder_own_mtime(dir);
        let config = AgentConfig {
            min_snapshot_interval_secs: 0,
            ..AgentConfig::default()
        };
        let done = BackupDone {
            save_id: "s1".into(),
            new_set_hash: Some(sent.to_string()),
            committed,
            version_num: committed.then_some(2),
            landed: false,
        };
        upload_finished(&mut slot, &done, &config, now);
        assert!(slot.first_pending_event_at.is_none());

        let heads = heads_with(&[("s1", "fake-game", "main", 2)]);
        let mut tick = |now| {
            let obs = observe_slot(&mut slot, &heads, &config);
            let state = state_from_slot(&slot, &config, now);
            let (next, decisions) =
                kernel::reconcile::reconcile(&state, &obs, kernel::World { now, seed: 0 });
            apply_state_to_slot(&mut slot, next);
            (slot.has_pending, decisions)
        };
        let (owed, first) = tick(now);
        assert!(
            first.iter().all(|d| d.action().is_none()),
            "never before the debounce: {first:?}"
        );
        (
            owed,
            tick(now + Duration::from_secs(config.debounce_secs + 1)).1,
        )
    }

    fn uploads(decisions: &[kernel::Decision]) -> bool {
        decisions
            .iter()
            .any(|d| d.action() == Some(&kernel::Action::Backup))
    }

    #[test]
    fn a_save_written_during_its_upload_goes_up_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("_autosave2.zip");
        std::fs::write(&file, b"the one that went up").unwrap();
        let filter = crate::backup::SourceFilter::for_slug("fake-game");
        let files = crate::backup::walk_source(dir.path(), &filter).unwrap();
        let sent = format!("{}:c", crate::backup::compute_set_signature(&files));

        let (owed, then) = owed_after_upload(dir.path(), &sent, true, true);
        assert!(
            !owed && !uploads(&then),
            "the folder is what went up: {then:?}"
        );

        std::fs::write(&file, b"finished while the other one was going up").unwrap();
        // With or without its fs event: the watcher may be a moment behind.
        for event in [true, false] {
            let (owed, then) = owed_after_upload(dir.path(), &sent, true, event);
            assert!(owed && uploads(&then), "event {event}: {then:?}");
        }
    }

    /// A version that left a file out never matches the folder. Asking again on
    /// that alone would never end while the file stays unreadable.
    #[test]
    fn a_partial_upload_is_followed_up_only_after_a_write() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("slot1.sav"), b"progress").unwrap();

        let (owed, then) = owed_after_upload(dir.path(), "partial:c", true, true);
        assert!(owed && uploads(&then), "{then:?}");
        let (owed, then) = owed_after_upload(dir.path(), "partial:c", true, false);
        assert!(!owed && !uploads(&then), "{then:?}");
        // The follow-up found the same bytes: that is the end of it.
        let (owed, then) = owed_after_upload(dir.path(), "partial:c", false, false);
        assert!(!owed && !uploads(&then), "{then:?}");
    }

    /// The History dialog's restore, end to end through the shell and the
    /// reducer: the hold finds the daemon's upload still running and says so,
    /// the upload finishes during the hold (at v5, while the dialog's own safety
    /// copy took the head to v6), and letting go with that head makes the
    /// restored folder the next version on top of v6 instead of a local change
    /// that a pull of v6 then merges away.
    #[test]
    fn a_restore_letting_go_hands_its_head_to_the_next_tick() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("slot1.sav"), b"the restored version").unwrap();
        let mut save = tracked("s1", "fake-game", "main");
        save.local_path = dir.path().to_path_buf();
        let mut heads = heads_with(&[("s1", "fake-game", "main", 6)]);
        let mut slot = test_slot(save);
        slot.known_version = Some(4);
        slot.synced_fingerprint = Some(1);
        slot.in_flight = Some(kernel::Op::Backup);
        let mut slots = HashMap::new();
        slots.insert("s1".to_string(), slot);
        let now = TokioInstant::now();

        assert_eq!(
            apply_hold(&mut slots, &mut heads, "s1", 120, None, now),
            HoldState::Busy
        );
        slots.get_mut("s1").unwrap().pending_op_result = Some(kernel::OpResult::Ok {
            version: Some(5),
            fingerprint: Some(1),
            wrote: true,
        });
        assert_eq!(
            apply_hold(&mut slots, &mut heads, "s1", 120, None, now),
            HoldState::Held
        );
        assert_eq!(
            apply_hold(&mut slots, &mut heads, "someone-else", 120, None, now),
            HoldState::NotWatched
        );
        assert_eq!(
            apply_hold(&mut slots, &mut heads, "s1", 0, Some(6), now),
            HoldState::Released
        );

        let config = AgentConfig {
            min_snapshot_interval_secs: 0,
            ..AgentConfig::default()
        };
        let slot = slots.get_mut("s1").unwrap();
        assert!(slot.held_until.is_none());
        let obs = observe_slot(slot, &heads, &config);
        assert_eq!(obs.adopted_head, Some(6));
        let wall = OffsetDateTime::now_utc();
        let state = state_from_slot(slot, &config, wall);
        let (next, decisions) =
            kernel::reconcile::reconcile(&state, &obs, kernel::World { now: wall, seed: 0 });
        assert_eq!(next.known_version, Some(6));
        assert!(
            decisions
                .iter()
                .any(|d| d.action() == Some(&kernel::Action::Backup)),
            "the restored folder goes up on v6: {decisions:?}"
        );
    }

    /// The release names a head the engine's cache hasn't seen yet: the dialog's
    /// safety copy, made a second ago, with nothing pushing it here in
    /// "everything by hand". Left alone, the cache kept pairing the old head with
    /// its digest, and restoring that very version read as "already uploaded".
    #[test]
    fn a_release_retires_the_digest_of_the_head_it_replaced() {
        let mut heads = CloudHeads::new(OffsetDateTime::UNIX_EPOCH);
        heads.feed(
            HashMap::from([("s1".to_string(), 2581)]),
            None,
            Some(HashMap::from([(
                "s1".to_string(),
                ServerHead {
                    version_num: 2581,
                    digest: "digest-of-2581".to_string(),
                },
            )])),
            OffsetDateTime::UNIX_EPOCH + Duration::from_secs(1),
        );
        let save = tracked("s1", "factorio", "main");
        let mut slot = test_slot(save.clone());
        slot.known_version = Some(2502);
        let mut slots = HashMap::from([("s1".to_string(), slot)]);
        let now = TokioInstant::now();
        assert_eq!(
            heads.head_for(&save, None).map(|h| h.version_num),
            Some(2581)
        );

        apply_hold(&mut slots, &mut heads, "s1", 120, None, now);
        apply_hold(&mut slots, &mut heads, "s1", 0, Some(2582), now);

        assert_eq!(heads.version_for(&save), Some(2582));
        assert!(
            heads.head_for(&save, None).is_none(),
            "the digest of 2581 must not pass for the head any more"
        );
    }

    /// A folder with the restored version in it and a temp dir that owns it.
    /// The slot last synced exactly that content at v7, so the restore went back
    /// to the last copy, and the safety copy of what it threw away is v8.
    fn restored_to_the_last_sync() -> (tempfile::TempDir, HashMap<String, SaveSlot>, CloudHeads) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("slot1.sav"), b"the last synced copy").unwrap();
        let mut save = tracked("s1", "fake-game", "main");
        save.local_path = dir.path().to_path_buf();
        let mut slot = test_slot(save);
        slot.known_version = Some(7);
        slot.synced_fingerprint = observe_local_fingerprint(dir.path(), "fake-game");
        slot.last_set_hash = Some("set-hash-of-7".to_string());
        let mut slots = HashMap::from([("s1".to_string(), slot)]);
        let mut heads = heads_with(&[("s1", "fake-game", "main", 7)]);
        let now = TokioInstant::now();
        apply_hold(&mut slots, &mut heads, "s1", 120, None, now);
        apply_hold(&mut slots, &mut heads, "s1", 0, Some(8), now);
        (dir, slots, heads)
    }

    fn decide(
        slot: &mut SaveSlot,
        heads: &CloudHeads,
        config: &AgentConfig,
    ) -> Vec<kernel::Decision> {
        let obs = observe_slot(slot, heads, config);
        let wall = OffsetDateTime::now_utc();
        let state = state_from_slot(slot, config, wall);
        let (next, decisions) =
            kernel::reconcile::reconcile(&state, &obs, kernel::World { now: wall, seed: 0 });
        assert_eq!(next.known_version, Some(8));
        apply_state_to_slot(slot, next);
        decisions
    }

    /// Going back to the last copy to throw away what changed since: the
    /// restored folder matches what this machine last synced, so judged against
    /// that it never went up, and the head stayed the safety copy of the very
    /// changes the user threw away, for every other device to pull.
    #[test]
    fn a_restore_back_to_the_last_sync_still_goes_up_on_the_new_head() {
        let (_dir, mut slots, heads) = restored_to_the_last_sync();
        let slot = slots.get_mut("s1").unwrap();
        assert!(slot.last_set_hash.is_none());
        let config = AgentConfig {
            min_snapshot_interval_secs: 0,
            ..AgentConfig::default()
        };
        let decisions = decide(slot, &heads, &config);
        assert!(
            decisions
                .iter()
                .any(|d| d.action() == Some(&kernel::Action::Backup)),
            "the restored folder goes up on v8: {decisions:?}"
        );
    }

    /// The same by hand: it waits for the user, and the History dialog's own
    /// "back up now" is what sends it.
    #[test]
    fn by_hand_the_restore_back_to_the_last_sync_goes_up_when_asked() {
        let (_dir, mut slots, heads) = restored_to_the_last_sync();
        let slot = slots.get_mut("s1").unwrap();
        let config = AgentConfig {
            min_snapshot_interval_secs: 0,
            manual_only: true,
            ..AgentConfig::default()
        };
        let decisions = decide(slot, &heads, &config);
        assert!(
            decisions.iter().any(|d| matches!(
                d,
                kernel::Decision::Hold { reason } if *reason == kernel::reconcile::HOLD_BACKUP_MANUAL
            )),
            "nothing goes up on its own by hand: {decisions:?}"
        );
        slot.manual_requested = true;
        let decisions = decide(slot, &heads, &config);
        assert!(
            decisions
                .iter()
                .any(|d| d.action() == Some(&kernel::Action::Backup)),
            "asked for, the restored folder goes up on v8: {decisions:?}"
        );
    }

    /// Restoring the head this machine already had (no safety copy, nobody else
    /// pushed) keeps what was synced: no hashing the whole folder again, and no
    /// duplicate version where D.8.3 can't tell.
    #[test]
    fn a_release_on_the_head_it_already_had_keeps_what_was_synced() {
        let mut heads = heads_with(&[("s1", "factorio", "main", 7)]);
        let mut slot = test_slot(tracked("s1", "factorio", "main"));
        slot.known_version = Some(7);
        slot.synced_fingerprint = Some(42);
        slot.last_set_hash = Some("set-hash-of-7".to_string());
        let mut slots = HashMap::from([("s1".to_string(), slot)]);

        apply_hold(
            &mut slots,
            &mut heads,
            "s1",
            0,
            Some(7),
            TokioInstant::now(),
        );

        let slot = &slots["s1"];
        assert_eq!(slot.synced_fingerprint, Some(42));
        assert_eq!(slot.last_set_hash.as_deref(), Some("set-hash-of-7"));
    }

    /// The id still wins when the cloud knows it, alias or no alias.
    #[test]
    fn a_known_local_id_is_used_as_is() {
        let heads = heads_with(&[
            ("mine", "factorio", "main", 7),
            ("theirs", "factorio", "2 · slot", 99),
        ]);
        let save = tracked("mine", "factorio", "main");
        assert_eq!(heads.cloud_id_for(&save), "mine");
        assert_eq!(heads.version_for(&save), Some(7));
    }

    /// An alias left over from an older feed points at a row this pass doesn't
    /// carry (deleted server-side, or a manifest that came back partial).
    /// Believing it would hand the reducer another save's version.
    #[test]
    fn an_alias_for_a_row_thats_gone_is_ignored() {
        let mut heads = heads_with(&[("cloud-side", "factorio", "main", 284)]);
        // A later feed without that row, and without names: the aliases stay.
        heads.feed(
            HashMap::new(),
            None,
            None,
            OffsetDateTime::UNIX_EPOCH + Duration::from_secs(2),
        );
        let save = tracked("local-only", "factorio", "main");
        assert_eq!(heads.cloud_id_for(&save), "local-only");
        assert_eq!(heads.version_for(&save), None);
    }

    /// Genuinely absent from the cloud stays absent. The fallback resolves an
    /// id; it never invents a head, because "blind" and "converged" have to
    /// stay distinguishable (ADR 0021 D.10).
    #[test]
    fn a_save_the_cloud_doesnt_have_reads_as_absent() {
        let heads = heads_with(&[("cloud-side", "stellaris", "main", 4)]);
        let save = tracked("local-only", "factorio", "main");
        assert_eq!(heads.version_for(&save), None);
    }

    /// The digest is only trusted when it belongs to the version that is head
    /// *now*, and that check has to happen after the id is resolved: a digest
    /// looked up under the local id would simply never be found.
    #[test]
    fn the_head_digest_follows_the_resolved_id() {
        let mut heads = heads_with(&[("cloud-side", "factorio", "main", 284)]);
        heads.digests.insert(
            "cloud-side".into(),
            ServerHead {
                version_num: 284,
                digest: "abc".into(),
            },
        );
        let save = tracked("local-only", "factorio", "main");
        assert_eq!(
            heads.head_for(&save, None).map(|h| h.digest.as_str()),
            Some("abc")
        );

        // A digest from an older version describes content that is no longer
        // head, so it is refused rather than used to skip a real upload.
        heads.digests.insert(
            "cloud-side".into(),
            ServerHead {
                version_num: 283,
                digest: "stale".into(),
            },
        );
        assert!(heads.head_for(&save, None).is_none());
    }

    /// v6 went up from here and the feed still says v5. The game puts back what v5
    /// held: matching it would settle on v5, and v6 would then land on top.
    #[test]
    fn a_head_behind_our_own_upload_is_not_trusted() {
        let manifest: crate::api::CloudManifest = serde_json::from_value(serde_json::json!({
            "saves": [{
                "save_id": "s1", "game_slug": "factorio", "label": "",
                "latest_version_num": 5, "latest_sha256": "abc",
                "updated_at": "2026-12-31T00:00:00Z",
            }],
        }))
        .expect("manifest");
        let feed = ManifestHeads::from(manifest);
        let mut heads = CloudHeads::new(OffsetDateTime::UNIX_EPOCH);
        heads.feed(
            feed.versions,
            Some(feed.aliases),
            Some(feed.digests),
            OffsetDateTime::UNIX_EPOCH,
        );

        let save = tracked("local-only", "factorio", "default");
        for known in [None, Some(4), Some(5)] {
            let head = heads.head_for(&save, known).expect("the poller's digest");
            assert_eq!((head.version_num, head.digest.as_str()), (5, "abc"));
        }
        assert!(heads.head_for(&save, Some(6)).is_none());
    }

    #[test]
    fn match_save_for_path_finds_exact_and_subpath() {
        let save = WatchedSave {
            save_id: "abc".into(),
            game_slug: "stardew-valley".into(),
            display_name: "Stardew Valley".into(),
            label: "main".into(),
            local_path: PathBuf::from("/tmp/saves/stardew"),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        };
        let mut slots = HashMap::new();
        slots.insert("abc".to_string(), test_slot(save));

        assert_eq!(
            match_save_for_path(&slots, Path::new("/tmp/saves/stardew")),
            Some("abc".into())
        );
        assert_eq!(
            match_save_for_path(&slots, Path::new("/tmp/saves/stardew/farm")),
            Some("abc".into())
        );
        assert_eq!(
            match_save_for_path(&slots, Path::new("/tmp/saves/other")),
            None
        );
    }

    /// The adaptive floor has to be *visible*. A fixed one was reverted for
    /// being invisible ("Hoard isn't picking up my changes"); a conditional one
    /// nobody can see fails the same way to fewer people. The wait lands in
    /// `next_scheduled_backup_at`, which the overlay's "next copy in Xs" reads,
    /// and is announced once, not on every one of the thirty ticks the floor
    /// spans.
    #[tokio::test(flavor = "current_thread")]
    async fn a_deferred_backup_shows_when_it_will_go_out() {
        let save = WatchedSave {
            save_id: "burst-1".into(),
            game_slug: "fake-game".into(),
            display_name: "Fake Game".into(),
            label: "main".into(),
            local_path: PathBuf::from("/tmp/saves/fake"),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        };
        let mut slots = HashMap::new();
        slots.insert("burst-1".to_string(), test_slot(save));
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(8);

        let now = OffsetDateTime::now_utc();
        let floor = now + time::Duration::seconds(60);

        // Nothing pending is the ordinary quiet state, not a queue.
        announce_backup_wait(&mut slots, "burst-1", Some(floor), now, &events_tx);
        assert!(slots["burst-1"].next_scheduled_backup_at.is_none());
        assert!(events_rx.try_recv().is_err());

        slots.get_mut("burst-1").unwrap().has_pending = true;
        announce_backup_wait(&mut slots, "burst-1", Some(floor), now, &events_tx);
        assert_eq!(slots["burst-1"].next_scheduled_backup_at, Some(floor));
        match events_rx.try_recv() {
            Ok(AgentEvent::BackupScheduled { delay_ms, .. }) => {
                assert!(
                    (59_000..=60_000).contains(&delay_ms),
                    "announced {delay_ms}ms, not the minute it is actually waiting"
                );
            }
            other => panic!("expected a scheduled backup, got {other:?}"),
        }

        // The reducer holds again on every tick; the feed must not.
        for i in 1..30 {
            let t = now + time::Duration::seconds(i * 2);
            announce_backup_wait(&mut slots, "burst-1", Some(floor), t, &events_tx);
        }
        assert!(
            events_rx.try_recv().is_err(),
            "re-announced the same wait, which is what flooded the feed with orphan rows"
        );
    }

    #[test]
    fn a_folder_is_gone_after_a_while_and_only_said_once() {
        let t0 = OffsetDateTime::UNIX_EPOCH;
        let at = |secs| t0 + time::Duration::seconds(secs);
        let mut watch = FolderWatch::default();
        assert!(!watch.look(false, false, false, at(0)));

        // A game that rebuilds its folder on the way in.
        assert!(!watch.look(true, false, false, at(10)));
        assert!(!watch.look(true, false, false, at(100)));
        assert!(!watch.look(false, false, false, at(110)));

        assert!(!watch.look(true, false, false, at(200)));
        assert!(!watch.look(true, false, false, at(319)));
        assert!(watch.look(true, false, false, at(320)));
        assert!(!watch.look(true, false, false, at(9000)));

        // Back, and gone again: that is news again.
        assert!(!watch.look(false, false, false, at(9010)));
        assert!(!watch.look(true, false, false, at(9020)));
        assert!(watch.look(true, false, false, at(9140)));
    }

    #[test]
    fn a_folder_on_its_way_back_or_never_there_is_not_gone() {
        let at = |secs| OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(secs);
        // A big restore takes longer than the wait.
        let mut restoring = FolderWatch::default();
        for secs in 0..600 {
            assert!(!restoring.look(true, true, true, at(secs)));
        }
        // Linked from the cloud, and the game not installed here yet.
        let mut never = FolderWatch::default();
        for secs in 0..600 {
            assert!(!never.look(true, false, false, at(secs)));
        }
        // Gone while the machine was off: it had versions, so it did exist.
        let mut before = FolderWatch::default();
        assert!(!before.look(true, false, true, at(0)));
        assert!(before.look(true, false, true, at(120)));
        assert!(!before.seen);
    }

    /// Two saves of a folder they share and one of its own go in one event, and a
    /// folder that is only empty is not gone.
    #[tokio::test(flavor = "current_thread")]
    async fn folders_gone_in_the_same_pass_are_one_event() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = tmp.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        let mut slots = HashMap::new();
        for (id, folder) in [("a", "gone-1"), ("b", "gone-2"), ("c", "empty")] {
            let mut save = tracked(id, "fake-game", "main");
            save.local_path = tmp.path().join(folder);
            let mut slot = test_slot(save);
            slot.known_version = Some(3);
            slot.folder_watch.gone_since =
                Some(OffsetDateTime::now_utc() - time::Duration::minutes(3));
            slots.insert(id.to_string(), slot);
        }
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(16);
        let (cmd_tx, _cmd_rx) = mpsc::channel::<AgentCommand>(16);
        let (done_tx, _done_rx) = mpsc::channel::<BackupDone>(16);
        let api = ApiClient::new("http://127.0.0.1:1", "fake").unwrap();
        let heads = heads_with(&[]);
        let config = AgentConfig::default();
        let mut told = Vec::new();
        for _ in 0..2 {
            reconcile_all(
                &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &heads,
            );
            while let Ok(event) = events_rx.try_recv() {
                if let AgentEvent::SaveFoldersMissing { saves } = event {
                    told.push(saves);
                }
            }
        }
        assert_eq!(told.len(), 1, "{told:?}");
        let mut ids: Vec<&str> = told[0].iter().map(|s| s.save_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a", "b"]);
        assert!(told[0].iter().all(|s| !s.just_now));
    }

    /// A write that leaves the folder as synced gets no backup, so nothing else
    /// closes the "backup in Ns" its debounce announced: the pill sat on "0s" for
    /// good after every restore on a self-hoster's Deck and desktop (Nov 2026).
    #[tokio::test(flavor = "current_thread")]
    async fn a_write_that_changes_nothing_closes_its_countdown() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("game.srm"), b"same bytes").unwrap();
        let save = WatchedSave {
            save_id: "settle-1".into(),
            game_slug: "fake-game".into(),
            display_name: "Fake Game".into(),
            label: "main".into(),
            local_path: tmp.path().to_path_buf(),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: Some(9),
            set_hash: None,
            track_only: false,
        };
        let now = OffsetDateTime::now_utc();
        let mut slot = test_slot(save);
        slot.synced_fingerprint = observe_local_fingerprint(tmp.path(), "fake-game");
        slot.known_version = Some(9);
        slot.has_pending = true;
        slot.needs_l1 = true;
        slot.next_scheduled_backup_at = Some(now - time::Duration::seconds(1));
        let mut slots = HashMap::new();
        slots.insert("settle-1".to_string(), slot);

        let api = ApiClient::new("http://127.0.0.1:1", "fake").unwrap();
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(8);
        let (cmd_tx, _cmd_rx) = mpsc::channel::<AgentCommand>(8);
        let (done_tx, _done_rx) = mpsc::channel::<BackupDone>(8);
        let config = AgentConfig::default();
        let heads = CloudHeads::new(now);

        reconcile_all(
            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &heads,
        );
        match events_rx.try_recv() {
            Ok(AgentEvent::BackupUnchanged { save_id }) => assert_eq!(save_id, "settle-1"),
            other => panic!("expected the countdown closed, got {other:?}"),
        }
        assert!(slots["settle-1"].next_scheduled_backup_at.is_none());
        assert!(slots["settle-1"].in_flight.is_none(), "nothing to upload");

        // Closed once: the next tick has nothing announced to close.
        reconcile_all(
            &mut slots, &api, &events_tx, &cmd_tx, &config, &done_tx, &heads,
        );
        assert!(events_rx.try_recv().is_err());
    }

    /// A Proton game that dies badly leaves its .exe defunct, keeping the name
    /// and exe path every strong matcher keys on. Nothing about a zombie says
    /// "the user is playing" (it can't write a save file) so it must never
    /// hold a slot `is_running`, which is what pinned the mid-session veto open
    /// and stranded cross-device updates on the Deck.
    #[test]
    fn defunct_processes_are_not_evidence_of_a_live_session() {
        assert!(is_defunct(ProcessStatus::Zombie), "exited, not yet reaped");
        assert!(is_defunct(ProcessStatus::Dead));

        assert!(!is_defunct(ProcessStatus::Run));
        assert!(!is_defunct(ProcessStatus::Sleep));
        // A Paradox game sitting in a menu burns no CPU and reads as Idle, which is
        // very much a live session.
        assert!(!is_defunct(ProcessStatus::Idle));
        // SIGSTOP'd (or suspended): it can resume and write at any moment.
        assert!(!is_defunct(ProcessStatus::Stop));
    }

    /// Pins the assumption `is_defunct` rests on: our minimal
    /// `proc_refresh_kind` really does populate `status()`, and a genuine
    /// unreaped child really does read as defunct through it. If sysinfo ever
    /// puts `status` behind a refresh flag, the zombie filter would silently
    /// go back to matching leftovers: this fails instead.
    #[cfg(target_os = "linux")]
    #[test]
    fn sysinfo_reports_an_unreaped_child_as_defunct() {
        // Exits immediately; we're its parent and don't reap until the end, so
        // it lingers in the process table exactly like Proton's leftovers.
        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("spawn a short-lived child");
        let pid = Pid::from_u32(child.id());
        let mut sys =
            System::new_with_specifics(RefreshKind::new().with_processes(proc_refresh_kind()));

        let mut saw_defunct = false;
        for _ in 0..50 {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, proc_refresh_kind());
            if let Some(p) = sys.process(pid) {
                if is_defunct(p.status()) {
                    saw_defunct = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let _ = child.wait();
        assert!(
            saw_defunct,
            "an unreaped exited child must read as defunct through the agent's refresh kind"
        );
    }

    /// An end-to-end integration of the inverted path (ADR 0021 Slice 2b): a save
    /// with no `processes` and no `steam_install_dir` (nothing matches) has to fire a
    /// backup when its folder is rewritten, with no game running. In the inverted
    /// model that is: the watcher armed in `handle_add`, an fs event marking
    /// `has_pending` and `needs_l1` and arming the debounce timer, a nudge,
    /// `reconcile_all`, and the reducer emitting `Backup` (has_pending plus diverging
    /// content), so `run_backup_with_retry` starts and emits `BackupStarted`.
    /// real empezando prueba el mismo invariante extremo-a-extremo, mejor.)
    #[tokio::test(flavor = "current_thread")]
    async fn fs_event_triggers_backup_without_game_running() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let save_path = tmp.path().to_path_buf();

        let api = ApiClient::new("http://127.0.0.1:1", "fake").expect("fake api client");
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(64);

        let save = WatchedSave {
            save_id: "watcher-bug-1".into(),
            game_slug: "fake-game".into(),
            display_name: "Fake Game".into(),
            label: "main".into(),
            local_path: save_path.clone(),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        };

        // Short debounce so the test completes well under the 10s timeout.
        let config = AgentConfig {
            debounce_secs: 1,
            poll_secs: 2,
            max_retries: 0,
            auto_restore: false,
            global_sync: false,
            conflict_root: None,
            conflict_retention_days: 14,
            min_snapshot_interval_secs: 0,
            backup_on_close: false,
            manual_only: false,
        };

        let (handle, task) = spawn(api, config, vec![save], events_tx);
        // Nothing goes up until the server has been heard from.
        handle
            .set_cloud_versions(ManifestHeads::default())
            .await
            .expect("feed the heads");

        // Give the agent a beat to register the save before we touch the
        // folder, or the fs event could land before `AddSave` is
        // processed.
        tokio::time::sleep(Duration::from_millis(500)).await;

        // Touch a file inside the watched directory.
        let mut f = std::fs::File::create(save_path.join("save.dat")).expect("create save file");
        f.write_all(b"hello").expect("write save file");
        f.sync_all().expect("sync save file");
        drop(f);

        // If the watcher didn't arm (the bug) or the reducer didn't emit the backup,
        // this times out.
        let started = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(evt) = events_rx.recv().await {
                if let AgentEvent::BackupStarted { save_id, .. } = evt {
                    return save_id;
                }
            }
            "<channel closed>".to_string()
        })
        .await;

        // Best-effort teardown before asserting so the task doesn't leak.
        let _ = handle.shutdown().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), task).await;

        let save_id = started.expect(
            "timed out waiting for BackupStarted: the fs event never reached the reducer as a backup",
        );
        assert_eq!(save_id, "watcher-bug-1");
    }

    /// "Everything by hand", end to end: the same rewrite as above announces
    /// nothing and uploads nothing, and the user's "back up now" still goes.
    #[tokio::test(flavor = "current_thread")]
    async fn manual_only_uploads_only_when_asked() {
        let tmp = tempfile::tempdir().expect("create tempdir");
        let save_path = tmp.path().to_path_buf();

        let api = ApiClient::new("http://127.0.0.1:1", "fake").expect("fake api client");
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(64);

        let save = WatchedSave {
            save_id: "manual-1".into(),
            game_slug: "fake-game".into(),
            display_name: "Fake Game".into(),
            label: "main".into(),
            local_path: save_path.clone(),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        };
        let config = AgentConfig {
            debounce_secs: 1,
            max_retries: 0,
            manual_only: true,
            ..AgentConfig::default()
        };
        let (handle, task) = spawn(api, config, vec![save], events_tx);
        tokio::time::sleep(Duration::from_millis(500)).await;

        write_file(&save_path.join("save.dat"), b"progress");

        // Twice the debounce and a poll tick: the automatic path would have
        // started by now (the test above waits for exactly this).
        let unasked = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(evt) = events_rx.recv().await {
                if matches!(
                    evt,
                    AgentEvent::BackupStarted { .. } | AgentEvent::BackupScheduled { .. }
                ) {
                    return Some(evt);
                }
            }
            None
        })
        .await;

        handle
            .backup_now("manual-1")
            .await
            .expect("ask for a backup");
        let asked = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(evt) = events_rx.recv().await {
                if let AgentEvent::BackupStarted { save_id, .. } = evt {
                    return save_id;
                }
            }
            "<channel closed>".to_string()
        })
        .await;

        let _ = handle.shutdown().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), task).await;

        assert!(
            !matches!(unasked, Ok(Some(_))),
            "moved without being asked: {unasked:?}"
        );
        assert_eq!(
            asked.expect("\"back up now\" never started a backup"),
            "manual-1"
        );
    }

    /// A backup that burns its whole retry budget used to leave the slot in a
    /// corner it could never climb out of: no `BackupDone` (correctly, since the
    /// changes never reached a version, so `has_pending` must stay set to keep
    /// restores off them), but also nothing that would ever try the upload
    /// again. `has_pending` is itself a mid-session veto, so the save could
    /// neither be pushed nor pulled until the user happened to write the folder
    /// again. The task must hand a retry back to the agent loop.
    #[tokio::test(flavor = "current_thread")]
    async fn exhausted_backup_retries_hand_back_a_retry_and_keep_changes_pending() {
        let tmp = tempfile::tempdir().unwrap();
        write_file(&tmp.path().join("save.dat"), b"unversioned progress");

        // Port 1 refuses instantly: a real failure, not a throttle or a 413.
        let api = ApiClient::new("http://127.0.0.1:1", "fake").expect("fake api client");
        let (events_tx, mut events_rx) = mpsc::channel::<AgentEvent>(64);
        let (done_tx, mut done_rx) = mpsc::channel::<BackupDone>(8);
        let (cmd_tx, mut cmd_rx) = mpsc::channel::<AgentCommand>(8);

        let save = WatchedSave {
            save_id: "wedged-1".into(),
            game_slug: "fake-game".into(),
            display_name: "Fake Game".into(),
            label: "main".into(),
            local_path: tmp.path().to_path_buf(),
            steam_install_dir: None,
            processes: vec![],
            shared_processes: false,
            policy: Default::default(),
            allow_device_local: None,
            known_version: None,
            set_hash: None,
            track_only: false,
        };

        // `max_retries: 0` → the first failure is already the last.
        run_backup_with_retry(
            api,
            save,
            None,
            None,
            None,
            VersionOrigin::Automatic,
            events_tx,
            done_tx,
            cmd_tx,
            0,
            false,
            None,
            14,
        )
        .await;

        let mut failed = false;
        while let Ok(ev) = events_rx.try_recv() {
            if let AgentEvent::BackupFailed { will_retry, .. } = ev {
                assert!(!will_retry, "the budget is spent");
                failed = true;
            }
        }
        assert!(failed, "a real failure must reach the feed");

        assert!(
            done_rx.try_recv().is_err(),
            "no BackupDone: clearing has_pending would let a restore overwrite \
             changes that were never versioned"
        );
        assert!(
            matches!(
                cmd_rx.try_recv(),
                Ok(AgentCommand::RetryBackupAfterFailure(id)) if id == "wedged-1"
            ),
            "the slot must get a retry path that doesn't depend on a new fs event"
        );
    }

    /// Helper for the diff-restore tests: write `contents` to `path`
    /// creating parent dirs as needed.
    fn write_file(path: &Path, contents: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }

    /// Source has A, B, C. Target has only A (identical to source). The
    /// diff restore copies B and C and leaves A alone.
    async fn restore_files_into(
        target: &Path,
        source: &Path,
        conflict_backup_dir: Option<&Path>,
        filter: &crate::backup::SourceFilter,
    ) -> Result<RestoreStats> {
        restore_files_into_with(target, source, &[], conflict_backup_dir, filter, false).await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_copies_missing_files() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"alpha");
        write_file(&source.join("b.dat"), b"beta");
        write_file(&source.join("nested/c.dat"), b"gamma");
        write_file(&target.join("a.dat"), b"alpha");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 2, "B and C should be copied");
        assert_eq!(stats.skipped, 1, "A is identical, skipped silently");
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_resolved_local, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(
            stats.bytes_restored,
            (b"beta".len() + b"gamma".len()) as u64
        );

        // Local A untouched.
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"alpha");
        // B and C now present locally with source contents.
        assert_eq!(std::fs::read(target.join("b.dat")).unwrap(), b"beta");
        assert_eq!(
            std::fs::read(target.join("nested/c.dat")).unwrap(),
            b"gamma"
        );
    }

    /// Local junk is not divergence. `disk_set_hash` does not count it (it comes
    /// from `walk_source`), so counting it here would mark `local_diverged` on every
    /// auto-restore of any game with a log, and the engine would repeat a whole walk
    /// and a whole content hash every time.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_ignores_junk_when_counting_local_only() {
        let dir = tempfile::tempdir().unwrap();
        let source = &dir.path().join("staging");
        let target = &dir.path().join("live");
        std::fs::create_dir_all(source).unwrap();
        std::fs::create_dir_all(target).unwrap();
        std::fs::write(source.join("slot1.sav"), b"partida").unwrap();
        std::fs::write(target.join("slot1.sav"), b"partida").unwrap();
        // Local only, and of the kind the backup never uploads.
        std::fs::write(target.join("Player.log"), b"log").unwrap();
        std::fs::write(target.join(".DS_Store"), b"junk").unwrap();

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(stats.target_only, 0, "la basura no es divergencia");

        // But config does count: it exists only locally until it is uploaded.
        std::fs::write(target.join("graphics.ini"), b"res=1080").unwrap();
        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(stats.target_only, 1, "the config does have to count");
    }

    /// Local-only files: a file present in the target but absent from the
    /// remote snapshot is left untouched and counted under `target_only`.
    /// This is the divergence signal the conflict/auto-restore path keys on
    /// to decide it must re-upload rather than settle: getting it wrong
    /// would silently drop local data, so pin the count explicitly.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_counts_local_only_files() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        // Remote snapshot has a.dat; target has the same a.dat plus two files
        // the snapshot knows nothing about (one nested).
        write_file(&source.join("a.dat"), b"alpha");
        write_file(&target.join("a.dat"), b"alpha");
        write_file(&target.join("local-only.sav"), b"unsynced");
        write_file(&target.join("nested/also-local.sav"), b"more");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 0, "a.dat is identical, nothing copied");
        assert_eq!(stats.skipped, 1, "a.dat skipped");
        assert_eq!(
            stats.target_only, 2,
            "two files exist locally but not in the snapshot"
        );
        assert_eq!(stats.conflicts_resolved_local, 0);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        // Local-only files are never deleted by a restore.
        assert_eq!(
            std::fs::read(target.join("local-only.sav")).unwrap(),
            b"unsynced"
        );
        assert_eq!(
            std::fs::read(target.join("nested/also-local.sav")).unwrap(),
            b"more"
        );
    }

    /// Mirror image: when the target is a strict subset of the snapshot
    /// (everything local also exists remotely), `target_only` is zero, and the
    /// signal that a purely-behind device can settle without re-uploading.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_no_local_only_when_target_is_subset() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"alpha");
        write_file(&source.join("sub/b.dat"), b"beta");
        // Target only has a.dat (subset); b.dat will be copied in.
        write_file(&target.join("a.dat"), b"alpha");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 1, "b.dat copied");
        assert_eq!(stats.skipped, 1, "a.dat identical");
        assert_eq!(stats.target_only, 0, "no file exists only locally");
    }

    /// Conflict case: A exists in both source and target but bytes differ.
    /// The local copy wins: bytes on disk stay as the target's version
    /// and the conflict is reported in stats.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_preserves_local_on_conflict() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"remote-version");
        write_file(&target.join("a.dat"), b"LOCAL-WORK");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 0, "nothing copied: A is a conflict");
        assert_eq!(stats.skipped, 0);
        // No conflict_backup_dir → fallback to "keep local" regardless of
        // mtime, accounted under `conflicts_resolved_local`.
        assert_eq!(stats.conflicts_resolved_local, 1);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(stats.bytes_restored, 0);
        // Local content preserved verbatim.
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"LOCAL-WORK");
    }

    /// Everything identical between source and target: zero restores, zero
    /// conflicts, just `skipped` accounting. The agent uses
    /// `restored == 0 && conflicts == 0` to keep the activity feed quiet.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_silent_when_all_identical() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"alpha");
        write_file(&source.join("sub/b.dat"), b"beta");
        write_file(&target.join("a.dat"), b"alpha");
        write_file(&target.join("sub/b.dat"), b"beta");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 0);
        assert_eq!(stats.skipped, 2);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_resolved_local, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(stats.bytes_restored, 0);
    }

    /// Empty target dir: every file in source gets copied, no conflicts.
    /// Mirrors the "agent boots, save folder was wiped" scenario.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_full_restore_when_target_empty() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"alpha");
        write_file(&source.join("b.dat"), b"beta-bytes");
        write_file(&source.join("deep/nested/c.dat"), b"gamma!");

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.restored, 3);
        assert_eq!(stats.skipped, 0);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_resolved_local, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(
            stats.bytes_restored,
            (b"alpha".len() + b"beta-bytes".len() + b"gamma!".len()) as u64
        );
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"alpha");
        assert_eq!(
            std::fs::read(target.join("deep/nested/c.dat")).unwrap(),
            b"gamma!"
        );
    }

    /// Helper: set both file mtimes deterministically so the mtime branch
    /// is exercised without relying on test runtime ordering.
    fn set_mtime(path: &Path, mtime: std::time::SystemTime) {
        let ft = filetime::FileTime::from_system_time(mtime);
        filetime::set_file_mtime(path, ft).expect("set mtime");
    }

    /// Remote newer than local + a conflict_backup_dir → remote wins. The
    /// previous local bytes land in `conflict_backup_dir/<rel>` before
    /// being overwritten by the staged remote version.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_remote_wins_when_remote_newer() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let backup_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();
        let backup = backup_tmp.path();

        write_file(&source.join("a.dat"), b"remote-new");
        write_file(&target.join("a.dat"), b"local-old");
        // local mtime = T-10s, remote mtime = T+10s (clearly newer).
        let now = std::time::SystemTime::now();
        set_mtime(&target.join("a.dat"), now - Duration::from_secs(10));
        set_mtime(&source.join("a.dat"), now + Duration::from_secs(10));

        let stats = restore_files_into(
            target,
            source,
            Some(backup),
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.conflicts_resolved_remote, 1);
        assert_eq!(stats.conflicts_backed_up, 1);
        assert_eq!(stats.conflicts_resolved_local, 0);
        assert_eq!(stats.restored, 0);
        assert_eq!(stats.bytes_restored, b"remote-new".len() as u64);
        // Target now has the remote version.
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"remote-new");
        // The previous local bytes were parked in the backup root.
        assert_eq!(std::fs::read(backup.join("a.dat")).unwrap(), b"local-old");
    }

    /// The same pull with the folder still as the last sync left it: the local
    /// file is a version the cloud keeps, so the remote replaces it and nothing
    /// is parked (Factorio's minute autosaves on another machine filled 11 GB
    /// of conflict copies with versions the history already had).
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_parks_nothing_when_local_is_already_in_the_cloud() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let backup_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();
        let backup = backup_tmp.path();

        write_file(&source.join("_autosave2.zip"), b"remote-new");
        write_file(&target.join("_autosave2.zip"), b"pulled-before");
        let now = std::time::SystemTime::now();
        set_mtime(
            &target.join("_autosave2.zip"),
            now - Duration::from_secs(60),
        );
        set_mtime(&source.join("_autosave2.zip"), now);

        let stats = restore_files_into_with(
            target,
            source,
            &[],
            Some(backup),
            &crate::backup::SourceFilter::default(),
            true,
        )
        .await
        .unwrap();

        assert_eq!(stats.conflicts_resolved_remote, 1);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(
            stats.files_written(),
            1,
            "an overwrite with no copy is a write"
        );
        assert_eq!(
            std::fs::read(target.join("_autosave2.zip")).unwrap(),
            b"remote-new"
        );
        assert_eq!(
            std::fs::read_dir(backup).unwrap().count(),
            0,
            "nothing parked"
        );
    }

    /// What the download left in place belongs to the version: identical is
    /// skipped, written since is news the version lacks, and gone stops the merge
    /// before it writes anything, for there is no copy to put back.
    #[tokio::test(flavor = "current_thread")]
    async fn files_left_in_place_are_looked_at_again_before_the_merge() {
        let tmp = tempfile::tempdir().unwrap();
        let (source, target) = (tmp.path().join("source"), tmp.path().join("target"));
        write_file(&source.join("_autosave2.zip"), b"remote");
        for name in ["old/base.zip", "_autosave1.zip"] {
            write_file(&target.join(name), b"held");
        }
        let held: Vec<_> = ["old/base.zip", "_autosave1.zip"]
            .iter()
            .map(|name| crate::restore::InPlace {
                rel: PathBuf::from(name),
                size: 4,
                seen: crate::restore::Seen::at(&target.join(name)),
            })
            .collect();
        let filter = crate::backup::SourceFilter::default();
        let merge = || restore_files_into_with(&target, &source, &held, None, &filter, true);

        let stats = merge().await.unwrap();
        assert_eq!((stats.restored, stats.skipped), (1, 2));
        assert_eq!((stats.conflicts_resolved_local, stats.target_only), (0, 0));

        write_file(&source.join("_autosave2.zip"), b"remote");
        write_file(&target.join("_autosave1.zip"), b"played meanwhile");
        let stats = merge().await.unwrap();
        assert_eq!(stats.conflicts_resolved_local, 1, "has to be uploaded");
        assert_eq!(
            std::fs::read(target.join("_autosave1.zip")).unwrap(),
            b"played meanwhile"
        );

        std::fs::remove_file(target.join("old/base.zip")).unwrap();
        write_file(&source.join("new.zip"), b"remote");
        let err = merge().await.unwrap_err();
        assert!(format!("{err:#}").contains("base.zip"), "{err:#}");
        assert!(!target.join("new.zip").exists(), "nothing written");
    }

    /// One file of two can't be written: the one that could goes back too, so the
    /// save is never half one version and half another.
    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn a_merge_that_fails_halfway_leaves_the_save_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (source, target, backup) = (
            tmp.path().join("source"),
            tmp.path().join("target"),
            tmp.path().join("backup"),
        );
        let old = std::time::SystemTime::now() - Duration::from_secs(600);
        for name in ["a.sav", "new.sav", "slots/b.sav"] {
            write_file(&source.join(name), b"from the cloud");
        }
        for name in ["a.sav", "slots/b.sav"] {
            write_file(&target.join(name), b"played here");
            set_mtime(&target.join(name), old);
        }
        let slots = target.join("slots");
        std::fs::set_permissions(&slots, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root writes anywhere, so there is nothing to see as root.
        if std::fs::write(slots.join("probe"), b"").is_ok() {
            return;
        }

        for local_in_cloud in [false, true] {
            // The first pass moved nothing it did not bring back, but the staged
            // files that were placed are gone from staging.
            for name in ["a.sav", "new.sav", "slots/b.sav"] {
                write_file(&source.join(name), b"from the cloud");
            }
            let err = restore_files_into_with(
                &target,
                &source,
                &[],
                Some(&backup),
                &crate::backup::SourceFilter::default(),
                local_in_cloud,
            )
            .await
            .unwrap_err();
            assert!(format!("{err:#}").contains("b.sav"), "{err:#}");
            for name in ["a.sav", "slots/b.sav"] {
                assert_eq!(std::fs::read(target.join(name)).unwrap(), b"played here");
                let at = std::fs::metadata(target.join(name))
                    .unwrap()
                    .modified()
                    .unwrap();
                assert!(at.elapsed().unwrap() > Duration::from_secs(500), "{name}");
            }
            assert!(!target.join("new.sav").exists());
        }
        std::fs::set_permissions(&slots, std::fs::Permissions::from_mode(0o755)).unwrap();
        let left: Vec<_> = std::fs::read_dir(&target)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 2, "no temporary files behind: {left:?}");
    }

    /// A save that is one file was taken for a folder to write into, and every
    /// automatic restore of one ended in "File exists".
    #[tokio::test(flavor = "current_thread")]
    async fn a_save_that_is_one_file_is_replaced_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let (source, backup) = (tmp.path().join("source"), tmp.path().join("backup"));
        let save = tmp.path().join("game/super.hot");
        write_file(&source.join("super.hot"), b"from the cloud");
        write_file(&save, b"played here");
        write_file(&tmp.path().join("game/other.txt"), b"not ours");
        let old = std::time::SystemTime::now() - Duration::from_secs(600);
        set_mtime(&save, old);

        let stats = restore_files_into(
            &save,
            &source,
            Some(&backup),
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&save).unwrap(), b"from the cloud");
        assert_eq!(
            std::fs::read(backup.join("super.hot")).unwrap(),
            b"played here"
        );
        assert_eq!(stats.files_written(), 1);
        assert_eq!(stats.target_only, 0, "its neighbours are not the save");

        // And with the file gone, which is a new machine.
        std::fs::remove_file(&save).unwrap();
        write_file(&source.join("super.hot"), b"from the cloud");
        restore_files_into(
            &save,
            &source,
            Some(&backup),
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&save).unwrap(), b"from the cloud");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_folders_version_is_refused_by_a_save_that_is_one_file() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let save = tmp.path().join("super.hot");
        write_file(&source.join("super.hot"), b"a");
        write_file(&source.join("meta.sav"), b"b");
        write_file(&save, b"played here");
        let err = restore_files_into(
            &save,
            &source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap_err();
        assert!(format!("{err:#}").contains("is a single file"), "{err:#}");
        assert_eq!(std::fs::read(&save).unwrap(), b"played here");
        assert_eq!(merge_failure(&err), MergeFailure::Stuck);
    }

    #[test]
    fn a_failed_merge_is_told_apart_by_what_ends_it() {
        let wait = anyhow::Error::new(ApiError::RateLimited {
            kind: crate::api::RateLimitKind::Budget,
            retry_after_seconds: 1800,
            body: String::new(),
        })
        .context("downloading the version");
        assert_eq!(
            merge_failure(&wait),
            MergeFailure::Throttled {
                retry_after_secs: 1800
            }
        );
        let down = anyhow::Error::new(ApiError::Server {
            status: 503,
            body: String::new(),
        });
        assert_eq!(merge_failure(&down), MergeFailure::Connection);
        let disk = anyhow::Error::new(std::io::Error::from_raw_os_error(28)).context("writing");
        assert_eq!(merge_failure(&disk), MergeFailure::Stuck);
    }

    /// Local newer than remote (well past the 1s tolerance) → local wins.
    /// The remote file is *not* applied and no conflict backup is taken.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_local_wins_when_local_newer() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let backup_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();
        let backup = backup_tmp.path();

        write_file(&source.join("a.dat"), b"remote-old");
        write_file(&target.join("a.dat"), b"LOCAL-WORK");
        let now = std::time::SystemTime::now();
        set_mtime(&source.join("a.dat"), now - Duration::from_secs(60));
        set_mtime(&target.join("a.dat"), now);

        let stats = restore_files_into(
            target,
            source,
            Some(backup),
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.conflicts_resolved_local, 1);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        assert_eq!(stats.bytes_restored, 0);
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"LOCAL-WORK");
        // No backup was created; `backup` is still empty.
        assert!(std::fs::read_dir(backup).unwrap().next().is_none());
    }

    /// Files written by the merge must keep the snapshot's mtime, not the
    /// time of the restore. `fs::copy` alone stamps mtime=now, which made
    /// every restored save look brand-new: games that pick "continue" by
    /// most-recent file loaded the wrong save, and the follow-up upload
    /// pushed the inflated mtimes to the server.
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_preserves_snapshot_mtimes() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let backup_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();
        let backup = backup_tmp.path();

        let old = std::time::SystemTime::now() - Duration::from_secs(30 * 24 * 3600);
        // Plain restore: file missing locally.
        write_file(&source.join("fresh.dat"), b"from-cloud");
        set_mtime(&source.join("fresh.dat"), old);
        // Conflict the remote wins: overwrite path.
        write_file(&source.join("clash.dat"), b"remote-new");
        write_file(&target.join("clash.dat"), b"local-old");
        set_mtime(&source.join("clash.dat"), old + Duration::from_secs(20));
        set_mtime(&target.join("clash.dat"), old);

        let stats = restore_files_into(
            target,
            source,
            Some(backup),
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(stats.restored, 1);
        assert_eq!(stats.conflicts_resolved_remote, 1);

        let mtime_of = |p: PathBuf| std::fs::metadata(p).unwrap().modified().unwrap();
        let close = |a: std::time::SystemTime, b: std::time::SystemTime| {
            let d = a.duration_since(b).unwrap_or_else(|e| e.duration());
            d < Duration::from_secs(1)
        };
        assert!(
            close(mtime_of(target.join("fresh.dat")), old),
            "restored file must carry the snapshot mtime, not now()"
        );
        assert!(
            close(
                mtime_of(target.join("clash.dat")),
                old + Duration::from_secs(20)
            ),
            "conflict-overwritten file must carry the snapshot mtime, not now()"
        );
    }

    /// Even with the remote winning by mtime, when `conflict_backup_dir`
    /// is `None` the agent must never overwrite local data. This is the
    /// 1.5.4 fallback for hosts where the conflict root couldn't be
    /// resolved (state_dir missing, permission denied, etc).
    #[tokio::test(flavor = "current_thread")]
    async fn restore_files_into_skips_when_no_backup_dir_provided() {
        let source_tmp = tempfile::tempdir().unwrap();
        let target_tmp = tempfile::tempdir().unwrap();
        let source = source_tmp.path();
        let target = target_tmp.path();

        write_file(&source.join("a.dat"), b"remote-new");
        write_file(&target.join("a.dat"), b"local-old");
        let now = std::time::SystemTime::now();
        set_mtime(&target.join("a.dat"), now - Duration::from_secs(10));
        set_mtime(&source.join("a.dat"), now + Duration::from_secs(10));

        let stats = restore_files_into(
            target,
            source,
            None,
            &crate::backup::SourceFilter::default(),
        )
        .await
        .unwrap();

        assert_eq!(stats.conflicts_resolved_local, 1);
        assert_eq!(stats.conflicts_resolved_remote, 0);
        assert_eq!(stats.conflicts_backed_up, 0);
        // Local content was preserved.
        assert_eq!(std::fs::read(target.join("a.dat")).unwrap(), b"local-old");
    }

    /// `cleanup_old_conflicts` walks two levels deep and removes only the
    /// timestamp dirs older than the retention window. The save_id parent
    /// is left in place even after its children disappear.
    #[tokio::test(flavor = "current_thread")]
    async fn cleanup_old_conflicts_respects_ttl() {
        let root_tmp = tempfile::tempdir().unwrap();
        let root = root_tmp.path();

        let old_dir = root.join("save-A").join("2026-04-01T00-00-00Z");
        let fresh_dir = root.join("save-A").join("2026-05-20T00-00-00Z");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&fresh_dir).unwrap();
        std::fs::write(old_dir.join("dummy.txt"), b"x").unwrap();
        std::fs::write(fresh_dir.join("dummy.txt"), b"x").unwrap();

        let now = std::time::SystemTime::now();
        set_mtime(&old_dir, now - Duration::from_secs(30 * 86_400));
        set_mtime(&fresh_dir, now - Duration::from_secs(60));

        cleanup_old_conflicts(root, Duration::from_secs(14 * 86_400))
            .await
            .expect("cleanup ok");

        assert!(
            !old_dir.exists(),
            "old conflict dir should have been pruned"
        );
        assert!(fresh_dir.exists(), "fresh conflict dir must survive");
        assert!(root.join("save-A").exists(), "save_id parent stays");
    }

    /// `cleanup_old_conflicts` on a non-existent root is a no-op, not an
    /// error. Mirrors the fresh-install case where the conflict dir hasn't
    /// been touched yet.
    #[tokio::test(flavor = "current_thread")]
    async fn cleanup_old_conflicts_handles_missing_dir() {
        let parent = tempfile::tempdir().unwrap();
        let missing = parent.path().join("does-not-exist");
        assert!(!missing.exists());
        cleanup_old_conflicts(&missing, Duration::from_secs(14 * 86_400))
            .await
            .expect("missing root must be no-op");
    }

    /// A tracked Wine prefix on 2026-10-01: the recursive watch followed
    /// `dosdevices/z:` to `/` and failed on the first folder there it could not
    /// read. A tree with a link to a directory is watched one real directory at a
    /// time, and nothing past the link is.
    #[cfg(unix)]
    #[test]
    fn a_tree_with_links_is_watched_per_directory_and_not_through_them() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(outside.join("deep")).unwrap();
        let prefix = tmp.path().join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c/users")).unwrap();
        std::fs::create_dir_all(prefix.join("dosdevices")).unwrap();
        std::os::unix::fs::symlink(&outside, prefix.join("dosdevices/z:")).unwrap();

        let dirs = dirs_without_links(&prefix).expect("the link is noticed");
        assert!(dirs.contains(&prefix.join("drive_c/users")));
        assert!(!dirs
            .iter()
            .any(|d| d.starts_with(prefix.join("dosdevices/z:")) || d.starts_with(&outside)));
        let (tx, _rx) = mpsc::channel(4);
        let (_watcher, per_dir) = build_watcher(&prefix, Vec::new(), tx).unwrap();
        assert!(per_dir);
    }

    /// Level by level, 60 system folders filled a cap of 40 before the walk
    /// reached the save five levels under `drive_c/users`.
    #[cfg(unix)]
    #[test]
    fn a_big_folder_does_not_take_the_cap_from_its_siblings() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        for i in 0..60 {
            std::fs::create_dir_all(prefix.join(format!("drive_c/windows/sys{i:02}/sub"))).unwrap();
        }
        let saves = prefix.join("drive_c/users/steamuser/AppData/Local/Game/Saved/SaveGames");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::create_dir_all(prefix.join("dosdevices")).unwrap();
        std::os::unix::fs::symlink(prefix.join("drive_c"), prefix.join("dosdevices/c:")).unwrap();

        let dirs = dirs_without_links_capped(prefix, 40).expect("the link is noticed");
        assert_eq!(dirs.len(), 40);
        assert!(dirs.contains(&saves), "{dirs:?}");
        let unique: HashSet<&PathBuf> = dirs.iter().collect();
        assert_eq!(unique.len(), dirs.len(), "a folder watched twice");
    }

    #[test]
    fn a_tree_without_links_is_watched_whole() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("saves/slot1")).unwrap();
        assert_eq!(dirs_without_links(tmp.path()), None);
        let (tx, _rx) = mpsc::channel(4);
        let (_watcher, per_dir) = build_watcher(tmp.path(), Vec::new(), tx).unwrap();
        assert!(!per_dir);
    }

    /// In a shared folder only the game's own files wake its save (issue #125).
    #[test]
    fn a_neighbours_write_does_not_wake_the_engine() {
        let tmp = tempfile::tempdir().unwrap();
        let mario = tmp.path().join("Mario.*");
        let none: Vec<String> = Vec::new();
        for (file, wakes) in [
            ("Mario.srm", true),
            ("states/Mario.state1", true),
            ("Mario Kart.srm", false),
            ("states", false),
            ("", false),
        ] {
            std::fs::create_dir_all(tmp.path().join("states")).unwrap();
            assert_eq!(
                wakes_engine(&mario, &tmp.path().join(file), &none),
                wakes,
                "{file}"
            );
        }
        assert!(is_path_empty_or_missing(&mario));
        assert!(folder_own_mtime(&mario).is_none());
        std::fs::write(tmp.path().join("Mario Kart.srm"), b"x").unwrap();
        assert!(is_path_empty_or_missing(&mario));
        std::fs::write(tmp.path().join("Mario.srm"), b"x").unwrap();
        assert!(!is_path_empty_or_missing(&mario));
        assert!(folder_own_mtime(&mario).is_some());
    }

    /// Issue #68's folder: the game's log and its folder say nothing a backup
    /// carries, the save and the config do.
    #[test]
    fn a_log_write_does_not_wake_the_engine() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("Saved/Logs")).unwrap();
        std::fs::create_dir_all(root.join("Saved/SaveGames")).unwrap();
        let no_shields: Vec<String> = Vec::new();

        assert!(!wakes_engine(
            root,
            &root.join("Saved/Logs/SMG029UE5.log"),
            &no_shields
        ));
        assert!(!wakes_engine(root, &root.join("Saved/Logs"), &no_shields));
        assert!(wakes_engine(
            root,
            &root.join("Saved/SaveGames/DP01.sav"),
            &no_shields
        ));
        assert!(wakes_engine(
            root,
            &root.join("Saved/SaveGames"),
            &no_shields
        ));
        assert!(wakes_engine(
            root,
            &root.join("Saved/Config/Windows/Engine.ini"),
            &no_shields
        ));
        assert!(wakes_engine(root, root, &no_shields));
        assert!(wakes_engine(
            root,
            Path::new("/elsewhere/x.log"),
            &no_shields
        ));

        let shields = vec!["*.log".to_string()];
        assert!(wakes_engine(root, &root.join("journal.log"), &shields));
    }

    #[test]
    fn match_save_for_path_prefers_most_specific_slot() {
        let mut outer = tracked("outer", "game-outer", "main");
        outer.local_path = PathBuf::from("/tmp/saves");
        let mut inner = tracked("inner", "game-inner", "main");
        inner.local_path = PathBuf::from("/tmp/saves/sub");
        let mut slots = HashMap::new();
        slots.insert("outer".into(), test_slot(outer));
        slots.insert("inner".into(), test_slot(inner));

        assert_eq!(
            match_save_for_path(&slots, Path::new("/tmp/saves/sub/slot1.sav")),
            Some("inner".to_string())
        );
        assert_eq!(
            match_save_for_path(&slots, Path::new("/tmp/saves/top.sav")),
            Some("outer".to_string())
        );
    }
}
