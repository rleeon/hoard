//! User preferences for the desktop app.
//!
//! These are settings the user chooses through the Settings page: things like
//! "minimise to tray when I close the window" or "show me a notification when
//! a backup finishes". They live in their own JSON file next to the rest of
//! Hoard's state so the user can wipe them independently of credentials and
//! tracked-save metadata.
//!
//! Defaults are picked to be safe and unsurprising for first-run users:
//! native notifications off (the in-app feed carries the news), close-to-tray
//! on, and since the silent-start change, autostart plus start-minimised
//! on, so Hoard runs at login as a background tray app. The desktop only hides
//! the window when launched via the autostart `--silent` flag, so a manual
//! first launch still shows the UI. Diagnostic log shipping is on by default
//! (opt-out in Settings).

use anyhow::{Context, Result};
use hoard_core::ipc::{
    IpcError, NotificationSwitch, NotificationSwitches, Request, SteamSaves, SyncPrefs,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Fixed cadence for the `/v1/cloud/sync` airbag poll (desktop poller and
/// CLI daemon). Deliberately **not** a pref: the event-stream push is the primary
/// trigger and the poll only catches the rare missed push, so there's no
/// user-visible gain in going faster, but a hand-edited `prefs.json`
/// could hammer the server (2 s ≈ 43k req/day per client). Server cost is
/// not a user knob. Was `cloud_poll_interval_secs` in prefs; old files
/// keep loading because serde ignores unknown keys.
///
/// The number itself lives in the kernel
/// ([`hoard_core::kernel::reconcile::CLOUD_POLL_INTERVAL_SECS`]) and is
/// re-exported here so call sites keep their old path. The kernel needs it to
/// derive how long a cloud-version cache may age before it stops counting as
/// convergence (ADR 0021 D.10), and two literals in two crates is exactly the
/// drift that would make that threshold lie.
pub const CLOUD_POLL_INTERVAL_SECS: u32 =
    hoard_core::kernel::reconcile::CLOUD_POLL_INTERVAL_SECS as u32;

/// Persisted user preferences. New fields default to safe values so older
/// `prefs.json` files keep loading after an upgrade.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    /// When `true`, closing the window hides it to the tray instead of
    /// quitting the process. The agent keeps running in the background.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,

    /// When `true`, the window keeps the title bar the system draws instead of
    /// the one the frontend paints (`Titlebar.svelte`). Purely cosmetic, and it
    /// exists as an escape hatch: the app's own bar depends on what the desktop
    /// does with an undecorated window, and no switch means a user whose
    /// compositor renders it badly has nothing to fall back on. The desktop
    /// reads it once, before the window is first shown, so a change lands on the
    /// next start.
    #[serde(default)]
    pub system_titlebar: bool,

    /// When `true`, show a desktop notification after every successful backup.
    /// Off by default (1.0.0): the activity feed already narrates uploads,
    /// so the native banner is opt-in for users who want the extra nudge.
    #[serde(default)]
    pub notify_on_success: bool,

    /// When `true`, show a desktop notification after a failed backup. Off by
    /// default (1.0.0), same rationale: failures already surface in-app as a
    /// long-lived toast plus the red state on the Library row, so the native
    /// banner is an opt-in extra channel, not the only alarm.
    #[serde(default)]
    pub notify_on_failure: bool,

    /// When `true`, notify after a newer cloud version lands on this machine.
    /// Off by default for the same reason as [`Self::notify_on_success`]: with
    /// two machines every play session ends in a download.
    #[serde(default)]
    pub notify_on_restore_success: bool,

    /// When `true`, notify when downloads from the cloud keep failing on the
    /// same version (`SaveAutoRestoreStuck`). Not on every failure: the sweep
    /// retries on its own and most failures clear by the next attempt.
    ///
    /// A file written before this field existed inherits
    /// [`Self::notify_on_failure`], which governed this notice until then (see
    /// [`Prefs::load`]). Whoever had silenced failures must not start hearing
    /// about restores after an update.
    #[serde(default = "default_true")]
    pub notify_on_restore_failure: bool,

    /// When `true`, notify when a tracked game opens or closes. Off by default:
    /// it says something you just did, and is mostly how you check Hoard saw it.
    #[serde(default)]
    pub notify_on_game_activity: bool,

    /// When `true`, notify about an update this machine cannot install by itself.
    /// A file written before this field existed inherits
    /// [`Self::notify_on_failure`], which governed this notice until then.
    #[serde(default = "default_true")]
    pub notify_on_update: bool,

    /// When `true`, notify when the AI starts or stops tracking a game, and when a
    /// tracked folder disappears. Older files inherit [`Self::notify_on_failure`].
    #[serde(default = "default_true")]
    pub notify_on_tracking: bool,

    /// When `true`, the launcher integration opens **the window** at login. We
    /// don't read this directly (the autostart plugin owns the truth) but we
    /// mirror it so the Settings page can render without an extra IPC
    /// round-trip.
    ///
    /// It governs the app and nothing else. Whether the *sync service* starts at
    /// login is not a preference at all: it is whether the unit is installed,
    /// which `hoardd::autostart` owns and both frontends read.
    ///
    /// `default_true` to match [`Prefs::default`]. A plain `#[serde(default)]`
    /// read a file written before this field existed as "the user turned login
    /// start off", which is not what a missing key means.
    #[serde(default = "default_true")]
    pub autostart: bool,

    /// When `true`, Hoard launches with its window hidden (only the tray icon
    /// shows up). Pairs naturally with `autostart = true`.
    #[serde(default)]
    pub start_minimised: bool,

    /// When `true`, the user has acknowledged the "Hoard is still running in
    /// the tray" first-time toast. Suppresses subsequent toasts.
    #[serde(default)]
    pub seen_tray_hint: bool,

    /// Consent to share diagnostic logs with the connected server. With `true`,
    /// the shipper (`logship.rs`) sends events to `/v1/cloud/logs` (cloud) or
    /// `/v1/logs` (self-hosted) at the level the server advertises, tagged with
    /// hostname, OS, app version and a `SHA256(machine-id|hostname)` fingerprint.
    /// With `false` nothing goes out. The flag is re-read every cycle, so turning
    /// it off stops the shipping within seconds and needs no restart.
    ///
    /// It is opt-out: the default is `true` (see [`Prefs::default`]). The field
    /// name says "anonymous" and the payload carries a device fingerprint, so it
    /// is not. What the shipper does guarantee is that paths go out without the
    /// profile segment (`logship::redact`), and that is what the Settings label
    /// now says, in those words.
    #[serde(default)]
    pub anonymous_telemetry: bool,

    /// Whether this machine has been told that the switch above also covers what the
    /// local AI models decide: folders, programs and files, with their path and a
    /// listing of the folder (`ai::report`). The switch is on from the start and most
    /// people never read it, so those rows wait until the welcome window, or the
    /// switch's own text, has been in front of somebody.
    #[serde(default)]
    pub ai_notice_seen: bool,

    /// When `true`, this machine ships its playtime breakdown (day, game,
    /// seconds) to the account's server so Wrapple can show real hours merged
    /// across devices. When `false` nothing leaves the machine: the local
    /// store keeps accruing on disk, but no push happens and Wrapple has
    /// nothing to read, so the recap is empty by design.
    ///
    /// **Separate from [`Self::anonymous_telemetry`] on purpose.** That flag
    /// covers diagnostic log shipping and its consent copy promises never to
    /// send game names; playtime is game names by construction, and it is a
    /// feature the user consumes rather than a measurement we take. One switch
    /// could not honestly describe both, so there are two, and turning this one
    /// off sends nothing at all, not even a note saying it is off.
    ///
    /// Opt-out (`true` by default) so Wrapple works out of the box; the copy in
    /// Settings states that turning it off disables the recap.
    #[serde(default = "default_true")]
    pub wrapple_telemetry: bool,

    /// ISO-639 code for the desktop UI's display language (e.g. "en", "fr",
    /// "ja"). `None` means "follow the browser or OS locale"; the desktop
    /// frontend falls back to that on first run. The agent itself doesn't
    /// look at this field; it only exists so the Settings page can persist
    /// the user's language choice across restarts.
    #[serde(default)]
    pub language: Option<String>,

    /// When `true`, the agent restores the latest server snapshot into a
    /// tracked save's local path whenever that path is missing or empty on
    /// add (typical scenarios: fresh install of the game, new machine,
    /// user accidentally wiped the save folder). Defaults to `false`,
    /// silently writing files under the user's `~` is exactly the kind
    /// of thing that earns trust slowly, so we make it opt-in.
    #[serde(default)]
    pub auto_restore: bool,

    /// "Sync global", distinct from both [`Self::auto_restore`] and
    /// [`Self::automatic_mode`]. When `true`, the agent downloads a newer
    /// cloud version as soon as it detects the device is outdated, unless a
    /// game session is live (`is_running`, un-flushed changes, recent write):
    /// then the pull defers until the save settles, so it can never overwrite
    /// progress the backup hasn't captured yet (that race erased a live
    /// session once; see `AgentConfig::global_sync` for the incident).
    /// Stays bandwidth-safe via the version-gate (never re-pulls a version
    /// the device already has) and non-destructive via conflict backups under
    /// `<state_dir>/conflicts/`. Backup-only saves (per-save preset) still
    /// opt out. Defaults to `false`.
    #[serde(default)]
    pub global_sync: bool,

    /// "Everything by hand" ([`SyncMode::Manual`]): nothing is backed up or
    /// restored unless the user asks. Over `global_sync` and `auto_restore`,
    /// which it leaves off. An older app drops it on its next save and the
    /// machine goes back to backup-only, which is the mode it can show.
    #[serde(default)]
    pub manual_only: bool,

    /// When `true`, the sidebar's automatic-mode toggle is on. The desktop
    /// app keeps two background schedulers alive: a cheap detection scan
    /// (every `automatic_scan_interval_secs`) that tracks newly installed
    /// games, and an expensive hash sweep (every
    /// `automatic_backup_interval_secs`) that catches save changes the
    /// fs-watcher missed. Activating the toggle also cascades
    /// `auto_restore = true`. Defaults to `false`, because the schedulers are
    /// fully opt-in, just like `auto_restore`.
    #[serde(default)]
    pub automatic_mode: bool,

    /// Interval, in seconds, between background detection scans when
    /// `automatic_mode` is on. The scan is the cheap half, a metadata-only
    /// disk walk that cross-references the Ludusavi catalog + Steam against
    /// the filesystem, reading no file bytes. Default `600` (10 min): the
    /// periodic walk is now a slow backstop because the agent also fires an
    /// *immediate* scan the moment it spots a heavy CPU process that looks
    /// like a just-launched game (see `agent::process_poll`), so a new game
    /// is picked up in seconds rather than waiting out the timer.
    ///
    /// Replaces the pre-1.9.14 `automatic_scan_interval_hours`. That single
    /// knob conflated the cheap scan with the expensive hash sweep, forcing
    /// a 6h compromise. The old field is intentionally *not* migrated, because
    /// its value encoded the conflated cadence we're splitting apart, so older
    /// `prefs.json` files simply pick up the new defaults (serde ignores the
    /// now-unknown key).
    #[serde(default = "default_scan_interval_secs")]
    pub automatic_scan_interval_secs: u64,

    /// Interval, in seconds, between background backup (hash) sweeps when
    /// `automatic_mode` is on. The sweep re-hashes each tracked save to
    /// catch changes the fs-watcher missed; it reads file bytes, so it's the
    /// expensive half and runs rarely (default 3600s = 1h). The agent
    /// staggers the per-save work across an effective window, which grows past
    /// this interval when there are tens of GB of saves, so sustained
    /// disk use stays spread out instead of bursting all saves at once.
    #[serde(default = "default_backup_interval_secs")]
    pub automatic_backup_interval_secs: u64,

    /// On a self-hosted server, the largest folder automatic mode tracks on its
    /// own when the catalogue named it exactly (`DetectedGame::catalog_exact`), in
    /// MB. Bigger ones are still offered, the user adds them. Hoard One has no cap
    /// of its own here: the plan's per-save limit already is one. Default 3 GB,
    /// under the 4 GB per-snapshot limit a server ships with, which is what a
    /// Hoard-help user hit four times in one evening with folders he had picked.
    #[serde(default = "default_auto_track_max_folder_mb")]
    pub auto_track_max_folder_mb: u64,

    /// Days to keep per-save conflict backups under
    /// `<state_dir>/conflicts/<save_id>/<rfc3339>/`. The agent sweeps and
    /// removes older subdirs at the start of every auto-restore tick.
    /// Defaults to 14, long enough for the user to notice and recover a
    /// lost local edit, short enough not to balloon disk usage.
    #[serde(default = "default_conflict_retention_days")]
    pub conflict_retention_days: u32,

    /// DEAD CODE, reserved for possible future use (2026-07-04).
    /// Was the global "Modo ahorro (solo subida)" toggle: `true` would flag
    /// every new cloud upload `backup_only` (uploads but hidden from other
    /// devices' manifest pull). The toggle was removed from the desktop UI
    /// (confusing) and the flag was never actually read by the backup path,
    /// so it has no effect today. Kept + `#[serde(default)]` so existing
    /// prefs files keep deserializing; do not resurface without wiring it up.
    #[serde(default)]
    pub cloud_savings_mode: bool,

    /// When `true`, the floating ActivityFeed panel is rendered next to
    /// the sidebar so the user sees a live stream of upload / pull /
    /// throttle events. Default `true`, since it's the most useful first
    /// impression of automatic mode working. Users who find it noisy
    /// can hide it from Settings → Cloud.
    #[serde(default = "default_true")]
    pub live_activity_visible: bool,

    /// The data-saving knob `k` in `[0,1]` (ADR 0018, decision 4). `0` is "keep
    /// everything" (aggressive cadence, long retention); `1` is maximum saving (a
    /// minimum interval of up to 10 minutes between snapshots, aggressive
    /// retention). It scales two axes: the client's `min_snapshot_interval`
    /// (axis A, via `agent::min_snapshot_interval_for`) and the server's
    /// `RetentionPolicy` (axis B). Default `0.3`, a little saving out of the box,
    /// because "keep everything" surprises users badly (the OpenTTD case).
    ///
    /// Axis A is no longer applied: `hoardd::engine` stopped deriving the floor
    /// from here once it was clear what a setting with no interface costs. The
    /// slider left Settings on 2026-06-14 and whatever value each person had
    /// written kept ruling forever; on one machine that was 1.0, ten minutes of
    /// waiting between uploads that nothing could show or change. If the control
    /// comes back, axis A comes back with it, and not before.
    #[serde(default = "default_data_saving")]
    pub data_saving: f64,

    /// How long a save has to stay quiet before it is backed up, in seconds.
    /// Read it through [`Prefs::backup_wait`].
    #[serde(default = "default_backup_wait_secs")]
    pub backup_wait_secs: u64,

    /// Back saves up once their game closes instead of each time it saves. Off by
    /// default: a session's progress going up as it happens is the protection,
    /// and a game Hoard cannot see running is backed up as it saves either way.
    /// Each save can say otherwise (`SaveState::backup_on_close`).
    #[serde(default)]
    pub backup_on_close: bool,

    /// What the person answered to "are you 18 or over?" in the first steps,
    /// or in Settings later. `None` until asked: nobody who set Hoard up
    /// before the question existed is asked again, they find it in Settings.
    /// It is a statement, not a lock: whoever runs Hoard owns it.
    #[serde(default)]
    pub adult: Option<bool>,

    /// Show the covers and backgrounds VNDB and SteamGridDB mark as adult
    /// content. Only with [`Self::adult`] at `Some(true)`, which [`Self::adult_art_shown`]
    /// checks, so a file edited by hand cannot turn it on alone.
    #[serde(default)]
    pub adult_art: bool,

    /// The person's own SteamGridDB API key. Each one brings their own: one
    /// key of ours shipped in an open repo would be everyone's, and its
    /// limits too.
    #[serde(default)]
    pub steamgriddb_key: Option<String>,

    /// Who keeps the saves of the games Steam Cloud syncs too, for every game
    /// that was not given a choice of its own (`CliState::steam_choices`). Asked
    /// in the first steps. See [`crate::steam_saves`].
    #[serde(default)]
    pub steam_games: SteamSaves,
}

pub const CONFLICT_RETENTION_DAYS: std::ops::RangeInclusive<u32> = 1..=365;

fn default_true() -> bool {
    true
}

fn default_scan_interval_secs() -> u64 {
    600
}

fn default_auto_track_max_folder_mb() -> u64 {
    3 * 1024
}

fn default_backup_interval_secs() -> u64 {
    3600
}

/// What automatic mode's detection scan may be set to, in seconds. It reads no
/// file bytes, so once a minute is cheap enough.
pub const SCAN_INTERVAL_SECS: std::ops::RangeInclusive<u64> = 60..=3600;

/// What its backup sweep may be set to. It re-hashes every save's bytes, so
/// from every 5 minutes to once a day.
pub const BACKUP_INTERVAL_SECS: std::ops::RangeInclusive<u64> = 300..=86400;

/// What the wait before a backup may be set to. Under three seconds a game that
/// writes its save in pieces is copied halfway: on one machine's log
/// (Aug to Dec 2026) one second started 60 % more backups than five, the game
/// that never stops writing left out.
pub const BACKUP_WAIT_SECS: std::ops::RangeInclusive<u64> = 3..=15;

fn default_backup_wait_secs() -> u64 {
    5
}

/// One of automatic mode's two timers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomaticTimer {
    Scan,
    Backup,
}

