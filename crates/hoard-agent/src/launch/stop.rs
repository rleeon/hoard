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
    /// Programs that are running another game: never closed for this one.
    held: Vec<String>,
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
    let mut held = Vec::new();
    if let Ok((state, _)) = crate::state::CliState::load_default() {
        held = held_by_others(slug, &state.saves);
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
        held,
    }
}

/// The programs `slug` shares with other games (an emulator's) that are playing
/// one of those instead. The name cannot say which game is on: the last one to
/// write its save is, as in `agent::shared_process_is_corroborated`.
fn held_by_others(
    slug: &str,
    saves: &std::collections::HashMap<String, crate::state::SaveState>,
) -> Vec<String> {
    let names = |s: &crate::state::SaveState| -> Vec<String> {
        s.processes
            .iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect()
    };
    let shared: Vec<_> = saves.values().filter(|s| s.shared_processes).collect();
    let mut mine: Vec<String> = shared
        .iter()
        .filter(|s| s.game_slug == slug)
        .flat_map(|s| names(s))
        .collect();
    mine.sort();
    mine.dedup();
    if mine.is_empty() {
        return mine;
    }
    let paths: Vec<&Path> = shared.iter().map(|s| s.local_path.as_path()).collect();
    let written = crate::filegroup::last_writes(&paths);
    mine.retain(|name| {
        let newest = |own: bool| {
            shared
                .iter()
                .zip(&written)
                .filter(|(s, _)| (s.game_slug == slug) == own && names(s).contains(name))
                .filter_map(|(_, at)| *at)
                .max()
        };
        newest(false) > newest(true)
    });
    mine
}

fn extend_with_store_dirs(slug: &str, out: &mut Vec<String>) {
    let os = Os::current();
    let entry = hoard_manifest::ludusavi::find_by_slug(slug);
    let title_entry = entry
        .is_none()
        .then(|| hoard_manifest::ludusavi::find_title_by_slug(slug))
        .flatten();
    let display_name = entry
        .map(|e| e.display_name)
        .or_else(|| title_entry.map(|t| t.display_name))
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
    let install_dirs: &[&str] = entry.map_or(&[], |e| e.install_dirs);
    let launch_exes: &[&str] = entry
        .map(|e| e.launch_exes)
        .or_else(|| title_entry.map(|t| t.launch_exes))
        .unwrap_or(&[]);
    let lutris_slug = entry.and_then(|e| e.lutris_slug);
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
        let name = image.name();
        match image.exe() {
            Some(exe) => {
                // An executable the user (or launcher picker) explicitly chose
                // can live in `/usr/games`, which `is_game_like` skips as a
                // system prefix.
                let is_configured =
                    criteria.configured_exe.as_deref() == Some(norm_path(exe).as_str());
                if !is_configured && !crate::correlation::is_game_like(name, Some(exe)) {
                    continue;
                }
                if process_matches(name, exe, criteria) {
                    pids.push(*pid);
                }
            }
            None => {
                // Elevated or anti-cheat processes on Windows often deny exe
                // path queries; still match known game names so `signal_pids`
                // can attempt termination and report `denied` accurately.
                if name_matches_without_exe(name, criteria) {
                    pids.push(*pid);
                }
            }
        }
    }
    pids
}

fn name_matches_without_exe(name: &str, criteria: &MatchCriteria) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty()
        || super::pick::is_never_game_name(&lower)
        || criteria.held.iter().any(|p| p == &lower)
    {
        return false;
    }
    criteria.process_names.iter().any(|p| p == &lower)
}

