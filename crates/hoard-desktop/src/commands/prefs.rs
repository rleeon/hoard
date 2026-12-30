//! User-preference commands.
//!
//! Prefs are loaded from disk on every read because the file is small
//! (a few hundred bytes) and the user can edit it externally if they really
//! want to. Writes go through a Mutex so that concurrent toggles from the
//! Settings page don't race against each other.
//!
//! `set_autostart` is a thin wrapper that pokes the autostart plugin and
//! mirrors the resulting state into prefs so the UI reflects reality even if
//! the user disabled the launcher entry from outside Hoard.

use hoard_agent::prefs::{AutomaticTimer, ModeChange, Prefs, ServiceLink, SyncMode};
use hoard_core::ipc::{NoticeRow, NotificationSwitch, Request};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::commands::agent::push_pref;
use crate::commands::automatic;
use crate::commands::error::AppError;
use crate::state::AppState;
use crate::tray::{TrayController, TrayState};

/// Read the prefs file from disk. Cheap; called by the Settings page on mount.
#[tauri::command]
pub fn get_prefs() -> Result<Prefs, String> {
    let (prefs, _) = Prefs::load_default().map_err(|e| e.to_string())?;
    Ok(prefs)
}

/// Flips a notification switch. It goes to the service and not through
/// [`save_prefs`] because the CLI and the Decky plugin move the same switches: one
/// writer is what keeps a window with an old copy from undoing them.
#[tauri::command]
pub async fn set_notification_switch(
    state: State<'_, AppState>,
    switch: NotificationSwitch,
    enabled: bool,
) -> Result<(), String> {
    state
        .daemon
        .set_notification_switch(switch, enabled)
        .await
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// The latest notices, for the table under the switches.
#[tauri::command]
pub async fn notice_log(state: State<'_, AppState>) -> Result<Vec<NoticeRow>, String> {
    state
        .daemon
        .notice_log()
        .await
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn clear_notice_log(state: State<'_, AppState>) -> Result<(), String> {
    let cleared = state.daemon.request(Request::ClearNoticeLog).await;
    cleared.map(|_| ()).map_err(|e| format!("{e:#}"))
}

/// Tracks again the folder a notice says the AI let go of.
#[tauri::command]
pub async fn undo_notice(state: State<'_, AppState>, id: u64) -> Result<(), String> {
    let undone = state.daemon.request(Request::UndoNotice { id }).await;
    undone.map(|_| ()).map_err(|e| format!("{e:#}"))
}

/// The welcome window, which tells what the AI models send, has been read.
#[tauri::command]
pub fn mark_ai_notice_seen() -> Result<(), String> {
    Prefs::mark_ai_notice_seen()
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// Persist a new prefs object. We replace wholesale rather than merging
/// individual fields: the form on the frontend always submits the full
/// object so there's nothing to lose, and partial-update semantics tend to
/// surprise users who edit prefs.json by hand.
///
/// Side-effect: if `auto_restore` changed, push the new value into the sync
/// service's engine (`Request::SetAutoRestore`). The engine applies it to its
/// config and, on a `false → true` flip, kicks an immediate reconciliation
/// sweep so the user doesn't have to restart anything to see the new
/// behaviour. Failures here are non-fatal: prefs.json is already saved, and
/// the service reads the same file the next time it starts its engine.
#[tauri::command]
pub async fn save_prefs(
    app: AppHandle,
    state: State<'_, AppState>,
    mut prefs: Prefs,
) -> Result<Prefs, String> {
    let path = Prefs::default_path().map_err(|e| e.to_string())?;
    let prev = Prefs::load(&path).ok();
    if let Some(current) = &prev {
        prefs.keep_notification_switches(current);
        prefs.keep_ai_notice(current);
    }
    prefs.save(&path).map_err(|e| e.to_string())?;

    if prev.as_ref().map(|p| &p.language) != Some(&prefs.language) {
        app.state::<TrayController>().retitle(&app);
    }

    let auto_restore_changed = match &prev {
        Some(p) => p.auto_restore != prefs.auto_restore,
        // No prior file (first save ever) → treat current value as "new"
        // so the agent picks it up even if it was already running.
        None => true,
    };
    if auto_restore_changed {
        push_pref(
            &state,
            Request::SetAutoRestore {
                enabled: prefs.auto_restore,
            },
        )
        .await;
    }

    let global_sync_changed = match &prev {
        Some(p) => p.global_sync != prefs.global_sync,
        None => true,
    };
    if global_sync_changed {
        push_pref(
            &state,
            Request::SetGlobalSync {
                enabled: prefs.global_sync,
            },
        )
        .await;
    }

    let backup_on_close_changed = match &prev {
        Some(p) => p.backup_on_close != prefs.backup_on_close,
        None => true,
    };
    if backup_on_close_changed {
        push_pref(
            &state,
            Request::SetBackupOnClose {
                enabled: prefs.backup_on_close,
            },
        )
        .await;
    }

    let backup_wait_changed = match &prev {
        Some(p) => p.backup_wait() != prefs.backup_wait(),
        None => true,
    };
    if backup_wait_changed {
        push_pref(
            &state,
            Request::SetBackupWait {
                secs: prefs.backup_wait(),
            },
        )
        .await;
    }

    // No request of its own: the service pauses and resumes those games as it
    // reads its watch list again.
    if prev.is_some_and(|p| p.steam_games != prefs.steam_games) {
        state.daemon.notify_reload().await;
    }
    Ok(prefs)
}

/// Flip the sidebar's "Sync" toggle (sync global). Distinct from
/// `set_automatic_mode`: it doesn't start any scheduler and doesn't cascade
/// `auto_restore`. It just persists `global_sync` and pushes it into the
/// service's engine so the change takes effect without a restart. On a
/// `false → true` flip the engine sweeps immediately, pulling any outdated
/// save even mid-session.
#[tauri::command]
pub async fn set_global_sync(state: State<'_, AppState>, enabled: bool) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs.global_sync = enabled;
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;

    push_pref(&state, Request::SetGlobalSync { enabled }).await;

    Ok(prefs)
}

/// Set the single user-facing operating mode (Settings' mode picker and the
/// onboarding). What it writes and what the service is told is shared with
/// `hoard config set sync.mode`: see [`hoard_agent::prefs::change_sync_mode`].
#[tauri::command]
pub async fn set_sync_mode(state: State<'_, AppState>, mode: SyncMode) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let current = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    let change = hoard_agent::prefs::change_sync_mode(&path, current, mode, &mut AppLink(&state))
        .await
        .map_err(|e| AppError::plain(e.to_string()))?;
    match change {
        ModeChange::Applied { prefs, .. } => Ok(prefs),
        ModeChange::ServiceTooOld => Err(AppError::new(
            "common.error_title",
            "settings.mode_manual_service_old",
        )),
    }
}

/// The service as the app reaches it, for the mode changes it shares with the CLI.
struct AppLink<'a>(&'a AppState);

impl ServiceLink for AppLink<'_> {
    async fn send(&mut self, request: Request) -> anyhow::Result<bool> {
        self.0.daemon.request(request).await.map(|_| true)
    }
}

/// Enable or disable **the app's** autostart entry: whether the window opens at
/// login. We toggle via the plugin and only then mirror the new value into
/// prefs: if the OS rejects the change (no permission, sandboxed environment) we
/// surface the error and leave prefs untouched so the UI stays honest.
///
/// The sync service's login start is a different switch entirely; see
/// [`set_service_autostart`].
#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    if !app_autostart_supported() {
        return Err(
            "Inside the Flatpak the window can't open at login; the sync service's \
             switch is what starts Hoard there."
                .into(),
        );
    }

    // On Linux the autostart plugin writes `~/.config/autostart/<app>.desktop`
    // but does *not* create the directory itself, and on a fresh XDG profile that
    // folder often doesn't exist yet, so `enable()` fails and autostart never
    // takes. Create it up front so enabling is reliable.
    #[cfg(target_os = "linux")]
    if enabled {
        ensure_autostart_dir();
    }

    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|e| format!("Couldn't update autostart: {e}"))?;
    #[cfg(target_os = "linux")]
    if enabled {
        settle_autostart_entry(&app.package_info().name);
    }

    // Re-query rather than trusting our own input: the plugin sometimes
    // refuses on Linux distros without a `~/.config/autostart` directory and
    // we want to reflect that.
    let actually_enabled = manager
        .is_enabled()
        .map_err(|e| format!("Couldn't read autostart status: {e}"))?;

    let path = Prefs::default_path().map_err(|e| e.to_string())?;
    let mut prefs = Prefs::load(&path).map_err(|e| e.to_string())?;
    prefs.autostart = actually_enabled;
    prefs.save(&path).map_err(|e| e.to_string())?;

    // The sync service is **not** touched here. It used to be: one switch drove
    // both login entries, and reaffirming it at every window start meant a value
    // read off disk could run `systemctl --user disable --now` on a service the
    // terminal had installed. Opening the window was a `hoard sync stop`.
    //
    // Whether the service starts at login is not a preference. It is whether the
    // unit is installed, and that has its own switch (`set_service_autostart`)
    // and its own command (`hoard sync autostart`), both writing to the same
    // place.
    Ok(actually_enabled)
}