/// An interval the way people write it: `10m`, `1h30m`, `24h`.
pub fn fmt_interval(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let mut out = String::new();
    if h > 0 {
        out.push_str(&format!("{h}h"));
    }
    if m > 0 {
        out.push_str(&format!("{m}m"));
    }
    if s > 0 || out.is_empty() {
        out.push_str(&format!("{s}s"));
    }
    out
}

fn default_conflict_retention_days() -> u32 {
    14
}

fn default_data_saving() -> f64 {
    0.3
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            system_titlebar: false,
            notify_on_success: false,
            notify_on_failure: true,
            notify_on_restore_success: false,
            notify_on_restore_failure: true,
            notify_on_game_activity: false,
            notify_on_update: true,
            notify_on_tracking: true,
            // Default on: Hoard registers itself at login and boots silently
            // (only the tray icon). The desktop applies the real OS autostart
            // entry on first run and only hides the window when launched via
            // the autostart `--silent` flag, so a manual first launch still
            // shows the app. See hoard-desktop/src/lib.rs setup().
            autostart: true,
            start_minimised: true,
            seen_tray_hint: false,
            // Default on: diagnostic log shipping is enabled out of the box so
            // crashes/errors reach the server. Read fresh each ship cycle, so
            // a user can turn it off in Settings and the stream stops within
            // seconds. NOTE: the payload carries a device fingerprint, and the consent
            // copy must say so (it's diagnostics, not anonymous counters).
            anonymous_telemetry: true,
            ai_notice_seen: false,
            // Default on: Wrapple is the whole reason the playtime store
            // exists, and a recap that is empty until the user hunts for a
            // switch reads as broken. Off means "send nothing", never "tell
            // the server it is off".
            wrapple_telemetry: true,
            language: None,
            auto_restore: false,
            global_sync: false,
            automatic_mode: false,
            automatic_scan_interval_secs: default_scan_interval_secs(),
            automatic_backup_interval_secs: default_backup_interval_secs(),
            auto_track_max_folder_mb: default_auto_track_max_folder_mb(),
            conflict_retention_days: default_conflict_retention_days(),
            cloud_savings_mode: false,
            live_activity_visible: true,
            data_saving: default_data_saving(),
            backup_wait_secs: default_backup_wait_secs(),
            backup_on_close: false,
            manual_only: false,
            adult: None,
            adult_art: false,
            steamgriddb_key: None,
            steam_games: SteamSaves::Both,
        }
    }
}

