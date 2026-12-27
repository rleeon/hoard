//! What Steam keeps about how a game starts: its launch options and the Proton
//! build it runs with.
//!
//! A Steam game keeps its options in the signed-in user's `localconfig.vdf`, a
//! non-Steam shortcut in `shortcuts.vdf` next to it, and both keep their Proton
//! build in the install's `config/config.vdf`. Steam holds all three in memory
//! and writes them over on exit, so a change made while it runs is lost: every
//! writer here refuses while Steam is open ([`STEAM_RUNNING`]), and
//! [`shutdown`] is how a caller closes it first.
//!
//! Hoard goes in front of `%command%` once ([`wrap`]) and from then on applies
//! its own options without touching Steam again; see `launch::run`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{binkv, kv};
use crate::atomic_write::write_atomic;

/// The error text of a write refused because Steam is open. Clients match it
/// to offer closing Steam.
pub const STEAM_RUNNING: &str = "steam_running";

/// How Steam knows the game: an app from the store or a shortcut added to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum SteamKey {
    App(u64),
    Shortcut(u32),
}

impl SteamKey {
    /// What `steam://rungameid/` takes. A shortcut's is its id in the high
    /// half with Steam's shortcut flag in the low one.
    pub fn rungameid(self) -> u64 {
        match self {
            SteamKey::App(id) => id,
            SteamKey::Shortcut(id) => (u64::from(id) << 32) | 0x0200_0000,
        }
    }

