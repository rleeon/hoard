//! Signals running processes belonging to a game to close without waiting for
//! them to exit. Keeping the fast path free of store disk scans lets both
//! `hoardd` and the desktop UI answer immediately.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

use crate::manifest::Os;

/// Outcome of requesting that a game close.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopResult {
    pub signaled: u32,
    pub needs_force: bool,
    pub denied: bool,
}

struct MatchCriteria {
    slug: String,
    configured_exe: Option<String>,
    install_dirs: Vec<String>,
    process_names: Vec<String>,
}

/// Sends a close request (`WM_CLOSE` on Windows, `SIGTERM` on Unix) or an
/// immediate termination when `force` is `true` to matching game processes.
/// Never waits for the target game to finish shutting down.
pub fn stop(slug: &str, force: bool) -> Result<StopResult> {
    let mut criteria = fast_criteria(slug);
    let kind = ProcessRefreshKind::new().with_exe(UpdateKind::OnlyIfNotSet);
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

    let mut pids = matching_pids(&sys, &criteria);
    if pids.is_empty() && criteria.install_dirs.is_empty() {
        // Only sweep Steam libraries / launcher stores when cached metadata
        // found nothing, avoiding unnecessary I/O on slow or network drives.
        extend_with_store_dirs(slug, &mut criteria.install_dirs);
        if !criteria.install_dirs.is_empty() {
            pids = matching_pids(&sys, &criteria);
        }
    }
    if pids.is_empty() {
        return Ok(StopResult::default());
    }
    Ok(signal_pids(&sys, &pids, force))
}

fn fast_criteria(slug: &str) -> MatchCriteria {
    let config = super::config_for(slug);
    let configured_exe = config
        .program
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| norm_path(Path::new(p)));

    let mut install_dirs = Vec::new();
    if let Some(detected) = crate::library::load_detection_from_disk()
        .and_then(|c| c.report.games.into_iter().find(|g| g.slug == slug))
    {
        if let Some(dir) = detected.install_dir.as_deref() {
            push_safe_dir(&mut install_dirs, dir);
        }
    }

    let mut process_names = Vec::new();
    if let Ok((state, _)) = crate::state::CliState::load_default() {
        for save in state.saves.values().filter(|s| s.game_slug == slug) {
            for proc_name in &save.processes {
                let lower = proc_name.trim().to_ascii_lowercase();
                if !lower.is_empty() && !process_names.contains(&lower) {
                    process_names.push(lower);
                }
            }
        }
    }
    if let Some(game) = crate::playtime_catalog::by_slug(slug) {
        for &proc_name in game.processes {
            let lower = proc_name.to_ascii_lowercase();
            if !process_names.contains(&lower) {
                process_names.push(lower);
            }
        }
    }

    MatchCriteria {
        slug: slug.to_string(),
        configured_exe,
        install_dirs,
        process_names,
    }
}

fn extend_with_store_dirs(slug: &str, out: &mut Vec<String>) {
    let os = Os::current();
    let entry = hoard_manifest::ludusavi::find_by_slug(slug);
    let title_entry = entry
        .is_none()
        .then(|| hoard_manifest::ludusavi::find_title_by_slug(slug))
        .flatten();
    let display_name = entry
        .map(|e| e.display_name.as_str())
        .or_else(|| title_entry.map(|t| t.display_name.as_str()))
        .unwrap_or(slug);
    let steam_id = entry
        .and_then(|e| e.steam_app_id)
        .or_else(|| title_entry.and_then(|t| t.steam_app_id));
    if let Ok(apps) = crate::steam::list_installed_steam_games(os) {
        let wanted = [super::norm(slug), super::norm(display_name)];
        if let Some(app) = apps.into_iter().find(|a| {
            steam_id == Some(a.app_id)
                || entry.is_some_and(|e| e.steam_extra_ids.contains(&a.app_id))
                || wanted.contains(&super::norm(&a.name))
        }) {
            push_safe_dir(out, &app.install_dir);
        }
    }
    let install_dirs: &[String] = entry.map_or(&[], |e| &e.install_dirs);
    let launch_exes: &[String] = entry
        .map(|e| e.launch_exes.as_slice())
        .or_else(|| title_entry.map(|t| t.launch_exes.as_slice()))
        .unwrap_or(&[]);
    let lutris_slug = entry.and_then(|e| e.lutris_slug.as_deref());
    let stores = super::stores::installed(os);
    if let Some(store) = super::stores::find(
        &stores,
        slug,
        display_name,
        install_dirs,
        lutris_slug,
        launch_exes,
    ) {
        push_safe_dir(out, Path::new(&store.install_dir));
        if let Some(exe) = store.exe.as_deref() {
            if let Some(parent) = PathBuf::from(exe).parent() {
                push_safe_dir(out, parent);
            }
        }
    }
}