/// Whether what the AI models decide may be sent: diagnostics are on and the notice
/// has been seen. Read from the file each time, so a no counts within seconds; an
/// unreadable file is a no.
pub(crate) fn shares_ai_decisions() -> bool {
    Prefs::load_default().is_ok_and(|(p, _)| p.anonymous_telemetry && p.ai_notice_seen)
}

/// The user-facing operating modes. This is a *derived view* over the
/// internal `manual_only`, `auto_restore` and `global_sync` flags; the source of
/// truth stays those booleans so per-save presets and the existing agent
/// plumbing keep working unchanged. The UI only ever shows / sets this choice;
/// it never exposes the internal toggles directly.
///
/// * `Manual` → `manual_only = true`, the other two off: nothing goes up or
///   comes down unless the user asks. Detection is not part of it.
/// * `BackupOnly` → `global_sync = false`, `auto_restore = false`: uploads
///   local changes but never downloads automatically. Restoring is always a
///   manual action.
/// * `FullSync` → `global_sync = true`: automatic upload **and** download with
///   the version-gate and mid-session guards. Cross-device adoption downloads
///   on link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    Manual,
    BackupOnly,
    FullSync,
}

impl Prefs {
    /// Derive the user-facing [`SyncMode`] from the internal flags. `FullSync`
    /// the moment `global_sync` is on; `BackupOnly` otherwise. We key off
    /// `global_sync` alone because that's the flag that opens the
    /// download/version-gate path (`auto_restore` is the older, narrower
    /// "restore on add" knob that `global_sync` subsumes).
    /// Whether art marked as adult content may be shown.
    pub fn adult_art_shown(&self) -> bool {
        self.adult == Some(true) && self.adult_art
    }

