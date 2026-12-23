//! Opening a game from Hoard, and the game page's launch settings.
//!
//! The service owns all of it (`Request::GameLaunch` and friends, logic in
//! `hoard_agent::launch`) so `hoard play` and this button agree; against an
//! older service the same agent functions answer from here. This side only
//! starts processes: a Steam address, or the game handed to `hoard run`, which
//! applies the options and the programs before and after.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hoard_agent::launch::{self, GameLaunch, LaunchConfig, Start};
use hoard_core::ipc::{IpcError, Payload, Request};
use serde::Serialize;
use tauri::{Emitter, Manager, State};

use crate::AppState;

fn older(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<IpcError>(),
        Some(IpcError::Unsupported { .. })
    )
}

async fn here<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

fn as_info(payload: Payload) -> Result<GameLaunch, String> {
    match payload {
        Payload::GameLaunch { info } => serde_json::from_value(info).map_err(|e| e.to_string()),
        other => Err(format!("unexpected answer: {other:?}")),
    }
}

/// Programs picked before the service kept them sat in the app's own
/// `launch.json`. They move over once, without overwriting one picked since.
static MOVED: AtomicBool = AtomicBool::new(false);

async fn move_old_picks(app: &tauri::AppHandle, state: &AppState) {
    if MOVED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(file) = app.path().app_data_dir().map(|d| d.join("launch.json")) else {
        return;
    };
    let theirs = hoard_agent::config::CliConfig::state_dir().map(|d| d.join("launch.json"));
    if theirs.is_ok_and(|t| t == file) {
        return;
    }
    let Some(old) = std::fs::read(&file).ok().and_then(|b| {
        serde_json::from_slice::<std::collections::BTreeMap<String, LaunchConfig>>(&b).ok()
    }) else {
        return;
    };
    for (slug, picked) in old {
        let Ok(mut info) = game_info(state, &slug).await else {
            continue;
        };
        if info.config.program.is_some() {
            continue;
        }
        info.config.program = picked.program;
        info.config.args = picked.args;
        if save_config(state, &slug, info.config).await.is_err() {
            return;
        }
    }
    let _ = std::fs::rename(&file, file.with_extension("json.moved"));
}