fn push_safe_dir(out: &mut Vec<String>, dir: &Path) {
    if dir.file_name().is_none()
        || crate::roots::is_games_collection(dir)
        || crate::junkdirs::dangerous_sync_root(dir).is_some()
    {
        return;
    }
    let key = norm_path(dir);
    if !key.is_empty() && !out.contains(&key) {
        out.push(key);
    }
}

fn matching_pids(sys: &System, criteria: &MatchCriteria) -> Vec<sysinfo::Pid> {
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    for (pid, proc) in sys.processes() {
        if pid.as_u32() == self_pid || proc.thread_kind().is_some() {
            continue;
        }
        let image = crate::process_image::Image::of(*pid, proc);
        let Some(exe) = image.exe() else {
            continue;
        };
        let name = image.name();
        if !crate::correlation::is_game_like(name, Some(exe)) {
            continue;
        }
        if process_matches(name, exe, criteria) {
            pids.push(*pid);
        }
    }
    pids
}

fn process_matches(name: &str, exe: &Path, criteria: &MatchCriteria) -> bool {
    let Some(leaf) = exe.file_name().and_then(|f| f.to_str()) else {
        return false;
    };
    let exe_norm = norm_path(exe);
    if criteria.configured_exe.as_deref() == Some(exe_norm.as_str()) {
        return true;
    }
    if !super::pick::is_never_game_name(leaf)
        && criteria
            .install_dirs
            .iter()
            .any(|dir| is_inside_dir(&exe_norm, dir))
    {
        return true;
    }
    let name_lower = name.to_ascii_lowercase();
    let leaf_lower = leaf.to_ascii_lowercase();
    if criteria
        .process_names
        .iter()
        .any(|p| p == &name_lower || p == &leaf_lower)
    {
        return true;
    }
    let exe_str = exe.to_string_lossy();
    if hoard_manifest::ludusavi::find_by_exe(&exe_str).is_some_and(|e| e.slug == criteria.slug) {
        return true;
    }
    hoard_manifest::ludusavi::title_for_exe(&exe_str)
        .is_some_and(|title| hoard_manifest::ludusavi::slugify(title) == criteria.slug)
}

fn is_inside_dir(exe_norm: &str, dir_norm: &str) -> bool {
    !dir_norm.is_empty()
        && exe_norm.starts_with(dir_norm)
        && exe_norm.as_bytes().get(dir_norm.len()) == Some(&b'/')
}

pub(super) fn norm_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

#[cfg(unix)]
fn signal_pids(sys: &System, pids: &[sysinfo::Pid], force: bool) -> StopResult {
    let sig = if force { Signal::Kill } else { Signal::Term };
    let mut out = StopResult::default();
    for pid in pids {
        let Some(proc) = sys.process(*pid) else {
            continue;
        };
        match proc.kill_with(sig) {
            Some(true) => out.signaled += 1,
            Some(false) => {
                // EPERM (1) means the process rejected the signal; ESRCH means it already exited.
                if std::io::Error::last_os_error().raw_os_error() == Some(1) {
                    out.denied = true;
                }
            }
            None => out.needs_force = !force,
        }
    }
    out
}