    /// The SteamGridDB key, when there is one worth sending.
    pub fn steamgriddb_key(&self) -> Option<&str> {
        self.steamgriddb_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
    }

    pub fn sync_mode(&self) -> SyncMode {
        if self.manual_only {
            SyncMode::Manual
        } else if self.global_sync {
            SyncMode::FullSync
        } else {
            SyncMode::BackupOnly
        }
    }

    /// Apply a [`SyncMode`] onto the internal flags. `FullSync` turns both
    /// `global_sync` and `auto_restore` on (the latter for older code paths
    /// that still consult it directly); `BackupOnly` turns both off. Per-save
    /// presets (`policy.auto_restore = Some(false)`) still win as exceptions,
    /// that logic lives in the agent, not here.
    pub fn set_sync_mode(&mut self, mode: SyncMode) {
        self.manual_only = mode == SyncMode::Manual;
        match mode {
            SyncMode::Manual | SyncMode::BackupOnly => {
                self.global_sync = false;
                self.auto_restore = false;
            }
            SyncMode::FullSync => {
                self.global_sync = true;
                self.auto_restore = true;
            }
        }
    }

    pub fn set_conflict_retention_days(&mut self, days: u32) -> Result<()> {
        if !CONFLICT_RETENTION_DAYS.contains(&days) {
            anyhow::bail!(
                "conflict retention goes from {} to {} days, and {days} is outside that",
                CONFLICT_RETENTION_DAYS.start(),
                CONFLICT_RETENTION_DAYS.end()
            );
        }
        self.conflict_retention_days = days;
        Ok(())
    }

    pub fn sync_prefs(&self) -> SyncPrefs {
        let mode = match self.sync_mode() {
            SyncMode::Manual => "manual",
            SyncMode::BackupOnly => "backup_only",
            SyncMode::FullSync => "full_sync",
        };
        SyncPrefs {
            mode: mode.to_string(),
            automatic_mode: self.automatic_mode,
            backup_on_close: self.backup_on_close,
            backup_wait_secs: self.backup_wait(),
            conflict_retention_days: self.conflict_retention_days,
            steam_games: self.steam_games,
        }
    }

    /// Moves one of automatic mode's timers (Settings' sliders, `hoard config
    /// set detection.scan_interval`). Out of range is refused rather than
    /// clamped: a slider can't produce it, so it is a typo, and a silently
    /// different number is worse than an error.
    pub fn set_automatic_interval(&mut self, timer: AutomaticTimer, secs: u64) -> Result<()> {
        let (range, field, name) = match timer {
            AutomaticTimer::Scan => (
                SCAN_INTERVAL_SECS,
                &mut self.automatic_scan_interval_secs,
                "scan",
            ),
            AutomaticTimer::Backup => (
                BACKUP_INTERVAL_SECS,
                &mut self.automatic_backup_interval_secs,
                "backup",
            ),
        };
        if !range.contains(&secs) {
            anyhow::bail!(
                "the {name} interval goes from {} to {}, and {} is outside that",
                fmt_interval(*range.start()),
                fmt_interval(*range.end()),
                fmt_interval(secs)
            );
        }
        *field = secs;
        Ok(())
    }

    /// The wait before a backup, brought into [`BACKUP_WAIT_SECS`] in case the
    /// file was edited by hand.
    pub fn backup_wait(&self) -> u64 {
        self.backup_wait_secs
            .clamp(*BACKUP_WAIT_SECS.start(), *BACKUP_WAIT_SECS.end())
    }

    /// Moves the wait before a backup. Refused out of range, like
    /// [`Self::set_automatic_interval`].
    pub fn set_backup_wait(&mut self, secs: u64) -> Result<()> {
        if !BACKUP_WAIT_SECS.contains(&secs) {
            anyhow::bail!(
                "the wait before a backup goes from {} to {}, and {} is outside that",
                fmt_interval(*BACKUP_WAIT_SECS.start()),
                fmt_interval(*BACKUP_WAIT_SECS.end()),
                fmt_interval(secs)
            );
        }
        self.backup_wait_secs = secs;
        Ok(())
    }

    /// Where the prefs file lives. We reuse `CliConfig::state_dir` so the
    /// CLI's `--state-dir` override propagates to the desktop app too.
    pub fn default_path() -> Result<PathBuf> {
        let dir = crate::config::CliConfig::state_dir()?;
        Ok(dir.join("prefs.json"))
    }