fn process_matches(name: &str, exe: &Path, criteria: &MatchCriteria) -> bool {
    let Some(leaf) = exe.file_name().and_then(|f| f.to_str()) else {
        return false;
    };
    let name_lower = name.to_ascii_lowercase();
    let leaf_lower = leaf.to_ascii_lowercase();
    if criteria
        .held
        .iter()
        .any(|p| p == &name_lower || p == &leaf_lower)
    {
        return false;
    }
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

/// Names of the Steam games running now: what closes when Steam does.
pub(super) fn open_games(apps: &[crate::steam::SteamApp]) -> Vec<String> {
    let games: Vec<_> = apps
        .iter()
        .filter(|a| !is_steam_tool(&a.name))
        .map(|a| (a, norm_path(&a.install_dir)))
        .collect();
    let kind = ProcessRefreshKind::new().with_exe(UpdateKind::OnlyIfNotSet);
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let mut open: Vec<String> = sys
        .processes()
        .iter()
        .filter(|(_, p)| p.thread_kind().is_none())
        .filter_map(|(pid, p)| {
            let image = crate::process_image::Image::of(*pid, p);
            let game = match image.exe() {
                Some(exe) => {
                    let exe = norm_path(exe);
                    games.iter().find(|(_, dir)| is_inside_dir(&exe, dir))
                }
                // An anti-cheat can hide the path: the name, if it is a program
                // at the top of the game's own folder.
                None => games
                    .iter()
                    .find(|(a, _)| a.install_dir.join(image.name()).is_file()),
            };
            game.map(|(a, _)| a.name.clone())
        })
        .collect();
    open.sort();
    open.dedup();
    open
}

/// What Steam installs next to the games to run them with.
fn is_steam_tool(name: &str) -> bool {
    ["Proton ", "Steam Linux Runtime", "Steamworks Common"]
        .iter()
        .any(|p| name.starts_with(p))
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
    // `taskkill.exe` localizes both its status prefix and "Access is denied"
    // across Windows UI languages; cover all 8 languages Hoard ships in.
    const SUCCESS_PREFIXES: &[&str] = &[
        "success:",
        "correcto:",
        "erfolg:",
        "opération réussie",
        "opération réussie :",
        "operazione riuscita:",
        "êxito:",
        "sucesso:",
        "成功:",
        "成功：",
    ];
    const DENIED_PHRASES: &[&str] = &[
        "access is denied",
        "acceso denegado",
        "zugriff verweigert",
        "accès refusé",
        "accesso negato",
        "acesso negado",
        "アクセスが拒否されました",
        "拒绝访问",
    ];
    let lower = text.to_lowercase();
    let signaled = text
        .lines()
        .filter(|l| {
            let t = l.trim_start().to_lowercase();
            SUCCESS_PREFIXES.iter().any(|p| t.starts_with(p))
        })
        .count() as u32;
    let denied = DENIED_PHRASES.iter().any(|p| lower.contains(p));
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
            held: Vec::new(),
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

    fn emulated(slug: &str, path: PathBuf) -> crate::state::SaveState {
        serde_json::from_value(serde_json::json!({
            "local_path": path,
            "game_slug": slug,
            "label": "default",
            "processes": ["RetroArch"],
            "shared_processes": true,
        }))
        .unwrap()
    }

    #[test]
    fn stop_leaves_an_emulator_that_is_playing_another_game() {
        let dir = tempfile::tempdir().unwrap();
        let write = |rel: &str, secs: u64| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"x").unwrap();
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(at)
                .unwrap();
        };
        write("srm/Metroid.srm", 1_000);
        write("srm/Zelda.srm", 2_000);
        write("wii/pikmin/save.bin", 1_500);
        let srm = dir.path().join("srm");
        let mut saves = std::collections::HashMap::from([
            ("a".to_string(), emulated("metroid", srm.join("Metroid.*"))),
            ("b".to_string(), emulated("zelda", srm.join("Zelda.*"))),
            (
                "c".to_string(),
                emulated("pikmin", dir.path().join("wii/pikmin")),
            ),
        ]);
        assert_eq!(held_by_others("zelda", &saves), Vec::<String>::new());
        assert_eq!(held_by_others("metroid", &saves), ["retroarch"]);
        assert_eq!(held_by_others("pikmin", &saves), ["retroarch"]);

        // The moment Metroid saves, it is the one being played.
        write("srm/Metroid.srm", 3_000);
        assert_eq!(held_by_others("metroid", &saves), Vec::<String>::new());
        assert_eq!(held_by_others("zelda", &saves), ["retroarch"]);

        // Held wins over everything else that would match, the picked program too.
        let criteria = MatchCriteria {
            slug: "zelda".into(),
            configured_exe: Some("/usr/bin/retroarch".into()),
            install_dirs: Vec::new(),
            process_names: vec!["retroarch".into()],
            held: held_by_others("zelda", &saves),
        };
        let exe = Path::new("/usr/bin/retroarch");
        assert!(!process_matches("retroarch", exe, &criteria));

        // A game with a program of its own is not affected by any of it.
        saves.get_mut("b").unwrap().shared_processes = false;
        assert_eq!(held_by_others("zelda", &saves), Vec::<String>::new());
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
        assert_eq!(
            parse_taskkill_output(false, "FEHLER: Zugriff verweigert.", 1),
            StopResult {
                signaled: 0,
                needs_force: false,
                denied: true,
            }
        );
        assert_eq!(
            parse_taskkill_output(
                false,
                "OPÉRATION RÉUSSIE : signal d'arrêt envoyé.\nERREUR : Accès refusé.",
                2
            ),
            StopResult {
                signaled: 1,
                needs_force: false,
                denied: true,
            }
        );
        assert_eq!(
            parse_taskkill_output(
                false,
                "成功: 終了シグナルを送信しました。\nエラー: アクセスが拒否されました。",
                2
            ),
            StopResult {
                signaled: 1,
                needs_force: false,
                denied: true,
            }
        );
    }

    #[test]
    fn name_matches_without_exe_respects_held_and_never_game_names() {
        let criteria = MatchCriteria {
            slug: "valorant".into(),
            configured_exe: None,
            install_dirs: Vec::new(),
            process_names: vec!["valorant-win64-shipping.exe".into(), "retroarch".into()],
            held: vec!["retroarch".into()],
        };
        assert!(name_matches_without_exe(
            "VALORANT-Win64-Shipping.exe",
            &criteria
        ));
        assert!(!name_matches_without_exe("retroarch", &criteria));
        assert!(!name_matches_without_exe("steam.exe", &criteria));
    }
}