#[cfg(windows)]
fn signal_pids(sys: &System, pids: &[sysinfo::Pid], force: bool) -> StopResult {
    if force {
        let mut out = StopResult::default();
        for pid in pids {
            let Some(proc) = sys.process(*pid) else {
                continue;
            };
            if proc.kill_with(Signal::Kill) == Some(true) {
                out.signaled += 1;
            } else if std::io::Error::last_os_error().raw_os_error() == Some(5) {
                // ERROR_ACCESS_DENIED (5), typical for kernel anti-cheat processes.
                out.denied = true;
            }
        }
        return out;
    }

    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("taskkill.exe");
    for pid in pids {
        cmd.arg("/PID").arg(pid.as_u32().to_string());
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let Ok(mut child) = cmd.spawn() else {
        return StopResult {
            signaled: 0,
            needs_force: true,
            denied: false,
        };
    };
    let deadline = Instant::now() + Duration::from_millis(1500);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let Some(status) = status else {
        return StopResult {
            signaled: 0,
            needs_force: true,
            denied: false,
        };
    };
    let mut buf = Vec::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_end(&mut buf);
    }
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_end(&mut buf);
    }
    let text = String::from_utf8_lossy(&buf);
    parse_taskkill_output(status.success(), &text, pids.len() as u32)
}

#[cfg(any(windows, test))]
fn parse_taskkill_output(ok: bool, text: &str, total: u32) -> StopResult {
    if ok {
        return StopResult {
            signaled: total,
            needs_force: false,
            denied: false,
        };
    }
    let lower = text.to_ascii_lowercase();
    let signaled = text
        .lines()
        .filter(|l| {
            let t = l.trim_start().to_ascii_lowercase();
            t.starts_with("success:") || t.starts_with("correcto:")
        })
        .count() as u32;
    let denied = lower.contains("access is denied") || lower.contains("acceso denegado");
    let needs_force = signaled == 0 && !denied && lower.contains("/f");
    StopResult {
        signaled,
        needs_force,
        denied,
    }
}

#[cfg(not(any(unix, windows)))]
fn signal_pids(_sys: &System, _pids: &[sysinfo::Pid], force: bool) -> StopResult {
    StopResult {
        signaled: 0,
        needs_force: !force,
        denied: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_matches_checks_program_dir_boundary_and_unique_catalog_exe() {
        let criteria = MatchCriteria {
            slug: "factorio".into(),
            configured_exe: Some("c:/custom/run_me.exe".into()),
            install_dirs: vec!["c:/games/factorio".into()],
            process_names: vec!["customproc.exe".into()],
        };
        assert!(process_matches(
            "run_me.exe",
            Path::new(r"\\?\C:\Custom\run_me.exe"),
            &criteria
        ));
        assert!(process_matches(
            "factorio.exe",
            Path::new(r"C:\Games\Factorio\bin\x64\factorio.exe"),
            &criteria
        ));
        // Prefix boundary: `factorio-demo` must not match `factorio`.
        assert!(!process_matches(
            "other.exe",
            Path::new(r"C:\Games\Factorio-Demo\other.exe"),
            &criteria
        ));
        assert!(!process_matches(
            "unins000.exe",
            Path::new(r"C:\Games\Factorio\unins000.exe"),
            &criteria
        ));
        assert!(process_matches(
            "CustomProc.exe",
            Path::new(r"D:\Elsewhere\CustomProc.exe"),
            &criteria
        ));
        assert!(!process_matches(
            "partitionwizard.exe",
            Path::new(r"C:\Program Files\MiniTool\partitionwizard.exe"),
            &criteria
        ));
    }

    #[test]
    fn parse_taskkill_output_classifies_graceful_force_and_denied() {
        assert_eq!(
            parse_taskkill_output(true, "SUCCESS: Sent termination signal", 1),
            StopResult {
                signaled: 1,
                needs_force: false,
                denied: false,
            }
        );
        assert_eq!(
            parse_taskkill_output(
                false,
                "ERROR: This process can only be terminated forcefully (with /F option).",
                1
            ),
            StopResult {
                signaled: 0,
                needs_force: true,
                denied: false,
            }
        );
        assert_eq!(
            parse_taskkill_output(false, "ERROR: Acceso denegado.", 1),
            StopResult {
                signaled: 0,
                needs_force: false,
                denied: true,
            }
        );
    }
}