    /// Load prefs, returning defaults if the file is missing. A malformed
    /// file is logged but doesn't kill the app: a fresh defaults struct is
    /// returned and the next save will overwrite the corrupt version.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        match serde_json::from_str::<Self>(&text) {
            Ok(mut p) => {
                p.inherit_failure_switch(&text);
                Ok(p)
            }
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "prefs.json was corrupt; resetting to defaults");
                Ok(Self::default())
            }
        }
    }

    /// A serde default cannot look at another field, so the inheritance from
    /// `notify_on_failure` happens here, and only when the key is absent.
    fn inherit_failure_switch(&mut self, text: &str) {
        let keys = serde_json::from_str::<serde_json::Value>(text).ok();
        let has = |key: &str| keys.as_ref().is_some_and(|v| v.get(key).is_some());
        if !has("notify_on_restore_failure") {
            self.notify_on_restore_failure = self.notify_on_failure;
        }
        if !has("notify_on_update") {
            self.notify_on_update = self.notify_on_failure;
        }
        if !has("notify_on_tracking") {
            self.notify_on_tracking = self.notify_on_failure;
        }
    }

    pub fn notification_switches(&self) -> NotificationSwitches {
        NotificationSwitches {
            backup_success: self.notify_on_success,
            backup_problems: self.notify_on_failure,
            restore_success: self.notify_on_restore_success,
            restore_problems: self.notify_on_restore_failure,
            game_activity: self.notify_on_game_activity,
            updates: self.notify_on_update,
            tracking: self.notify_on_tracking,
        }
    }

    pub fn set_notification_switch(&mut self, switch: NotificationSwitch, enabled: bool) {
        let field = match switch {
            NotificationSwitch::BackupSuccess => &mut self.notify_on_success,
            NotificationSwitch::BackupProblems => &mut self.notify_on_failure,
            NotificationSwitch::RestoreSuccess => &mut self.notify_on_restore_success,
            NotificationSwitch::RestoreProblems => &mut self.notify_on_restore_failure,
            NotificationSwitch::GameActivity => &mut self.notify_on_game_activity,
            NotificationSwitch::Updates => &mut self.notify_on_update,
            NotificationSwitch::Tracking => &mut self.notify_on_tracking,
        };
        *field = enabled;
    }

    /// Leaves the switches as `current` has them. The window saves its whole
    /// `Prefs` from a copy in memory, and the service owns these fields: a save
    /// that carried them would undo what the CLI or the Decky plugin just changed.
    pub fn keep_notification_switches(&mut self, current: &Prefs) {
        self.notify_on_success = current.notify_on_success;
        self.notify_on_failure = current.notify_on_failure;
        self.notify_on_restore_success = current.notify_on_restore_success;
        self.notify_on_restore_failure = current.notify_on_restore_failure;
        self.notify_on_game_activity = current.notify_on_game_activity;
        self.notify_on_update = current.notify_on_update;
        self.notify_on_tracking = current.notify_on_tracking;
    }

    /// Keeps the AI notice as `current` has it, for the same reason. Turning
    /// diagnostics on by hand counts as seeing it: the switch says what it sends.
    pub fn keep_ai_notice(&mut self, current: &Prefs) {
        let turned_on = self.anonymous_telemetry && !current.anonymous_telemetry;
        self.ai_notice_seen = current.ai_notice_seen || turned_on;
    }

    /// The welcome window has been read. The service picks it up from the file.
    pub fn mark_ai_notice_seen() -> Result<Self> {
        let (mut prefs, path) = Self::load_for_cli_edit()?;
        prefs.ai_notice_seen = true;
        prefs.save(&path)?;
        crate::ai::report::answer_changed();
        Ok(prefs)
    }

    /// The diagnostics switch, for somebody who has just read what it sends.
    pub fn set_diagnostics(on: bool) -> Result<Self> {
        let (mut prefs, path) = Self::load_for_cli_edit()?;
        prefs.anonymous_telemetry = on;
        prefs.ai_notice_seen |= on;
        prefs.save(&path)?;
        crate::ai::report::answer_changed();
        Ok(prefs)
    }

    /// Convenience that picks the standard path automatically.
    pub fn load_default() -> Result<(Self, PathBuf)> {
        let path = Self::default_path()?;
        Ok((Self::load(&path)?, path))
    }

    /// Prefs for the CLI to change one setting in. With no file yet the engine
    /// takes the machine for headless and syncs both ways
    /// (`hoardd::engine::engine_config`); writing plain defaults would quietly
    /// make it upload-only, so a first file carries the headless values.
    pub fn load_for_cli_edit() -> Result<(Self, PathBuf)> {
        let path = Self::default_path()?;
        Ok((Self::load_for_edit_at(&path)?, path))
    }

    fn load_for_edit_at(path: &Path) -> Result<Self> {
        if path.exists() {
            return Self::load(path);
        }
        Ok(Self {
            auto_restore: true,
            global_sync: true,
            ..Self::default()
        })
    }

    /// Atomically write the prefs file: temp sibling, fsync, rename over the
    /// target (see [`crate::atomic_write`]). The parent is created on the way
    /// through, so first-run writes succeed before the rest of state has been
    /// touched.
    ///
    /// This used to be a plain `fs::write`, which truncates first: a process
    /// that died mid-write left a 0-byte `prefs.json` and [`Self::load`] then
    /// silently reset every setting the user had chosen.
    #[track_caller]
    pub fn save(&self, path: &Path) -> Result<()> {
        // The display language has been seen to change with nobody choosing it
        // (on Linux at least), so any write that moves it says so, and from where.
        let before = Self::load(path).ok().and_then(|p| p.language);
        if before != self.language {
            tracing::info!(
                from = before.as_deref().unwrap_or("none"),
                to = self.language.as_deref().unwrap_or("none"),
                caller = %std::panic::Location::caller(),
                "prefs: display language changed"
            );
        }
        let text = serde_json::to_string_pretty(self).context("serializing prefs")?;
        // 0600 on Unix: prefs can hold optional API keys (e.g. SteamGridDB).
        crate::atomic_write::write_atomic_private(path, text.as_bytes())
    }
}

// ---- switching modes from a frontend
//
// The app's Settings and `hoard config set` move the same switches, and what
// one does on the way the other has to do too: these are those steps, and each
// frontend only says how it reaches the service.

/// How a frontend reaches the running service.
#[allow(async_fn_in_trait)]
pub trait ServiceLink {
    /// `Ok(false)`: there is no service running, and it reads the file when it
    /// starts.
    async fn send(&mut self, request: Request) -> Result<bool>;
}

#[derive(Debug)]
pub enum ModeChange {
    /// Written. `live` says whether the running service took it now.
    Applied { prefs: Prefs, live: bool },
    /// The service is older than the manual mode and the file was put back as
    /// it was: that service doesn't read the setting from the file either, and
    /// would go on backing up by itself under a mode that says nothing does.
    ServiceTooOld,
}

/// Move to `mode` (Settings' mode picker, `hoard config set sync.mode`).
/// `current` is the file at `path` as the frontend reads it: the CLI with no
/// file yet takes the headless defaults (see [`Prefs::load_for_cli_edit`]).
pub async fn change_sync_mode(
    path: &Path,
    current: Prefs,
    mode: SyncMode,
    link: &mut impl ServiceLink,
) -> Result<ModeChange> {
    let before = current;
    let mut prefs = before.clone();
    prefs.set_sync_mode(mode);
    prefs.save(path)?;

    let mut live = true;
    // First, and the one that can't be missed: see `ModeChange::ServiceTooOld`.
    // A service that is down reads it from the file when it starts.
    if prefs.manual_only != before.manual_only {
        let request = Request::SetManualOnly {
            enabled: prefs.manual_only,
        };
        match link.send(request).await {
            Ok(taken) => live &= taken,
            Err(err) if refused_as_unknown(&err) => {
                before.save(path)?;
                return Ok(ModeChange::ServiceTooOld);
            }
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "prefs: the service didn't take the manual mode; it reads it on its next start");
                live = false;
            }
        }
    }
    let mut pushes = Vec::new();
    if prefs.global_sync != before.global_sync {
        pushes.push(Request::SetGlobalSync {
            enabled: prefs.global_sync,
        });
    }
    if prefs.auto_restore != before.auto_restore {
        pushes.push(Request::SetAutoRestore {
            enabled: prefs.auto_restore,
        });
    }
    live &= push_all(link, pushes).await;
    Ok(ModeChange::Applied { prefs, live })
}

/// Turn the automatic mode (the periodic scan that adds new games) on or off.
/// The service reads the switch from the file on every pass, so it is told
/// nothing about it. Returns the prefs written and whether the running service
/// took the change now.
///
/// Turning it on also turns auto-restore on: "do everything for me" has that as
/// its obvious follow-through. Not in the manual mode, where nothing comes down
/// by itself. Turning it off is only "don't scan periodically", and leaves
/// auto-restore alone, so a user who turned it on by hand a week ago and forgot
/// doesn't lose it.
pub async fn change_automatic_mode(
    path: &Path,
    current: Prefs,
    on: bool,
    link: &mut impl ServiceLink,
) -> Result<(Prefs, bool)> {
    let mut prefs = current;
    prefs.automatic_mode = on;
    let cascade = on && !prefs.auto_restore && !prefs.manual_only;
    if cascade {
        prefs.auto_restore = true;
    }
    prefs.save(path)?;
    let pushes = if cascade {
        vec![Request::SetAutoRestore { enabled: true }]
    } else {
        Vec::new()
    };
    let live = push_all(link, pushes).await;
    Ok((prefs, live))
}

/// Best effort: whatever the service misses it reads from the file when it
/// starts.
async fn push_all(link: &mut impl ServiceLink, requests: Vec<Request>) -> bool {
    let mut live = true;
    for request in requests {
        match link.send(request).await {
            Ok(taken) => live &= taken,
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "prefs: couldn't push a mode change to the service");
                live = false;
            }
        }
    }
    live
}