/// Finishes moving an install from an older release, with somebody there.
///
/// The service moves what it can on its own (`hoardd::setup::Health`), but a
/// `.deb`, an `.rpm` or an MSI only come off with an administrator's password,
/// and asking for one needs a window. So when the app opens on such a machine it
/// hands over to Hoard Setup, which asks, finishes the move and opens the app
/// again.
///
/// The same hand-over records an app that was downloaded and opened without
/// Setup (`Health::unrecorded`). Nothing else will: the service never updates
/// it, and the bare Windows `.exe` has no service to sync with at all. Setup
/// gets the app's own file and its version, so the core comes from the same
/// release and the app isn't downloaded twice.
///
/// Once per machine. Somebody who cancels the prompt is keeping their package,
/// and that is respected: it stays the app, the core goes on updating itself,
/// and Hoard Setup from the website or the update button asks again only when
/// they go looking for it.
///
/// In the background and best-effort: it may not delay or bring down the
/// window's start. Never from a development build, which is not an install.
pub(crate) fn finish_older_install() {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let health = hoardd::setup::health().await;
        let current = hoard_agent::update::current();
        let mut args = vec!["--repair".to_string()];
        let why = if health.needs_admin() {
            format!(
                "an older install needs an administrator ({})",
                health.describe()
            )
        } else if health.unrecorded() {
            let Some(app) = hoardd::setup::running_app() else {
                return;
            };
            args.extend(["--version".to_string(), current.to_string()]);
            if let hoardd::setup::RunningApp::File(file) = &app {
                if let Some(file) = file.to_str() {
                    args.extend(["--app".to_string(), file.to_string()]);
                }
            }
            format!("nothing records this install ({app:?})")
        } else {
            return;
        };
        let Ok(marker) =
            hoard_agent::config::CliConfig::state_dir().map(|d| d.join("setup-repair-asked"))
        else {
            return;
        };
        // Logged after the marker: before, every launch said "opening Hoard
        // Setup" and only the first one did, which read as a loop in the
        // Bazzite report's logs.
        if marker.exists() {
            return;
        }
        tracing::info!(reason = %why, "opening Hoard Setup");
        let _ = std::fs::write(&marker, b"");
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let launched = match hoardd::setup::fetch_setup(current).await {
            Ok(exe) => hoardd::setup::launch_setup(&exe, &args),
            Err(err) => Err(err),
        };
        if let Err(err) = launched {
            // Nobody was asked, so the one question is still owed.
            let _ = std::fs::remove_file(&marker);
            tracing::warn!(error = %format!("{err:#}"), "couldn't open Hoard Setup to finish the move");
        }
    });
}