async fn game_info(state: &AppState, slug: &str) -> Result<GameLaunch, String> {
    match state
        .daemon
        .request(Request::GameLaunch {
            slug: slug.to_string(),
        })
        .await
    {
        Ok(payload) => as_info(payload),
        Err(e) if older(&e) => {
            let slug = slug.to_string();
            here(move || launch::info(&slug)).await
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

async fn save_config(
    state: &AppState,
    slug: &str,
    config: LaunchConfig,
) -> Result<GameLaunch, String> {
    let request = Request::SetGameLaunch {
        slug: slug.to_string(),
        config: serde_json::to_value(&config).map_err(|e| e.to_string())?,
    };
    match state.daemon.request(request).await {
        Ok(payload) => as_info(payload),
        Err(e) if older(&e) => {
            let slug = slug.to_string();
            here(move || {
                launch::set_config(&slug, &config)?;
                launch::info(&slug)
            })
            .await
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

/// How `slug` starts on this machine (`hoard launch show`).
#[tauri::command]
pub async fn game_launch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    slug: String,
) -> Result<GameLaunch, String> {
    move_old_picks(&app, &state).await;
    game_info(&state, &slug).await
}

/// Keeps a game's launch settings (`hoard launch set`).
#[tauri::command]
pub async fn set_game_launch(
    state: State<'_, AppState>,
    slug: String,
    config: LaunchConfig,
) -> Result<GameLaunch, String> {
    if let Some(program) = &config.program {
        launch::validate_program(program).map_err(|e| format!("{e:#}"))?;
    }
    save_config(&state, &slug, config).await
}

/// Steam's side of a game (`hoard launch steam`): Hoard in front of it, its
/// Proton build. With `close_steam`, Steam is closed for the change and
/// opened again after it.
#[tauri::command]
pub async fn steam_launch_setup(
    state: State<'_, AppState>,
    slug: String,
    runner: Option<bool>,
    proton: Option<String>,
    close_steam: bool,
) -> Result<GameLaunch, String> {
    let was_open = close_steam && here(|| Ok(launch::steam::running())).await.unwrap_or(false);
    let request = Request::SteamLaunchSetup {
        slug: slug.clone(),
        runner,
        proton: proton.clone(),
        close_steam,
    };
    let done = match state
        .daemon
        .request_long(request, Duration::from_secs(90))
        .await
    {
        Ok(payload) => as_info(payload),
        Err(e) if older(&e) => {
            here(move || {
                if close_steam && launch::steam::running() {
                    launch::steam::shutdown(&hoard_agent::steam::detect_steam_libraries(
                        hoard_agent::manifest::Os::current(),
                    ))?;
                }
                let info = launch::info(&slug)?;
                if let Some(on) = runner {
                    launch::set_steam_runner(&info, on)?;
                }
                if let Some(tool) = proton {
                    launch::set_proton(&info, (!tool.is_empty()).then_some(tool.as_str()))?;
                }
                launch::info(&slug)
            })
            .await
        }
        Err(e) => Err(format!("{e:#}")),
    };
    if was_open {
        let _ = open_uri("steam://open/games").await;
    }
    done
}

/// Scans a user-chosen game folder for the likeliest executable candidates.
#[tauri::command]
pub async fn pick_launch_folder(
    state: State<'_, AppState>,
    slug: String,
    dir: String,
) -> Result<Vec<launch::pick::Candidate>, String> {
    let request = Request::PickLaunchFolder {
        slug: slug.clone(),
        dir: dir.clone(),
    };
    match state
        .daemon
        .request_long(request, Duration::from_secs(30))
        .await
    {
        Ok(Payload::LaunchCandidates { candidates }) => {
            serde_json::from_value(candidates).map_err(|e| e.to_string())
        }
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => here(move || launch::pick_in_folder(&slug, Path::new(&dir))).await,
        Err(e) => Err(format!("{e:#}")),
    }
}

/// Sends a close (or immediate terminate when `force` is set) signal to `slug`
/// without waiting for the game to exit. Falls back to signaling directly from
/// the UI process if `hoardd` does not reply within 2 s so the window never waits
/// behind a busy service.
#[tauri::command]
pub async fn stop_game(
    state: State<'_, AppState>,
    slug: String,
    force: Option<bool>,
) -> Result<launch::StopResult, String> {
    let force = force.unwrap_or(false);
    let request = Request::StopGame {
        slug: slug.clone(),
        force,
    };
    if let Ok(Ok(Payload::GameStopped {
        signaled,
        needs_force,
        denied,
    })) = tokio::time::timeout(
        Duration::from_secs(2),
        state.daemon.request_long(request, Duration::from_secs(2)),
    )
    .await
    {
        return Ok(launch::StopResult {
            signaled,
            needs_force,
            denied,
        });
    }
    match tokio::time::timeout(
        Duration::from_secs(3),
        here(move || launch::stop(&slug, force)),
    )
    .await
    {
        Ok(res) => res,
        Err(_) => Ok(launch::StopResult {
            signaled: 0,
            needs_force: !force,
            denied: false,
        }),
    }
}

/// Bytes in the game's install folder; `None` when Hoard does not know it.
#[tauri::command]
pub async fn install_size(state: State<'_, AppState>, slug: String) -> Result<Option<u64>, String> {
    match state
        .daemon
        .request_long(
            Request::InstallSize { slug: slug.clone() },
            Duration::from_secs(600),
        )
        .await
    {
        Ok(Payload::Size { bytes }) => Ok(bytes),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => here(move || launch::install_size(&slug)).await,
        Err(e) => Err(format!("{e:#}")),
    }
}

/// `hoard launch diagnose`, for the Launch tab: what stops the game, offline
/// unless asked (the Compatibility tab asks the network on its own).
#[tauri::command]
pub async fn launch_diagnose(
    state: State<'_, AppState>,
    slug: String,
    online: bool,
) -> Result<serde_json::Value, String> {
    let request = Request::DiagnoseLaunch {
        slug: slug.clone(),
        offline: !online,
    };
    match state
        .daemon
        .request_long(request, Duration::from_secs(60))
        .await
    {
        Ok(Payload::LaunchDiagnosis { diagnosis }) => Ok(diagnosis),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => {
            let info = here(move || launch::info(&slug)).await?;
            let mut d = launch::diagnose::check(&info);
            if online && launch::diagnose::wants_compat(&info) {
                let compat = launch::compat::for_game(info.steam_app_id, &info.name).await;
                launch::diagnose::add_compat(&mut d, compat);
            }
            serde_json::to_value(d).map_err(|e| e.to_string())
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

/// ProtonDB's rating and the anti-cheat's status, for the Compatibility tab.
#[tauri::command]
pub async fn game_compat(
    state: State<'_, AppState>,
    slug: String,
) -> Result<serde_json::Value, String> {
    match state
        .daemon
        .request_long(
            Request::GameCompat { slug: slug.clone() },
            Duration::from_secs(40),
        )
        .await
    {
        Ok(Payload::GameCompat { compat }) => Ok(compat),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => {
            let info = here(move || launch::info(&slug)).await?;
            let compat = launch::compat::for_game(info.steam_app_id, &info.name).await;
            serde_json::to_value(compat).map_err(|e| e.to_string())
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

/// GE-Proton and umu: what is here, the download under way, and with `online`
/// the newest of each.
#[tauri::command]
pub async fn compat_tools(
    state: State<'_, AppState>,
    online: bool,
) -> Result<serde_json::Value, String> {
    match state
        .daemon
        .request_long(Request::CompatTools { online }, Duration::from_secs(45))
        .await
    {
        Ok(Payload::CompatTools { status }) => Ok(status),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => serde_json::to_value(launch::compat_tools::status(online).await)
            .map_err(|e| e.to_string()),
        Err(e) => Err(format!("{e:#}")),
    }
}

/// Starts downloading GE-Proton or umu; [`compat_tools`] follows it. With an
/// older service the app downloads it itself, and only while it stays open.
#[tauri::command]
pub async fn compat_install(state: State<'_, AppState>, kind: String) -> Result<(), String> {
    match state
        .daemon
        .request(Request::InstallCompatTool {
            kind: kind.clone(),
            version: None,
        })
        .await
    {
        Ok(Payload::Ack) => Ok(()),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => launch::compat_tools::Kind::parse(&kind)
            .and_then(|k| launch::compat_tools::start(k, None))
            .map_err(|e| format!("{e:#}")),
        Err(e) => Err(format!("{e:#}")),
    }
}

#[tauri::command]
pub async fn compat_remove(
    state: State<'_, AppState>,
    kind: String,
    version: String,
) -> Result<(), String> {
    match state
        .daemon
        .request(Request::RemoveCompatTool {
            kind: kind.clone(),
            version: version.clone(),
        })
        .await
    {
        Ok(Payload::Ack) => Ok(()),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(e) if older(&e) => {
            here(move || {
                launch::compat_tools::remove(launch::compat_tools::Kind::parse(&kind)?, &version)
            })
            .await
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

/// What [`launch_game`] did, for the page to say.
#[derive(Serialize)]
pub struct Launched {
    /// `steam`, `launcher` (the one that installed it) or `program`.
    pub how: &'static str,
    /// The cloud before the game: `checked`, `skipped`, `offline`, or
    /// `by-runner` when `hoard run` looks itself.
    pub cloud: String,
}

/// Opens `slug` the way the service says (`hoard play`).
#[tauri::command]
pub async fn launch_game(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    slug: String,
) -> Result<Launched, String> {
    move_old_picks(&app, &state).await;
    let info = game_info(&state, &slug).await?;
    let through = match info.opener {
        launch::Opener::Store { .. } => "launcher",
        _ => "steam",
    };
    match launch::start(&info).map_err(|e| format!("{e:#}"))? {
        Start::Uri { uri } => {
            let cloud = match state
                .daemon
                .request_long(
                    Request::PrepareLaunch { slug: slug.clone() },
                    Duration::from_secs(60),
                )
                .await
            {
                Ok(Payload::LaunchReady { cloud, .. }) => cloud,
                _ => "skipped".into(),
            };
            open_uri(&uri).await?;
            Ok(Launched {
                how: through,
                cloud,
            })
        }
        Start::Command { argv, cwd, env } => {
            here(move || {
                start_with_runner(&app, &slug, &argv, cwd.as_deref(), &env)
                    .map_err(anyhow::Error::msg)
            })
            .await?;
            Ok(Launched {
                how: "program",
                cloud: "by-runner".into(),
            })
        }
    }
}

/// The CLI next to the service: it is what runs games (`hoard run`).
fn runner() -> PathBuf {
    let name = format!("hoard{}", std::env::consts::EXE_SUFFIX);
    let sibling = hoardd::client::daemon_binary().with_file_name(&name);
    if sibling.is_file() {
        return sibling;
    }
    hoard_agent::install::layout::core_binary("hoard").unwrap_or(sibling)
}

/// An older CLI next to a newer app has no `run`: the game then starts on
/// its own, without the options, rather than not at all.
fn runner_works(runner: &Path) -> bool {
    let mut probe = std::process::Command::new(runner);
    probe
        .args(["run", "--probe"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        probe.creation_flags(CREATE_NO_WINDOW);
    }
    probe
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"ok"))
}

#[cfg(target_os = "linux")]
fn flatpak_host_runner_works(runner: &Path) -> bool {
    std::process::Command::new("flatpak-spawn")
        .arg("--host")
        .arg(runner)
        .args(["run", "--probe"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"ok"))
}

#[cfg(target_os = "linux")]
fn flatpak_host_command(
    slug: &str,
    argv: &[String],
    cwd: Option<&str>,
    env: &std::collections::BTreeMap<String, String>,
) -> std::process::Command {
    let mut c = std::process::Command::new("flatpak-spawn");
    c.arg("--host");
    if let Some(dir) = cwd {
        c.arg(format!("--directory={dir}"));
    }
    for (k, v) in env {
        c.arg(format!("--env={k}={v}"));
    }
    // `/app/bin/hoard` does not exist outside the sandbox; only use the host binary.
    let host_runner = hoard_agent::install::layout::core_binary("hoard").ok();
    if let Some(runner) = host_runner.filter(|r| r.is_file() && flatpak_host_runner_works(r)) {
        c.arg(runner).args(["run", "--game", slug, "--"]).args(argv);
    } else {
        tracing::warn!("flatpak: no host hoard runner; starting game directly on host");
        c.args(argv);
    }
    c
}

/// Started and let go: in its own process group, so closing Hoard does not
/// take the game with it, and in its own folder, where games look for their
/// files.
fn start_with_runner(
    app: &tauri::AppHandle,
    slug: &str,
    argv: &[String],
    cwd: Option<&str>,
    env: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if hoard_agent::install::running_under_flatpak() {
        let mut cmd = flatpak_host_command(slug, argv, cwd, env);
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("could not start {} on host: {e}", argv[0]))?;
        tracing::info!(
            pid = child.id(),
            slug,
            "game started from Hoard (flatpak host)"
        );
        return Ok(());
    }
    let runner = runner();
    let through_runner = runner_works(&runner);
    let mut cmd = if through_runner {
        let mut c = std::process::Command::new(&runner);
        c.args(["run", "--game", slug, "--"]).args(argv);
        c
    } else {
        tracing::warn!(runner = %runner.display(), "no runner here; the game starts without its options");
        let mut c = std::process::Command::new(&argv[0]);
        c.args(&argv[1..]);
        c
    };
    cmd.envs(env);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(target_os = "linux")]
    host_env_std(&mut cmd);
    let child = cmd
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", argv[0]))?;
    tracing::info!(pid = child.id(), slug, "game started from Hoard");
    if through_runner {
        tell_if_it_never_starts(app.clone(), slug.to_string(), child);
    }
    Ok(())
}

/// Why a game did not open, for the window to say.
#[derive(Clone, Serialize)]
struct LaunchFailed {
    slug: String,
    reason: String,
    /// The user said no to Windows' administrator prompt.
    declined: bool,
}

/// `hoard run` works with its output closed, so what stopped the game stayed in its
/// history and the Play button looked dead (GTA VI, Dec 2026). A thread of its own,
/// since the runner lives as long as the game.
fn tell_if_it_never_starts(app: tauri::AppHandle, slug: String, mut runner: std::process::Child) {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    std::thread::spawn(move || {
        if runner.wait().is_ok_and(|s| s.success()) {
            return;
        }
        let last = launch::history::recent(Some(&slug), 1).into_iter().next();
        let Some(run) = last.filter(|r| r.at + 1 >= since) else {
            return;
        };
        let Some(reason) = run.reason().map(str::to_string) else {
            return;
        };
        tracing::warn!(slug, reason, "the game did not open");
        let declined = run.declined;
        let _ = app.emit(
            "launch://failed",
            LaunchFailed {
                slug,
                reason,
                declined,
            },
        );
    });
}

/// What `host_env` does for the opener, on a plain `Command`: a game started
/// from the AppImage must not load Hoard's bundled libraries.
#[cfg(target_os = "linux")]
fn host_env_std(c: &mut std::process::Command) {
    let mut t = tokio::process::Command::new("true");
    super::misc::host_env(&mut t);
    for (k, v) in t.as_std().get_envs() {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
}

/// Hands a launcher URI (`steam://`, `heroic://`, `lutris:`, ...) to the system.
pub(crate) async fn open_uri(uri: &str) -> Result<(), String> {
    let target = if uri.starts_with("steam:") {
        "Steam"
    } else {
        "the launcher"
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("xdg-open");
        c.arg(uri);
        super::misc::host_env(&mut c);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("open");
        c.arg(uri);
        c
    };
    // rundll32, not `cmd /C start`: see `open_external`; `shell:` URIs (MS Store) need explorer.
    #[cfg(target_os = "windows")]
    let mut cmd = if uri.starts_with("shell:") {
        let mut c = tokio::process::Command::new("explorer.exe");
        c.arg(uri);
        c
    } else {
        let mut c = tokio::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", uri]);
        c
    };
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not reach {target}: {e}"))?;
    match tokio::time::timeout(std::time::Duration::from_secs(8), child.wait()).await {
        Ok(Ok(status)) if !status.success() => Err(format!("{target} did not answer ({status})")),
        Ok(Err(e)) => Err(format!("could not reach {target}: {e}")),
        _ => Ok(()),
    }
}