fn refused_as_unknown(err: &anyhow::Error) -> bool {
    matches!(
        err.downcast_ref::<IpcError>(),
        Some(IpcError::Unsupported { .. })
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_intervals_refuse_what_the_sliders_cannot_produce() {
        let mut p = Prefs::default();
        p.set_automatic_interval(AutomaticTimer::Scan, 60).unwrap();
        p.set_automatic_interval(AutomaticTimer::Backup, 86400)
            .unwrap();
        assert_eq!(p.automatic_scan_interval_secs, 60);
        assert_eq!(p.automatic_backup_interval_secs, 86400);

        let refused = p
            .set_automatic_interval(AutomaticTimer::Scan, 7200)
            .unwrap_err()
            .to_string();
        assert_eq!(
            refused,
            "the scan interval goes from 1m to 1h, and 2h is outside that"
        );
        assert!(p.set_automatic_interval(AutomaticTimer::Scan, 59).is_err());
        assert!(p
            .set_automatic_interval(AutomaticTimer::Backup, 299)
            .is_err());
        assert_eq!(
            p.automatic_scan_interval_secs, 60,
            "a refusal changes nothing"
        );
        assert_eq!(p.automatic_backup_interval_secs, 86400);
    }

    #[test]
    fn the_wait_before_a_backup_stays_in_range() {
        // A file from before the setting existed.
        let old: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(old.backup_wait(), 5);

        let mut p = Prefs::default();
        p.set_backup_wait(15).unwrap();
        assert_eq!(p.backup_wait(), 15);
        assert_eq!(
            p.set_backup_wait(1).unwrap_err().to_string(),
            "the wait before a backup goes from 3s to 15s, and 1s is outside that"
        );
        assert_eq!(p.backup_wait(), 15, "a refusal changes nothing");

        p.backup_wait_secs = 0;
        assert_eq!(p.backup_wait(), 3);
    }

    #[test]
    fn intervals_print_the_way_people_write_them() {
        assert_eq!(fmt_interval(600), "10m");
        assert_eq!(fmt_interval(3600), "1h");
        assert_eq!(fmt_interval(5400), "1h30m");
        assert_eq!(fmt_interval(90), "1m30s");
        assert_eq!(fmt_interval(86400), "24h");
    }

    /// A service that takes everything, or refuses the manual mode the way one
    /// older than it does, or isn't running.
    struct FakeService {
        sent: Vec<Request>,
        too_old: bool,
        running: bool,
    }

    impl FakeService {
        fn new() -> Self {
            Self {
                sent: Vec::new(),
                too_old: false,
                running: true,
            }
        }
    }

    impl ServiceLink for FakeService {
        async fn send(&mut self, request: Request) -> Result<bool> {
            if self.too_old && matches!(request, Request::SetManualOnly { .. }) {
                return Err(IpcError::Unsupported {
                    op: "set_manual_only".into(),
                }
                .into());
            }
            self.sent.push(request);
            Ok(self.running)
        }
    }

    #[tokio::test]
    async fn manual_mode_tells_the_service_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let mut svc = FakeService::new();

        // No file yet is the headless machine, which syncs both ways: all three move.
        let current = Prefs::load_for_edit_at(&path).unwrap();
        let change = change_sync_mode(&path, current, SyncMode::Manual, &mut svc)
            .await
            .unwrap();
        assert!(matches!(change, ModeChange::Applied { live: true, .. }));
        assert!(matches!(
            svc.sent[0],
            Request::SetManualOnly { enabled: true }
        ));
        assert!(matches!(
            svc.sent[1],
            Request::SetGlobalSync { enabled: false }
        ));
        assert!(matches!(
            svc.sent[2],
            Request::SetAutoRestore { enabled: false }
        ));
        assert_eq!(Prefs::load(&path).unwrap().sync_mode(), SyncMode::Manual);
    }

    #[tokio::test]
    async fn a_service_too_old_for_it_gets_the_file_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let mut prefs = Prefs::default();
        prefs.set_sync_mode(SyncMode::FullSync);
        prefs.save(&path).unwrap();
        let mut svc = FakeService {
            too_old: true,
            ..FakeService::new()
        };

        let change = change_sync_mode(&path, prefs, SyncMode::Manual, &mut svc)
            .await
            .unwrap();
        assert!(matches!(change, ModeChange::ServiceTooOld));
        assert_eq!(Prefs::load(&path).unwrap().sync_mode(), SyncMode::FullSync);
        assert!(
            svc.sent.is_empty(),
            "nothing else was pushed: {:?}",
            svc.sent
        );
    }

    #[tokio::test]
    async fn no_service_running_still_writes_the_mode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let mut svc = FakeService {
            running: false,
            ..FakeService::new()
        };

        let current = Prefs::load_for_edit_at(&path).unwrap();
        let change = change_sync_mode(&path, current, SyncMode::BackupOnly, &mut svc)
            .await
            .unwrap();
        assert!(matches!(change, ModeChange::Applied { live: false, .. }));
        assert_eq!(
            Prefs::load(&path).unwrap().sync_mode(),
            SyncMode::BackupOnly
        );
    }

    #[tokio::test]
    async fn automatic_mode_turns_restore_on_except_in_manual() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let mut prefs = Prefs::default();
        prefs.set_sync_mode(SyncMode::BackupOnly);
        prefs.save(&path).unwrap();
        let mut svc = FakeService::new();

        change_automatic_mode(&path, prefs.clone(), true, &mut svc)
            .await
            .unwrap();
        let after = Prefs::load(&path).unwrap();
        assert!(after.automatic_mode && after.auto_restore);
        assert!(matches!(
            svc.sent[..],
            [Request::SetAutoRestore { enabled: true }]
        ));

        prefs.set_sync_mode(SyncMode::Manual);
        prefs.save(&path).unwrap();
        let mut svc = FakeService::new();
        change_automatic_mode(&path, prefs, true, &mut svc)
            .await
            .unwrap();
        let after = Prefs::load(&path).unwrap();
        assert!(after.automatic_mode && !after.auto_restore);
        assert!(svc.sent.is_empty());
    }

    #[test]
    fn sync_mode_round_trips_through_internal_flags() {
        // Default prefs (both flags false) read as backup-only.
        let mut p = Prefs::default();
        assert_eq!(p.sync_mode(), SyncMode::BackupOnly);

        // FullSync turns both internal flags on.
        p.set_sync_mode(SyncMode::FullSync);
        assert!(p.global_sync);
        assert!(p.auto_restore);
        assert_eq!(p.sync_mode(), SyncMode::FullSync);

        // BackupOnly turns both back off.
        p.set_sync_mode(SyncMode::BackupOnly);
        assert!(!p.global_sync);
        assert!(!p.auto_restore);
        assert_eq!(p.sync_mode(), SyncMode::BackupOnly);

        // global_sync alone (legacy state) still reads as FullSync even if
        // auto_restore happens to be off; global_sync is the deciding flag.
        p.global_sync = true;
        p.auto_restore = false;
        assert_eq!(p.sync_mode(), SyncMode::FullSync);

        // Manual leaves the other two off, whatever they were, and any other
        // mode takes it back off.
        p.set_sync_mode(SyncMode::Manual);
        assert!(p.manual_only);
        assert!(!p.global_sync);
        assert!(!p.auto_restore);
        assert_eq!(p.sync_mode(), SyncMode::Manual);
        p.set_sync_mode(SyncMode::FullSync);
        assert!(!p.manual_only);
        assert_eq!(p.sync_mode(), SyncMode::FullSync);
    }

    #[test]
    fn defaults_match_documented_values() {
        let p = Prefs::default();
        // Existing defaults stay stable. Guards against an accidental flip
        // of a `default_true` when somebody adds a new field.
        assert!(p.close_to_tray);
        // 1.0.0: success notifications are opt-in (the in-app feed + toasts are
        // the default channel); failures notify by default so a silent backup
        // error doesn't slip by unnoticed.
        assert!(!p.notify_on_success);
        assert!(p.notify_on_failure);
        assert!(!p.notify_on_restore_success);
        assert!(p.notify_on_restore_failure);
        // Default on since the "arranque silencioso" change: autostart at login
        // + start hidden (only the tray). The desktop gates the actual hide on
        // the autostart `--silent` flag so a manual launch still shows.
        assert!(p.autostart);
        assert!(p.start_minimised);
        assert!(p.anonymous_telemetry);
        // Opt-out, and independent of `anonymous_telemetry`: Wrapple needs the
        // playtime push to have anything to show, so it ships by default and
        // the Settings copy says what turning it off costs.
        assert!(p.wrapple_telemetry);
        assert!(!p.auto_restore);
        // 1.5.3: toggle off by default. 1.9.14: the single 6h interval was
        // split into a cheap 10-min scan and an expensive 1h hash sweep.
        assert!(!p.automatic_mode);
        assert_eq!(p.automatic_scan_interval_secs, 600);
        assert_eq!(p.automatic_backup_interval_secs, 3600);
        // 1.5.5: conflict backups retained for 14 days by default.
        assert_eq!(p.conflict_retention_days, 14);
        // 1.7.0: cloud-pull poller on by default; activity feed on. The poll
        // cadence stopped being a pref (fixed CLOUD_POLL_INTERVAL_SECS).
        assert!(p.live_activity_visible);
        // Storage-efficiency: "ahorro de datos" defaults to 0.3 (ADR 0018).
        assert_eq!(p.data_saving, 0.3);
        // Dec 2026: nobody has answered the age question yet, so no adult art.
        assert_eq!(p.adult, None);
        assert!(!p.adult_art_shown());
        assert_eq!(p.steamgriddb_key(), None);
    }

    #[test]
    fn adult_art_needs_both_the_age_and_the_switch() {
        let mut p = Prefs {
            adult_art: true,
            ..Prefs::default()
        };
        assert!(!p.adult_art_shown());
        p.adult = Some(false);
        assert!(!p.adult_art_shown());
        p.adult = Some(true);
        assert!(p.adult_art_shown());
        p.steamgriddb_key = Some("  ".into());
        assert_eq!(p.steamgriddb_key(), None);
        p.steamgriddb_key = Some(" abc ".into());
        assert_eq!(p.steamgriddb_key(), Some("abc"));
    }

    /// A prefs file that predates the `autostart` field must not read as "the
    /// user turned login start off". It used to, through a plain
    /// `#[serde(default)]`, and the desktop acted on that value by taking the
    /// sync service out of login start on the next launch (issue #29).
    #[test]
    fn a_missing_autostart_key_is_not_a_no() {
        let legacy = r#"{ "close_to_tray": true }"#;
        let parsed: Prefs = serde_json::from_str(legacy).expect("legacy prefs parse");
        assert!(parsed.autostart, "a missing key must mean the default");
        assert_eq!(parsed.autostart, Prefs::default().autostart);
    }

    #[test]
    fn a_switch_moves_its_own_field_and_no_other() {
        use NotificationSwitch::*;
        for switch in [
            BackupSuccess,
            BackupProblems,
            RestoreSuccess,
            RestoreProblems,
            GameActivity,
            Updates,
        ] {
            let mut on = Prefs::default();
            on.set_notification_switch(switch, true);
            let mut off = Prefs::default();
            off.set_notification_switch(switch, false);
            assert_ne!(on.notification_switches(), off.notification_switches());
            let mut again = on.clone();
            again.set_notification_switch(switch, false);
            assert_eq!(again.notification_switches(), off.notification_switches());
        }
    }

    /// The window saves from a copy in memory. If that copy is older than a
    /// change made from the CLI or the Decky plugin, the change has to survive.
    #[test]
    fn a_save_from_the_window_keeps_the_services_switches() {
        let mut current = Prefs::default();
        current.set_notification_switch(NotificationSwitch::GameActivity, true);
        current.set_notification_switch(NotificationSwitch::Updates, false);
        let mut stale = Prefs {
            close_to_tray: !current.close_to_tray,
            ..Prefs::default()
        };
        stale.keep_notification_switches(&current);
        assert_eq!(
            stale.notification_switches(),
            current.notification_switches()
        );
        assert_ne!(stale.close_to_tray, current.close_to_tray);
    }

    /// The update notice used to ride on `notify_on_failure`, like the stuck
    /// restore below.
    #[test]
    fn update_notices_inherit_the_old_failure_switch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{ "notify_on_failure": false }"#).unwrap();
        assert!(!Prefs::load(&path).unwrap().notify_on_update);
        std::fs::write(&path, r#"{ "notify_on_failure": true }"#).unwrap();
        assert!(Prefs::load(&path).unwrap().notify_on_update);
        std::fs::write(
            &path,
            r#"{ "notify_on_failure": false, "notify_on_update": true }"#,
        )
        .unwrap();
        assert!(Prefs::load(&path).unwrap().notify_on_update);
    }

    /// The stuck-restore notice used to ride on `notify_on_failure`. A file from
    /// before the split keeps that answer; one written after it says its own.
    #[test]
    fn restore_failure_notices_inherit_the_old_failure_switch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");

        std::fs::write(&path, r#"{ "notify_on_failure": false }"#).unwrap();
        assert!(!Prefs::load(&path).unwrap().notify_on_restore_failure);

        std::fs::write(&path, r#"{ "notify_on_failure": true }"#).unwrap();
        assert!(Prefs::load(&path).unwrap().notify_on_restore_failure);

        std::fs::write(
            &path,
            r#"{ "notify_on_failure": false, "notify_on_restore_failure": true }"#,
        )
        .unwrap();
        assert!(Prefs::load(&path).unwrap().notify_on_restore_failure);
    }

    #[test]
    fn pre_153_json_deserialises_with_new_defaults() {
        // Shape of a prefs.json written by 1.5.2 (no `automatic_mode` or the
        // interval fields). The `#[serde(default)]` and
        // `#[serde(default = "...")]` attributes must fill them in
        // transparently.
        let legacy = r#"{
            "close_to_tray": true,
            "notify_on_success": true,
            "notify_on_failure": true,
            "autostart": false,
            "start_minimised": false,
            "seen_tray_hint": false,
            "anonymous_telemetry": false,
            "language": null,
            "auto_restore": false,
            "last_update_notified_version": null
        }"#;
        let parsed: Prefs =
            serde_json::from_str(legacy).expect("legacy prefs.json should still parse");
        assert!(!parsed.automatic_mode);
        assert_eq!(parsed.automatic_scan_interval_secs, 600);
        assert_eq!(parsed.automatic_backup_interval_secs, 3600);
    }

    /// 1.9.14: a `prefs.json` written by 1.9.13 still carries the old
    /// `automatic_scan_interval_hours` key. We deliberately *don't* migrate
    /// it (its value conflated scan + hash), so it's an unknown field serde
    /// must silently drop, and the new interval fields take their defaults.
    #[test]
    fn pre_1914_scan_interval_hours_is_dropped_not_migrated() {
        let legacy = r#"{
            "automatic_mode": true,
            "automatic_scan_interval_hours": 12
        }"#;
        let parsed: Prefs =
            serde_json::from_str(legacy).expect("1.9.13 prefs.json should still parse");
        assert!(parsed.automatic_mode);
        // Old value (12h) is gone; new fields are at their defaults, not 12.
        assert_eq!(parsed.automatic_scan_interval_secs, 600);
        assert_eq!(parsed.automatic_backup_interval_secs, 3600);
    }

    #[test]
    fn a_prefs_file_from_before_the_switch_keeps_our_own_title_bar() {
        // The absent key has to read as "the app draws it". Were the default the
        // other way, every existing install would come back wearing the system
        // bar after an update, which is a change nobody asked for.
        let before: Prefs = serde_json::from_str(r#"{ "close_to_tray": true }"#)
            .expect("a prefs.json without the key should still parse");
        assert!(!before.system_titlebar);

        let asked = Prefs {
            system_titlebar: true,
            ..Prefs::default()
        };
        let round_tripped: Prefs =
            serde_json::from_str(&serde_json::to_string(&asked).unwrap()).unwrap();
        assert!(round_tripped.system_titlebar);
    }

    #[test]
    fn round_trip_preserves_non_default_automatic_mode() {
        let p = Prefs {
            automatic_mode: true,
            automatic_scan_interval_secs: 120,
            automatic_backup_interval_secs: 7200,
            ..Prefs::default()
        };
        let json = serde_json::to_string(&p).expect("serialising prefs");
        let back: Prefs = serde_json::from_str(&json).expect("round-trip");
        assert!(back.automatic_mode);
        assert_eq!(back.automatic_scan_interval_secs, 120);
        assert_eq!(back.automatic_backup_interval_secs, 7200);
    }

    /// 1.5.5 backwards compatibility: a `prefs.json` written by 1.5.4, without
    /// the new field, still loads and takes the 14-day default without losing the
    /// rest of its fields.
    #[test]
    fn pre_155_json_deserialises_with_conflict_retention_default() {
        let legacy = r#"{
            "close_to_tray": true,
            "notify_on_success": true,
            "notify_on_failure": true,
            "autostart": false,
            "start_minimised": false,
            "seen_tray_hint": false,
            "anonymous_telemetry": false,
            "language": null,
            "auto_restore": true,
            "last_update_notified_version": null,
            "automatic_mode": true,
            "automatic_scan_interval_hours": 6
        }"#;
        let parsed: Prefs =
            serde_json::from_str(legacy).expect("1.5.4 prefs.json should still parse");
        assert_eq!(parsed.conflict_retention_days, 14);
        assert!(parsed.auto_restore);
        assert!(parsed.automatic_mode);
        // A file written before the switch existed must read as "on": every
        // install that predates it was already shipping playtime, and silently
        // flipping it off would empty their recap on upgrade.
        assert!(parsed.wrapple_telemetry);
        // ...and it must NOT inherit the diagnostics flag, which is `false` here.
        assert!(!parsed.anonymous_telemetry);
    }

    /// The critical invariant from 1.5.3: the deserialiser must NOT couple
    /// `automatic_mode` and `auto_restore`. The cascade ("turning automatic mode
    /// on also turns auto_restore on") lives in the `set_automatic_mode` Tauri
    /// command (`crates/hoard-desktop/src/commands/prefs.rs`), not in `Prefs`. If one
    /// day somebody tries to "simplify" by deriving one from the other in the
    /// type, this test has to break and force a conversation.
    #[test]
    fn automatic_mode_true_in_json_does_not_force_auto_restore() {
        // Only `automatic_mode = true`; everything else defaults.
        let json = r#"{"automatic_mode": true}"#;
        let parsed: Prefs = serde_json::from_str(json)
            .expect("minimal prefs.json with only automatic_mode should parse");
        assert!(parsed.automatic_mode, "automatic_mode should be true");
        assert!(
            !parsed.auto_restore,
            "auto_restore must remain false; cascade lives in the Tauri command, not the deserialiser",
        );
        // Belt and braces: the round trip respects the independence too.
        let json2 = serde_json::to_string(&parsed).unwrap();
        let back: Prefs = serde_json::from_str(&json2).unwrap();
        assert!(back.automatic_mode);
        assert!(!back.auto_restore);
    }

    /// A crash inside the old truncate-then-write left exactly this: a file
    /// that exists and is empty. Loading has to survive it (it already did),
    /// and the record of what it costs the user lives here.
    #[test]
    fn a_zero_byte_prefs_file_loads_as_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, b"").unwrap();

        let p = Prefs::load(&path).expect("a 0-byte prefs.json must not fail the load");

        assert_eq!(p.sync_mode(), Prefs::default().sync_mode());
        assert_eq!(p.close_to_tray, Prefs::default().close_to_tray);
    }

    /// The other half of a torn write: some bytes made it, the closing brace
    /// didn't.
    #[test]
    fn a_truncated_prefs_file_loads_as_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, br#"{"close_to_tray": fal"#).unwrap();

        let p = Prefs::load(&path).expect("a truncated prefs.json must not fail the load");

        assert_eq!(p.close_to_tray, Prefs::default().close_to_tray);
    }

    /// The fix proper: saving replaces the file in one step, so the reload sees
    /// the whole thing and no temp file is left in the state dir.
    #[test]
    fn saving_over_a_corrupt_file_writes_it_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, b"").unwrap();

        let mut p = Prefs::default();
        p.set_sync_mode(SyncMode::FullSync);
        p.close_to_tray = !Prefs::default().close_to_tray;
        p.save(&path).unwrap();

        let back = Prefs::load(&path).unwrap();
        assert_eq!(back.sync_mode(), SyncMode::FullSync);
        assert_eq!(back.close_to_tray, p.close_to_tray);

        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, vec!["prefs.json".to_string()]);
    }

    /// Saving into a state dir that doesn't exist yet is the first-run path;
    /// the atomic write has to keep doing the `create_dir_all` the old one did.
    #[test]
    fn saving_creates_the_state_dir_on_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("prefs.json");

        Prefs::default().save(&path).unwrap();

        assert!(Prefs::load(&path).is_ok());
    }

    #[test]
    fn conflict_retention_validates_its_range() {
        let mut p = Prefs {
            backup_wait_secs: 0,
            ..Prefs::default()
        };
        p.set_conflict_retention_days(30).unwrap();
        assert_eq!(p.conflict_retention_days, 30);
        assert!(p.set_conflict_retention_days(0).is_err());
        assert!(p.set_conflict_retention_days(400).is_err());

        p.set_sync_mode(SyncMode::FullSync);
        let wire = p.sync_prefs();
        assert_eq!(wire.mode, "full_sync");
        assert_eq!(wire.backup_wait_secs, 3);
        assert_eq!(wire.conflict_retention_days, 30);
    }
}