/// How the sync service's login start actually went, for the window to show.
///
/// The interesting field is `unsupported`: a machine where login start can't be
/// declared at all (an AppImage that can't leave a stable copy of the daemon, a
/// box without systemd). That used to end in a `tracing::warn!` inside the
/// service, so the Settings switch read "on" while the sync only ever ran with
/// the window open, and the user had nothing to look at. It is `None` when
/// login start is registered, and when it's off because the user turned it off.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ServiceAutostart {
    /// Whether the sync service is registered for login start. Probed from the
    /// service manager, never mirrored from a pref: `hoard sync autostart` moves
    /// the same switch, so a remembered flag would go stale behind the window.
    pub enabled: bool,
    /// Which service manager took it (`"systemd --user"`, `"Task Scheduler"`,
    /// `"Startup entry (HKCU Run)"`). The one that *actually* took it: on
    /// Windows the task and the Run entry are two different answers.
    pub manager: Option<String>,
    /// Unit / label / task name, for a user who wants to ask the OS directly.
    pub unit: Option<String>,
    /// Typed reason there is no login start here, if there isn't one:
    /// `"no_stable_path"` / `"no_service_manager"`. The sentence comes from
    /// i18n keyed on this; the raw text is in `detail`.
    pub unsupported: Option<String>,
    /// Raw failure text, for the detail line and for a bug report. `None` when
    /// nothing failed.
    pub detail: Option<String>,
}