    /// The key `CompatToolMapping` files the game under.
    fn compat_id(self) -> String {
        match self {
            SteamKey::App(id) => id.to_string(),
            SteamKey::Shortcut(id) => id.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub app_id: u32,
    pub name: String,
    /// As Steam keeps it, usually in double quotes.
    pub exe: String,
    #[serde(default)]
    pub start_dir: String,
    pub launch_options: String,
    #[serde(skip)]
    pub file: PathBuf,
}

pub fn unquote(raw: &str) -> &str {
    let s = raw.trim();
    s.strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(s)
        .trim()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatTool {
    /// Steam's internal name, what `CompatToolMapping` stores.
    pub name: String,
    pub label: String,
}

// ---- where Steam keeps things

/// The Steam install among the libraries: the one with `config/config.vdf`.
pub fn root(libs: &[PathBuf]) -> Option<PathBuf> {
    libs.iter()
        .find(|l| l.join("config").join("config.vdf").is_file())
        .cloned()
}

/// `userdata/<id>/config` of the account signed in last: the one whose
/// `localconfig.vdf` Steam wrote most recently.
fn user_config(libs: &[PathBuf]) -> Option<PathBuf> {
    let users = crate::steam::steam_user_dirs(libs).ok()?;
    users
        .into_iter()
        .map(|u| u.join("config"))
        .filter_map(|c| {
            let at = std::fs::metadata(c.join("localconfig.vdf"))
                .and_then(|m| m.modified())
                .ok()?;
            Some((at, c))
        })
        .max_by_key(|(at, _)| *at)
        .map(|(_, c)| c)
}

pub fn shortcuts(libs: &[PathBuf]) -> Vec<Shortcut> {
    let Ok(users) = crate::steam::steam_user_dirs(libs) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for user in users {
        let file = user.join("config").join("shortcuts.vdf");
        let Some(root) = std::fs::read(&file).ok().and_then(|b| binkv::parse(&b)) else {
            continue;
        };
        let Some(binkv::Value::Map(entries)) = root.get("shortcuts") else {
            continue;
        };
        for (_, e) in entries {
            let (Some(app_id), Some(name)) = (
                e.get("appid").and_then(binkv::Value::u32),
                e.get("appname").and_then(binkv::Value::str),
            ) else {
                continue;
            };
            out.push(Shortcut {
                app_id,
                name: name.trim().to_string(),
                exe: e.get("exe").and_then(binkv::Value::str).unwrap_or_default(),
                start_dir: e
                    .get("startdir")
                    .and_then(binkv::Value::str)
                    .unwrap_or_default(),
                launch_options: e
                    .get("launchoptions")
                    .and_then(binkv::Value::str)
                    .unwrap_or_default(),
                file: file.clone(),
            });
        }
    }
    out
}

const APPS: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
const MAPPING: [&str; 5] = [
    "InstallConfigStore",
    "Software",
    "Valve",
    "Steam",
    "CompatToolMapping",
];

/// The game's launch options as Steam has them; empty when it has none.
pub fn launch_options(libs: &[PathBuf], key: SteamKey) -> String {
    match key {
        SteamKey::App(id) => user_config(libs)
            .and_then(|c| std::fs::read(c.join("localconfig.vdf")).ok())
            .and_then(|b| kv::parse(&String::from_utf8_lossy(&b)))
            .and_then(|root| {
                let mut path = APPS.to_vec();
                let id = id.to_string();
                path.push(&id);
                path.push("LaunchOptions");
                root.path(&path).and_then(kv::Node::str).map(str::to_string)
            })
            .unwrap_or_default(),
        SteamKey::Shortcut(id) => shortcuts(libs)
            .into_iter()
            .find(|s| s.app_id == id)
            .map(|s| s.launch_options)
            .unwrap_or_default(),
    }
}

pub fn set_launch_options(libs: &[PathBuf], key: SteamKey, value: &str) -> Result<()> {
    if running() {
        bail!(STEAM_RUNNING);
    }
    match key {
        SteamKey::App(id) => {
            let file = user_config(libs)
                .context("no Steam account on this machine")?
                .join("localconfig.vdf");
            let text = std::fs::read_to_string(&file)
                .with_context(|| format!("reading {}", file.display()))?;
            let mut root = kv::parse(&text)
                .with_context(|| format!("{} is not a file Hoard can read", file.display()))?;
            let mut path = APPS.to_vec();
            let id = id.to_string();
            path.push(&id);
            let app = root
                .map_at(&path)
                .context("Steam's settings are not laid out as expected")?;
            if value.is_empty() {
                app.remove("LaunchOptions");
            } else {
                app.set("LaunchOptions", value);
            }
            save_text(&file, &kv::write(&root))
        }
        SteamKey::Shortcut(id) => {
            let file = shortcuts(libs)
                .into_iter()
                .find(|s| s.app_id == id)
                .map(|s| s.file)
                .context("that shortcut is not in Steam any more")?;
            let bytes =
                std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let mut root = binkv::parse(&bytes)
                .with_context(|| format!("{} is not a file Hoard can read", file.display()))?;
            let entries = root
                .entries_mut()
                .and_then(|e| {
                    e.iter_mut()
                        .find(|(k, _)| k.eq_ignore_ascii_case(b"shortcuts"))
                })
                .and_then(|(_, v)| v.entries_mut())
                .context("Steam's shortcuts are not laid out as expected")?;
            let entry = entries
                .iter_mut()
                .map(|(_, v)| v)
                .find(|v| v.get("appid").and_then(binkv::Value::u32) == Some(id))
                .context("that shortcut is not in Steam any more")?;
            entry.set_str("LaunchOptions", value);
            backup_once(&file)?;
            write_atomic(&file, &binkv::write(&root))
        }
    }
}

/// The Proton build Steam runs the game with, when one was picked for it.
pub fn compat_tool(libs: &[PathBuf], key: SteamKey) -> Option<String> {
    let file = root(libs)?.join("config").join("config.vdf");
    let bytes = std::fs::read(file).ok()?;
    let root = kv::parse(&String::from_utf8_lossy(&bytes))?;
    let id = key.compat_id();
    let mut path = MAPPING.to_vec();
    path.push(&id);
    path.push("name");
    root.path(&path)
        .and_then(kv::Node::str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Picks the Proton build for the game, or `None` for Steam's default.
pub fn set_compat_tool(libs: &[PathBuf], key: SteamKey, tool: Option<&str>) -> Result<()> {
    if running() {
        bail!(STEAM_RUNNING);
    }
    let file = root(libs)
        .context("no Steam install on this machine")?
        .join("config")
        .join("config.vdf");
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let mut root = kv::parse(&text)
        .with_context(|| format!("{} is not a file Hoard can read", file.display()))?;
    let mapping = root
        .map_at(&MAPPING)
        .context("Steam's settings are not laid out as expected")?;
    let id = key.compat_id();
    match tool {
        None => mapping.remove(&id),
        Some(name) => {
            let entry = mapping
                .map_at(&[&id])
                .context("Steam's settings are not laid out as expected")?;
            entry.set("name", name);
            entry.set("config", "");
            entry.set("priority", "250");
        }
    }
    save_text(&file, &kv::write(&root))
}

/// The Proton builds this machine has: Valve's, from the libraries, and the
/// ones dropped into `compatibilitytools.d` (GE-Proton and the like).
pub fn compat_tools(libs: &[PathBuf]) -> Vec<CompatTool> {
    let mut out: Vec<CompatTool> = Vec::new();
    let mut valve: Vec<(u32, CompatTool)> = Vec::new();
    for lib in libs {
        let Ok(dirs) = std::fs::read_dir(lib.join("steamapps").join("common")) else {
            continue;
        };
        for d in dirs.flatten() {
            let label = d.file_name().to_string_lossy().into_owned();
            if !d.path().join("proton").is_file() {
                continue;
            }
            if let Some((rank, name)) = valve_name(&label) {
                valve.push((rank, CompatTool { name, label }));
            }
        }
    }
    valve.sort_by_key(|v| std::cmp::Reverse(v.0));
    // Steam's own alias for whichever Proton is stable now: it has no folder
    // of its own and resolves to one of the above (steamclient.so, 12-2026).
    if !valve.is_empty() {
        out.push(CompatTool {
            name: "proton-stable".into(),
            label: "Proton Stable".into(),
        });
    }
    out.extend(valve.into_iter().map(|(_, t)| t));
    let mut custom_dirs: Vec<PathBuf> = libs
        .iter()
        .map(|l| l.join("compatibilitytools.d"))
        .collect();
    if let Some(home) = std::env::var_os("HOME") {
        custom_dirs.push(
            PathBuf::from(home)
                .join(".steam")
                .join("root")
                .join("compatibilitytools.d"),
        );
    }
    for dir in custom_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let Some(root) = std::fs::read_to_string(e.path().join("compatibilitytool.vdf"))
                .ok()
                .and_then(|t| kv::parse(&t))
            else {
                continue;
            };
            let Some(kv::Node::Map(tools)) = root.path(&["compatibilitytools", "compat_tools"])
            else {
                continue;
            };
            for (name, t) in tools {
                let label = t
                    .get("display_name")
                    .and_then(kv::Node::str)
                    .unwrap_or(name)
                    .to_string();
                out.push(CompatTool {
                    name: name.clone(),
                    label,
                });
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.name.clone()));
    out
}

/// Valve's builds are named after their folder: `Proton - Experimental` is
/// `proton_experimental`, `Proton 9.0` is `proton_9`, and before 7 the minor
/// counted too (`Proton 6.3` is `proton_63`). The rank sorts newest first.
pub(crate) fn valve_rank(folder: &str) -> Option<u32> {
    valve_name(folder).map(|(rank, _)| rank)
}

fn valve_name(folder: &str) -> Option<(u32, String)> {
    let rest = folder.strip_prefix("Proton")?.trim();
    let lower = rest.trim_start_matches('-').trim().to_ascii_lowercase();
    match lower.as_str() {
        "experimental" => return Some((u32::MAX, "proton_experimental".into())),
        "hotfix" => return Some((u32::MAX - 1, "proton_hotfix".into())),
        _ => {}
    }
    let (major, minor) = lower.split_once('.').unwrap_or((&lower, "0"));
    let major: u32 = major.parse().ok()?;
    let minor: u32 = minor.parse().ok()?;
    let name = if major >= 7 {
        format!("proton_{major}")
    } else {
        format!("proton_{major}{minor}")
    };
    Some((major * 100 + minor, name))
}

fn backup_once(file: &Path) -> Result<()> {
    let mut name = file.as_os_str().to_owned();
    name.push(".hoard-backup");
    let backup = PathBuf::from(name);
    if !backup.exists() {
        std::fs::copy(file, &backup)
            .with_context(|| format!("keeping a copy of {}", file.display()))?;
    }
    Ok(())
}

fn save_text(file: &Path, text: &str) -> Result<()> {
    backup_once(file)?;
    write_atomic(file, text.as_bytes())
}

// ---- Steam itself

/// Is the Steam client open? Its helper processes (`steamwebhelper`) don't
/// count: they only live while it does.
pub fn running() -> bool {
    // No answer counts as open, here and below: a change Steam undoes on its way
    // out is worse than one that waits.
    if crate::install::running_under_flatpak() {
        return super::host::process_names()
            .is_none_or(|names| names.iter().any(|n| is_client(n.as_ref())));
    }
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    let all = sys.processes();
    all.is_empty() || all.values().any(|p| is_client(p.name()))
}

/// The Steam client's own process, by name.
pub fn is_client(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    name == "steam" || name.eq_ignore_ascii_case("steam.exe") || name == "steam_osx"
}

/// Asks Steam to quit, the way its own menu does, and waits for it. Games it
/// started close with it.
pub fn shutdown(libs: &[PathBuf]) -> Result<()> {
    if !running() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    let asked = root(libs)
        .map(|root| {
            std::process::Command::new(root.join("steam.exe"))
                .arg("-shutdown")
                .spawn()
                .is_ok()
        })
        .unwrap_or(false);
    #[cfg(target_os = "macos")]
    let asked = {
        let _ = libs;
        let quiet = |c: &mut std::process::Command| {
            c.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok()
        };
        quiet(
            std::process::Command::new("osascript")
                .args(["-e", r#"tell application "Steam" to quit"#]),
        ) || quiet(
            std::process::Command::new("/Applications/Steam.app/Contents/MacOS/steam_osx")
                .arg("-shutdown"),
        )
    };
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let asked = {
        let _ = libs;
        let quiet = |c: &mut std::process::Command| {
            c.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok()
        };
        // Ask whichever Steam is actually running: on Linux a host can have a
        // native `steam` wrapper on PATH while the Flatpak client is the one
        // open (or vice versa).
        const ASK: &str = "if command -v flatpak >/dev/null && flatpak ps --columns=application 2>/dev/null | grep -qx com.valvesoftware.Steam; then \
                               exec flatpak run com.valvesoftware.Steam -shutdown; \
                           elif command -v steam >/dev/null; then \
                               exec steam -shutdown; \
                           else \
                               exec flatpak run com.valvesoftware.Steam -shutdown; \
                           fi";
        if crate::install::running_under_flatpak() {
            quiet(super::host::command("sh").args(["-c", ASK]))
        } else {
            quiet(std::process::Command::new("sh").args(["-c", ASK]))
        }
    };
    if !asked {
        bail!("could not ask Steam to close");
    }
    let until = Instant::now() + Duration::from_secs(45);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(500));
        if !running() {
            // Steam writes its files on the way out; give the last one a moment.
            std::thread::sleep(Duration::from_secs(1));
            return Ok(());
        }
    }
    bail!("Steam did not close")
}

// ---- Hoard in front of %command%

const MARK: &str = " run --game ";

/// Where Hoard's part of a launch line is, and the game it names.
fn find_wrapper(line: &str) -> Option<(usize, usize, &str)> {
    let mut from = 0;
    while let Some(off) = line[from..].find(MARK) {
        let at = from + off;
        from = at + MARK.len();
        if !line[..at].ends_with('"') {
            continue;
        }
        let Some(open) = line[..at - 1].rfind('"') else {
            continue;
        };
        let file = line[open + 1..at - 1]
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("");
        // `hoardd` is the runner on Windows (`super::runner_binary`).
        let file = file
            .get(file.len().saturating_sub(4)..)
            .filter(|ext| ext.eq_ignore_ascii_case(".exe"))
            .map_or(file, |_| &file[..file.len() - 4]);
        if !(file.eq_ignore_ascii_case("hoard") || file.eq_ignore_ascii_case("hoardd")) {
            continue;
        }
        let rest = &line[from..];
        let Some(sep) = rest.find(" -- ") else {
            continue;
        };
        let slug = &rest[..sep];
        if slug.is_empty() || slug.contains(char::is_whitespace) {
            continue;
        }
        return Some((open, from + sep + 4, slug));
    }
    None
}

/// The game a launch line hands to Hoard, if it does.
pub fn wrapped_game(line: &str) -> Option<&str> {
    find_wrapper(line).map(|(_, _, slug)| slug)
}

/// The `hoard` a launch line starts, and the game it hands it.
pub fn wrapped_runner(line: &str) -> Option<(&str, &str)> {
    let (open, _, slug) = find_wrapper(line)?;
    let rest = &line[open + 1..];
    Some((&rest[..rest.find('"')?], slug))
}

/// The line with Hoard right before `%command%`. What was in front stays in
/// front (variables, `gamemoderun`, another wrapper): Hoard then starts the
/// game itself and nothing else. A line without `%command%` is Steam's older
/// form, arguments for the game, and keeps meaning that.
///
/// Inside quotes (`bash -c "%command%"`) it stays inside them: our own quotes
/// close and reopen the user's, so the shell still sees one argument. In front of
/// the quote, `bash -c` would get Hoard alone as its script and drop the rest.
pub fn wrap(line: &str, hoard: &Path, slug: &str) -> String {
    let line = unwrap(line);
    let token = format!("\"{}\"{MARK}{slug} -- ", hoard.display());
    match line.find("%command%") {
        Some(at) => format!("{}{token}{}", &line[..at], &line[at..]),
        None if line.trim().is_empty() => format!("{token}%command%"),
        None => format!("{token}%command% {}", line.trim()),
    }
}

/// The line as it was before [`wrap`].
pub fn unwrap(line: &str) -> String {
    let mut out = line.to_string();
    while let Some((start, end, _)) = find_wrapper(&out) {
        out.replace_range(start..end, "");
    }
    let out = out.trim().to_string();
    if out == "%command%" {
        String::new()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_run_by_their_long_id() {
        assert_eq!(
            SteamKey::Shortcut(4_252_986_850).rungameid(),
            18_266_439_431_101_612_032
        );
        assert_eq!(SteamKey::App(698_780).rungameid(), 698_780);
    }

    #[test]
    fn hoard_goes_right_before_the_command() {
        let hoard = Path::new("/home/u/.local/bin/hoard");
        let line = "/home/u/run.sh %command% --launcher-skip";
        let wrapped = wrap(line, hoard, "cyberpunk-2077");
        assert_eq!(
            wrapped,
            "/home/u/run.sh \"/home/u/.local/bin/hoard\" run --game cyberpunk-2077 -- %command% --launcher-skip"
        );
        assert_eq!(wrapped_game(&wrapped), Some("cyberpunk-2077"));
        assert_eq!(unwrap(&wrapped), line);
        // Twice is once.
        assert_eq!(wrap(&wrapped, hoard, "cyberpunk-2077"), wrapped);
    }

    #[test]
    fn an_empty_line_or_bare_arguments_keep_their_meaning() {
        let hoard = Path::new("C:\\Users\\u\\AppData\\Local\\hoard\\bin\\hoard.exe");
        let w = wrap("", hoard, "factorio");
        assert_eq!(w, "\"C:\\Users\\u\\AppData\\Local\\hoard\\bin\\hoard.exe\" run --game factorio -- %command%");
        assert_eq!(unwrap(&w), "");
        let w = wrap("-novid -console", hoard, "factorio");
        assert!(w.ends_with("-- %command% -novid -console"));
        assert_eq!(unwrap(&w), "%command% -novid -console");
    }

    #[test]
    fn the_service_in_front_on_windows_is_found_and_taken_out() {
        let hoardd = Path::new("C:\\Users\\u\\AppData\\Local\\hoard\\bin\\hoardd.exe");
        let w = wrap("-novid", hoardd, "factorio");
        assert_eq!(wrapped_game(&w), Some("factorio"));
        assert_eq!(
            wrapped_runner(&w),
            Some((
                "C:\\Users\\u\\AppData\\Local\\hoard\\bin\\hoardd.exe",
                "factorio"
            ))
        );
        assert_eq!(unwrap(&w), "%command% -novid");
        // A line `hoard.exe` was put in front of comes out with the service.
        let before = wrap("", Path::new("C:\\h\\HOARD.EXE"), "factorio");
        assert_eq!(wrapped_game(&before), Some("factorio"));
        assert_eq!(
            wrap(&before, hoardd, "factorio"),
            "\"C:\\Users\\u\\AppData\\Local\\hoard\\bin\\hoardd.exe\" run --game factorio -- %command%"
        );
    }

    #[test]
    fn a_line_that_only_looks_like_it_is_left_alone() {
        let line = "\"/opt/other\" run --game x -- %command%";
        assert_eq!(wrapped_game(line), None);
        assert_eq!(unwrap(line), line);
    }

    #[test]
    fn a_quoted_command_stays_one_argument() {
        let line = "bash -c \"%command%\"";
        let wrapped = wrap(line, Path::new("/usr/bin/hoard"), "celeste");
        assert_eq!(
            wrapped,
            "bash -c \"\"/usr/bin/hoard\" run --game celeste -- %command%\""
        );
        assert_eq!(wrapped_game(&wrapped), Some("celeste"));
        assert_eq!(unwrap(&wrapped), line);
    }

    /// The line as a shell runs it, with `echo` in Hoard's place: the game has to
    /// reach it whole, quoted or not.
    #[cfg(unix)]
    #[test]
    fn a_shell_hands_the_game_to_hoard() {
        for line in ["%command%", "env A=1 %command%", "sh -c \"%command%\""] {
            let run = wrap(line, Path::new("/bin/echo"), "celeste")
                .replace("%command%", "/games/celeste -windowed");
            let out = std::process::Command::new("sh")
                .args(["-c", &run])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "run --game celeste -- /games/celeste -windowed",
                "{line}"
            );
        }
    }

    #[test]
    fn valve_builds_are_named_like_steam_names_them() {
        assert_eq!(
            valve_name("Proton - Experimental").unwrap().1,
            "proton_experimental"
        );
        assert_eq!(valve_name("Proton Hotfix").unwrap().1, "proton_hotfix");
        assert_eq!(valve_name("Proton 9.0").unwrap().1, "proton_9");
        assert_eq!(valve_name("Proton 11.0").unwrap().1, "proton_11");
        assert_eq!(valve_name("Proton 6.3").unwrap().1, "proton_63");
        assert!(valve_name("Proton EasyAntiCheat Runtime").is_none());
    }

    fn steam_tree(dir: &Path) -> Vec<PathBuf> {
        let root = dir.join("steam");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(
            root.join("config/config.vdf"),
            "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n",
        )
        .unwrap();
        let user = root.join("userdata/42/config");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("localconfig.vdf"),
            "\"UserLocalConfigStore\"\n{\n}\n",
        )
        .unwrap();
        std::fs::write(
            user.join("shortcuts.vdf"),
            binkv::tests::shortcuts_file(&[(2_566_024_078, "REPO.exe", "\"/g/REPO.exe\"", "")]),
        )
        .unwrap();
        vec![root]
    }

    // Writes refuse while Steam is open, so these only run where it is not.
    #[test]
    fn options_and_proton_round_trip_through_steams_files() {
        if running() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let libs = steam_tree(dir.path());
        let app = SteamKey::App(698_780);
        set_launch_options(&libs, app, "PROTON_LOG=1 %command%").unwrap();
        assert_eq!(launch_options(&libs, app), "PROTON_LOG=1 %command%");
        let sc = SteamKey::Shortcut(2_566_024_078);
        set_launch_options(&libs, sc, "gamemoderun %command%").unwrap();
        assert_eq!(launch_options(&libs, sc), "gamemoderun %command%");
        assert_eq!(shortcuts(&libs)[0].name, "REPO.exe");
        set_compat_tool(&libs, sc, Some("proton_experimental")).unwrap();
        assert_eq!(
            compat_tool(&libs, sc).as_deref(),
            Some("proton_experimental")
        );
        set_compat_tool(&libs, sc, None).unwrap();
        assert_eq!(compat_tool(&libs, sc), None);
        assert!(libs[0].join("config/config.vdf.hoard-backup").is_file());
    }
}