/// Last outcome of registering the service for login start.
///
/// Cached rather than probed on demand, because probing honestly would mean
/// doing the work: whether an AppImage can leave a stable copy of the daemon is
/// only answered by trying. This is what really happened on the last attempt: at
/// app start, and on every flip of the switch.
fn service_autostart_slot() -> &'static std::sync::Mutex<ServiceAutostart> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<ServiceAutostart>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(ServiceAutostart::default()))
}

fn record_service_autostart(state: ServiceAutostart) {
    let mut slot = service_autostart_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *slot = state;
}

/// What the Settings page reads: whether the sync service starts at login, plus
/// whatever the last attempt had to say about it.
///
/// `enabled` is **probed** and the rest is remembered. Probing honestly means
/// doing the work (whether an AppImage can leave a stable copy of the daemon is
/// only answered by trying), so the reason a registration failed is cached from
/// the attempt; but whether the unit is there right now is one cheap look, and it
/// has to be a look, because `hoard sync start` and `hoard sync autostart` move
/// the same switch from outside this process.
#[tauri::command]
pub async fn service_autostart_state() -> ServiceAutostart {
    let installed = hoardd::autostart::installed().await;
    let mut state = service_autostart_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    state.enabled = installed;
    // A cached failure describes an attempt that is over. Once the unit is
    // there, keeping the old excuse on screen would be the switch reading "on"
    // next to a sentence saying it can't be.
    if installed {
        state.unsupported = None;
        state.detail = None;
    }
    state
}

/// The Settings switch for the sync service's login start, and the twin of
/// `hoard sync autostart` in the terminal. Both write to the same place: the
/// service manager.
///
/// Awaited rather than fired off, unlike the app's own entry: the user is
/// standing in front of the switch they just flipped, and a failure has to be
/// known by the time this returns or the page has nothing to show.
#[tauri::command]
pub async fn set_service_autostart(enabled: bool) -> Result<ServiceAutostart, String> {
    Ok(apply_service_autostart(enabled).await)
}

/// Register (or remove) the sync service's login start and record how it went.
///
/// Turning it **on** is `install`, not `ensure_installed`: declaring a unit and
/// leaving the sync stopped until the next login is not what anybody means by
/// flipping this switch, and it left the window unable to reach the state
/// `hoard sync start` reaches in one word. Turning it **off** removes the login
/// entry and leaves a running sync alone; stopping it now is `hoard sync stop`.
///
/// Returns the outcome instead of only logging it, because the Settings toggle
/// waits on it and a failure that only reaches the log is a switch that reads
/// "on" next to a sync that never starts.
pub(crate) async fn apply_service_autostart(enabled: bool) -> ServiceAutostart {
    let outcome = if enabled {
        hoardd::autostart::install().await.map(|i| {
            tracing::info!(
                manager = i.manager,
                unit = i.id,
                "sync service set to start at login"
            );
            ServiceAutostart {
                enabled,
                manager: Some(i.manager.to_string()),
                unit: Some(i.id.to_string()),
                unsupported: None,
                detail: None,
            }
        })
    } else {
        hoardd::autostart::uninstall().await.map(|removed| {
            if removed {
                tracing::info!("sync service removed from login start");
            }
            ServiceAutostart {
                enabled,
                ..Default::default()
            }
        })
    };
    let state = match outcome {
        Ok(state) => state,
        Err(err) => {
            let detail = format!("{err:#}");
            let unsupported = hoardd::autostart::unsupported_reason(&err);
            tracing::warn!(
                error = %detail,
                enabled,
                unsupported = unsupported.map(|u| u.as_str()).unwrap_or("-"),
                "the sync service won't start at login"
            );
            ServiceAutostart {
                enabled,
                manager: None,
                unit: None,
                unsupported: unsupported.map(|u| u.as_str().to_string()),
                detail: Some(detail),
            }
        }
    };
    record_service_autostart(state.clone());
    state
}

/// Best-effort creation of the XDG autostart directory
/// (`$XDG_CONFIG_HOME/autostart`, defaulting to `~/.config/autostart`). The
/// autostart plugin drops a `.desktop` file in here but won't `mkdir -p` the
/// parent, so on a clean profile enabling autostart silently fails. We
/// swallow errors: if we can't create it the subsequent `enable()` will
/// surface a real error to the caller.
#[cfg(target_os = "linux")]
pub(crate) fn ensure_autostart_dir() {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")));
    if let Some(base) = base {
        let dir = base.join("autostart");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!(error = %e, path = %dir.display(), "couldn't create autostart dir");
        }
    }
}

/// What the window's login entry starts it with (the plugin's `init` in
/// `lib.rs`): at login it stays in the tray.
pub(crate) const AUTOSTART_ARGS: [&str; 1] = ["--silent"];

/// What follows every `enable()`, which writes the login entry with the path of
/// whichever copy is running: the entry goes to the installed app (the copy
/// updates replace), then through DroidDeck's launcher if that started us.
#[cfg(target_os = "linux")]
pub(crate) fn settle_autostart_entry(app_name: &str) {
    if let Some(installed) = hoard_agent::install::recorded_app() {
        hoard_agent::install::fetch::repoint_app_autostart(&installed);
    }
    route_autostart_through_launcher(app_name);
}

/// How DroidDeck (SteamOS inside an Android app) starts an AppImage.
#[cfg(target_os = "linux")]
const DROIDDECK_LAUNCHER: &str = "/usr/local/bin/droiddeck-appimage-run";

/// Sends the window's login entry through DroidDeck's launcher, when that is
/// what started us. Called after every `enable()`, which writes the entry anew.
///
/// DroidDeck unpacks an AppImage once and runs `<folder>/app/AppRun` through
/// its launcher, with `APPDIR` set and `APPIMAGE` unset. Finding no `APPIMAGE`,
/// the plugin writes the binary inside that folder, so the entry would start it
/// bare at login: without the launcher's environment, without the AppImage's
/// own hook, and an x86-64 image without the emulator that runs it on the phone.
#[cfg(target_os = "linux")]
pub(crate) fn route_autostart_through_launcher(app_name: &str) {
    let launcher = std::path::Path::new(DROIDDECK_LAUNCHER);
    let Some(folder) = droiddeck_folder(
        std::env::var_os("APPDIR").as_deref(),
        std::env::var_os("APPIMAGE").is_some(),
        launcher,
    ) else {
        return;
    };
    let Some(folder) = desktop_exec_arg(&folder.to_string_lossy()) else {
        return;
    };
    // Where the plugin writes it, whatever `XDG_CONFIG_HOME` says.
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let entry = std::path::PathBuf::from(home)
        .join(".config/autostart")
        .join(format!("{app_name}.desktop"));
    let Ok(text) = std::fs::read_to_string(&entry) else {
        return;
    };
    let exec = format!("{DROIDDECK_LAUNCHER} {folder} {}", AUTOSTART_ARGS.join(" "));
    let routed = with_exec(&text, &exec);
    if routed == text {
        return;
    }
    match std::fs::write(&entry, routed) {
        Ok(()) => tracing::info!(
            entry = %entry.display(),
            "autostart entry routed through DroidDeck's launcher"
        ),
        Err(e) => tracing::warn!(
            error = %e,
            entry = %entry.display(),
            "couldn't route the autostart entry through DroidDeck's launcher"
        ),
    }
}

/// The folder DroidDeck's launcher was handed, if it is what started us.
#[cfg(target_os = "linux")]
fn droiddeck_folder(
    appdir: Option<&std::ffi::OsStr>,
    appimage: bool,
    launcher: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let appdir = std::path::Path::new(appdir?);
    let theirs = !appimage
        && launcher.is_file()
        && appdir.file_name()? == "app"
        && appdir.join("AppRun").is_file();
    theirs.then(|| appdir.parent().map(std::path::Path::to_path_buf))?
}

/// One argument of a desktop entry's `Exec`, quoted when it has to be. The
/// entry's string escapes come off before the quoting is read, hence the
/// doubled backslashes. `None` for what can't go on one line.
#[cfg(target_os = "linux")]
fn desktop_exec_arg(arg: &str) -> Option<String> {
    const RESERVED: &[char] = &[
        ' ', '\t', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`',
    ];
    if arg.contains(['\n', '\r']) {
        return None;
    }
    let arg = arg.replace('%', "%%");
    if !arg.contains(RESERVED) {
        return Some(arg);
    }
    let mut quoted = String::from("\"");
    for ch in arg.chars() {
        match ch {
            '"' | '`' | '$' => {
                quoted.push_str("\\\\");
                quoted.push(ch);
            }
            '\\' => quoted.push_str("\\\\\\\\"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    Some(quoted)
}

#[cfg(target_os = "linux")]
fn with_exec(entry: &str, exec: &str) -> String {
    let mut out = entry
        .lines()
        .map(|l| {
            if l.starts_with("Exec=") {
                format!("Exec={exec}")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if entry.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Read whether autostart is currently enabled. Used on the Settings page
/// load so we don't trust a stale value in prefs.json.
#[tauri::command]
pub fn is_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    if !app_autostart_supported() {
        return Ok(false);
    }
    app.autolaunch()
        .is_enabled()
        .map_err(|e| format!("Couldn't read autostart status: {e}"))
}

/// Whether the window can open itself at login. Not from inside a Flatpak: the
/// plugin writes `$HOME/.config/autostart/Hoard.desktop` (it ignores
/// `$XDG_CONFIG_HOME`), which under `--filesystem=host` is the **host's** file,
/// and points it at `/app/bin/hoard-desktop`, a path that only exists in the
/// sandbox. On a machine with the .deb too, every Flatpak start overwrote the
/// .deb's own entry with it (06-10-2026). The portal that would do this
/// properly keeps one entry per app, and the sync service already owns it.
pub(crate) fn app_autostart_supported() -> bool {
    !hoard_agent::install::running_under_flatpak()
}

/// Settings hides the app's two login rows when this says no.
#[tauri::command]
pub fn app_autostart_available() -> bool {
    app_autostart_supported()
}

/// Flips the sidebar's automatic-mode toggle. The prefs side, auto-restore
/// cascade included, is shared with `hoard config set detection.auto`
/// ([`hoard_agent::prefs::change_automatic_mode`]); what stays here is starting
/// or stopping the app's own schedulers, the fallback for an older service.
///
/// Errors are returned as `AppError` so the frontend `showError` flow
/// handles them uniformly with the rest of the 1.5.3 command surface.
#[tauri::command]
pub async fn set_automatic_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let current = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;

    tracing::info!(enabled, "automatic mode: switched from the app");
    let (prefs, _) =
        hoard_agent::prefs::change_automatic_mode(&path, current, enabled, &mut AppLink(&state))
            .await
            .map_err(|e| AppError::plain(e.to_string()))?;

    if enabled {
        automatic::start(
            &app,
            prefs.automatic_scan_interval_secs,
            prefs.automatic_backup_interval_secs,
        );
    } else {
        automatic::stop(&app);
    }

    Ok(prefs)
}

/// Persist a new detection-scan interval (in seconds) for automatic mode.
/// Caller is the Settings slider; range is 60..=3600 (1 min to 1 h), and the
/// scan is the cheap, metadata-only half so it's allowed to run often. If the
/// toggle is on we restart the schedulers so the new cadence applies
/// immediately (and, thanks to `automatic::start`'s tick-on-start, a scan
/// fires right after saving).
#[tauri::command]
pub async fn set_scan_interval(app: AppHandle, secs: u64) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs
        .set_automatic_interval(AutomaticTimer::Scan, secs)
        .map_err(|e| AppError::plain(e.to_string()))?;
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;

    if prefs.automatic_mode {
        automatic::start(
            &app,
            prefs.automatic_scan_interval_secs,
            prefs.automatic_backup_interval_secs,
        );
    }

    Ok(prefs)
}

/// Persist a new backup-sweep interval (in seconds) for automatic mode.
/// Caller is the Settings slider; range is 300..=86400 (5 min to 24 h), and the
/// sweep re-hashes file bytes so it's the expensive half and runs rarely. The
/// agent staggers the per-save work across an effective window that grows with
/// the total save footprint, so this is the *nominal* cadence, not a hard
/// ceiling on a large set. Restarts the schedulers if the toggle is on.
#[tauri::command]
pub async fn set_backup_interval(app: AppHandle, secs: u64) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs
        .set_automatic_interval(AutomaticTimer::Backup, secs)
        .map_err(|e| AppError::plain(e.to_string()))?;
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;

    if prefs.automatic_mode {
        automatic::start(
            &app,
            prefs.automatic_scan_interval_secs,
            prefs.automatic_backup_interval_secs,
        );
    }

    Ok(prefs)
}

/// Persist whether the floating ActivityFeed panel renders. Pure state
/// flip, with no side effects beyond writing prefs.json. The frontend reads the
/// new value through the standard prefs store subscription.
#[tauri::command]
pub async fn set_live_activity_visible(visible: bool) -> Result<Prefs, AppError> {
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs.live_activity_visible = visible;
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;
    Ok(prefs)
}

/// Persist a new retention window (in days) for per-save conflict backups.
/// Caller is the Settings slider; range is 1..=30. The agent reads this
/// value on its next auto-restore sweep, so no live restart is needed.
#[tauri::command]
pub async fn set_conflict_retention(_app: AppHandle, days: u32) -> Result<Prefs, AppError> {
    if !(1..=30).contains(&days) {
        return Err(AppError::plain(format!(
            "conflict retention out of range: {days} (expected 1..=30)"
        )));
    }
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs.conflict_retention_days = days;
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;
    Ok(prefs)
}

/// Persist the "ahorro de datos" knob `k ∈ [0,1]` (ADR 0018). Caller is the
/// Settings slider. Clamped defensively to `[0,1]`. The value scales both the
/// client-side `min_snapshot_interval` and the server-side `RetentionPolicy`;
/// the new interval takes effect the next time the agent boots (logout/login
/// or app restart), so no live restart is wired here.
#[tauri::command]
pub async fn set_data_saving(saving: f64) -> Result<Prefs, AppError> {
    if !saving.is_finite() {
        return Err(AppError::plain(format!(
            "data_saving must be a finite number, got {saving}"
        )));
    }
    let path = Prefs::default_path().map_err(|e| AppError::plain(e.to_string()))?;
    let mut prefs = Prefs::load(&path).map_err(|e| AppError::plain(e.to_string()))?;
    prefs.data_saving = saving.clamp(0.0, 1.0);
    prefs
        .save(&path)
        .map_err(|e| AppError::plain(e.to_string()))?;
    Ok(prefs)
}

/// Frontend-driven tray-state setter. The dashboard already aggregates agent
/// events into a single per-save activity map; we let it derive the global
/// status and tell us, rather than re-implementing that logic in Rust.
#[tauri::command]
pub fn set_tray_state(app: AppHandle, state: String) -> Result<(), String> {
    let parsed = match state.as_str() {
        "idle" => TrayState::Idle,
        "running" => TrayState::Running,
        "uploading" => TrayState::Uploading,
        "ok" => TrayState::Ok,
        "error" => TrayState::Error,
        "offline" => TrayState::Offline,
        other => return Err(format!("unknown tray state '{other}'")),
    };
    app.state::<TrayController>().set_state(parsed);
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{desktop_exec_arg, droiddeck_folder, with_exec};

    /// What the autostart plugin writes, byte for byte (no final newline).
    const ENTRY: &str = "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Hoard\n\
                         Comment=Hoard startup script\n\
                         Exec=/root/.cache/droiddeck/appimages/0f3a/app/AppRun.wrapped --silent\n\
                         StartupNotify=false\nTerminal=false";

    #[test]
    fn only_droiddecks_launcher_and_layout_count_as_droiddeck() {
        let root = tempfile::tempdir().unwrap();
        let launcher = root.path().join("droiddeck-appimage-run");
        let folder = root.path().join("appimages").join("0f3a");
        let appdir = folder.join("app");
        std::fs::create_dir_all(&appdir).unwrap();
        std::fs::write(appdir.join("AppRun"), "").unwrap();
        let appdir = Some(appdir.as_os_str());

        // No launcher on this machine: an unpacked AppImage somewhere else.
        assert_eq!(droiddeck_folder(appdir, false, &launcher), None);
        std::fs::write(&launcher, "").unwrap();
        assert_eq!(droiddeck_folder(appdir, false, &launcher), Some(folder));
        // A real AppImage run says so with `APPIMAGE`, and its mount isn't `app`.
        assert_eq!(droiddeck_folder(appdir, true, &launcher), None);
        let mount = root.path().join(".mount_Hoard1a2b");
        std::fs::create_dir_all(&mount).unwrap();
        std::fs::write(mount.join("AppRun"), "").unwrap();
        assert_eq!(
            droiddeck_folder(Some(mount.as_os_str()), false, &launcher),
            None
        );
    }

    #[test]
    fn exec_arguments_are_quoted_only_when_they_need_it() {
        assert_eq!(
            desktop_exec_arg("/root/.cache/droiddeck/appimages/0f3a").as_deref(),
            Some("/root/.cache/droiddeck/appimages/0f3a")
        );
        assert_eq!(
            desktop_exec_arg("/home/ada/Mis programas").as_deref(),
            Some("\"/home/ada/Mis programas\"")
        );
        assert_eq!(
            desktop_exec_arg("/a b/$x\"y\\z").as_deref(),
            Some(r#""/a b/\\$x\\"y\\\\z""#)
        );
        assert_eq!(desktop_exec_arg("/a/100%").as_deref(), Some("/a/100%%"));
        assert_eq!(desktop_exec_arg("/a\nb"), None);
    }

    #[test]
    fn only_the_exec_line_changes() {
        let exec =
            "/usr/local/bin/droiddeck-appimage-run /root/.cache/droiddeck/appimages/0f3a --silent";
        let routed = with_exec(ENTRY, exec);
        assert_eq!(
            routed,
            ENTRY.replace(
                "Exec=/root/.cache/droiddeck/appimages/0f3a/app/AppRun.wrapped --silent",
                &format!("Exec={exec}")
            )
        );
        // Idempotent, so reasserting it at every start writes nothing.
        assert_eq!(with_exec(&routed, exec), routed);
    }
}
