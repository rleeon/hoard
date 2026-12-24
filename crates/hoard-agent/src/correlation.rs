//! Detection: correlating a process with a write (phase 3, ADR 0020). The
//! strongest signal there is.
//!
//! The most reliable sign that a folder is a save: it was rewritten while a GAME
//! process, not a system one, was alive. It depends on neither the name nor the
//! extension, so it catches saves with GUID names or in languages the name signal
//! would never touch (the manifest benchmark measures about 6% recall from the
//! name alone; see `scoring::bench`).
//!
//! The mechanism here is a persisted store of observations. When the
//! `SaveWatcher` emits a write on a directory, the agent calls
//! [`CorrelationStore::record`] with a snapshot of the live processes
//! ([`sample_game_processes`]); the store attributes the write to the most likely
//! game process and saves it. Scoring asks [`CorrelationStore::signal_for`] and
//! adds [`CORRELATION_BONUS`] (+0.50).
//!
//! Integration note: the observer loop (wiring `SaveWatcher` over `roots.rs`'
//! roots plus a `sysinfo` sample on each event) lives in the agent's scheduler and
//! gets wired up in a later step. This module provides the store, the sampling and
//! the signal, all testable in isolation. Cold, meaning a game never observed, the
//! signal is 0. That is the ADR's known limit: correlation needs at least one
//! observed play session.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sysinfo::System;

/// ADR 0020 §2's score bonus for process-to-write correlation. It is the dominant
/// signal: on its own, plus any weak evidence, it already clears the
/// auto-confirmed cutoff (0.60).
pub const CORRELATION_BONUS: f32 = 0.50;

/// Processes that are NEVER the game: system, shells, browsers, Hoard itself, and
/// the launchers and overlays that run alongside a game without being it. Matched
/// by case-insensitive substring against the process name.
const NON_GAME_PROCESS: &[&str] = &[
    // Sistema / shells.
    "svchost",
    "systemd",
    "kthreadd",
    "kworker",
    "gnome-shell",
    "plasmashell",
    "xorg",
    "pipewire",
    "pulseaudio",
    "csrss",
    "winlogon",
    "services.exe",
    "lsass",
    "dwm.exe",
    "windowserver",
    "loginwindow",
    // Generic browsers and runtimes.
    "chromium",
    "firefox",
    "msedge",
    "safari",
    // System daemons seen slipping through as "game" (they were attributing
    // writes to dockerd, avahi and the like). Matched by name substring.
    "dockerd",
    "containerd",
    "multipathd",
    "avahi-daemon",
    "systemd-",
    "gvfsd",
    "gsd-",
    "pipewire-",
    "wireplumber",
    // Root daemons and a snap app on one Ubuntu laptop, 22 to 24 Nov 2026: each
    // asked for a detection scan of about 3 s. A root process's executable can't
    // be read, so the system-path rule never sees them. `unattended-upgr` is how
    // Linux cuts `unattended-upgrades` to 15 characters.
    "udisksd",
    "snapd",
    "unattended-upgr",
    "apport",
    "whatsapp",
    // Launchers, overlays and clients (not the game itself).
    "steamwebhelper",
    "epicgameslauncher",
    "galaxyclient",
    "battle.net",
    "eadesktop",
    "ubisoftconnect",
    "uplay",
    // The real Ubisoft client that Ubisoft-on-Steam games launch inside the
    // prefix: neither "ubisoftconnect" nor "uplay" is a substring of
    // `UbisoftGameLauncher.exe` or `UbisoftGameLauncher64.exe` (its `upc.exe`
    // sibling goes in the EXACT list). It rewrites
    // `.../Ubisoft Game Launcher/savegames/...` with its own cloud sync and
    // outlives the game, so the correlation never ends. See the PoP 2008
    // incident, jul-2026.
    "ubisoftgamelauncher",
    // Wine, Proton and Steam-runtime plumbing on Linux: it wraps the game without
    // being it. Without this the `.first()` attribution keeps a wrapper
    // (`reaper`, `proton`, `wineserver`) instead of the real executable. Wine's
    // and Proton's own processes go by prefix and `reaper` by exact name, see
    // [`NON_GAME_PROCESS_PREFIX`].
    "pressure-vessel",
    "pv-bwrap",
    "srt-bwrap",
    // The runtime's other tools, for when their executable can't be read
    // (`srt-logger`, `x86_64-linux-gnu-srt-launcher-service`).
    "srt-logger",
    "srt-client",
    "-srt-launcher",
    "steam-runtime",
    "gameoverlayui",
    "steamerrorreporter",
    "winedevice",
    "plugplay.exe",
    "rpcss.exe",
    "conhost.exe",
    // Overlays and background utilities seen correlating wrongly with save folders
    // (RivaTuner, AMD, Windows tools). They touch and watch folders (Steam Cloud
    // rewrites the save while they run) without being the game. Matched by name
    // substring.
    "ctfmon",
    "taskhost",
    "rtss",
    "encoderserver",
    "rivatuner",
    "radeonsoftware",
    "windhawk",
    // GPU vendor overlays and helpers on Windows: they live in Program Files, so
    // the system-path rule does not reach them and, unlike the System32 ones, they
    // have to be named. They idle at about 0% CPU, so `sample_game_processes`'
    // CPU ordering already demotes them; this is only a safety net for the rare
    // case of a paused game. "NVIDIA Overlay.exe", "nvcontainer.exe".
    "nvidia",
    "nvcontainer",
    // AMD's service and MSI Afterburner asked for a scan every few minutes of one
    // evening (Oct 2026), so they do not always idle.
    "amdrsserv",
    "msiafterburner",
    // Chat and dev apps that live alongside the game and correlated wrongly with
    // save folders (a chat client alive while Steam Cloud rewrote one game's save,
    // attributed to the chat client). They live in AppData/Local on Windows or
    // /usr on Linux, so the path does not always reach them and they have to be
    // named. Matched by substring.
    "discord",
    "slack",
    "claude",
    "anthropic",
    "opencode",
    // OneDrive (sync daemon), Xbox / GamingServices (Windows gaming
    // infrastructure, not the game itself).
    "onedrive",
    "xbox",
    "gamingservices",
    "gamebar",
    // Desktop tools seen firing "heavy untracked game-like process" in production
    // (jul-2026 log): launchers and managers, scripting, office software, editors
    // and utilities. They live outside system paths, so they have to be named.
    "playnite",
    "autohotkey",
    "mspaint",
    "topaz",
    "winrar",
    "quicklook",
    "microsoft.media.player",
    "sdxhelper",
    "devenv",
    "winword",
    "crossdeviceservice",
    "logipluginservice",
    "generate_emu_config",
    // A Switch emulator's mod configurator (Oct 2026).
    "nx optimizer",
    // AI and desktop apps with their own installer in the user profile
    // (`%LOCALAPPDATA%\Programs\...`, `/opt/...`): neither the system-path rule
    // nor "electron" (the process name is the app's, not the runtime's) reached
    // them. Reported jul-2026: one of them inherited another game's folder and
    // auto-track tracked it under its name.
    "chatgpt",
    "copilot",
    "windsurf",
    "ollama",
    "lmstudio",
    "notion",
    "obsidian",
    // Capture and streaming: they run alongside the game and burn CPU, so
    // `sample_game_processes`' CPU ordering does not demote them and they can win
    // the attribution off the real game.
    "obs64",
    "obs32",
    "obs-studio",
    "streamlabs",
    // File sync clients: not games and, worse, they REWRITE the folder we watch,
    // which is the very signal correlation is attributed from. OneDrive was
    // already above; these are the others.
    "dropbox",
    "nextcloud",
    "megasync",
    "syncthing",
    "pcloud",
    "googledrive",
    // The helper processes of embedded web engines: Hoard's own window on Linux
    // runs on WebKit, and a Faugus user's Dawnwalker was named "WebKitWebProces"
    // after one (03-11-2026; Linux cuts process names to 15 characters, hence the
    // short forms). Never "webkit" alone: Super Web Kittens is a game.
    "webkitwebproc",
    "webkitnetworkpr",
    "webkitgpuproc",
    "msedgewebview",
    "qtwebengineproc",
    "crashpad_handle",
    "cefsharp.browse",
];

/// Processes that are never a game but whose name is too short for a substring
/// match without false positives (`"code"` collided with `codename.exe` and
/// `decode.exe`). Applied as an EXACT, case-insensitive match on the process and
/// executable basename.
///
/// `"upc"` is the Ubisoft client (sibling of `UbisoftGameLauncher.exe`, which does
/// go by substring); as a substring it would catch legitimate exes like
/// `upcoming.exe`. `"setup"` is installers (as a substring it would catch games
/// with "setup" in the folder); `"achievements"` is the GSE/Goldberg achievement
/// watcher, which runs alongside the emulated game without being it. `"cursor"`
/// and `"zed"` are editors: as substrings they would eat `Precursor.exe` or any
/// game with "zed" inside it (`Fuzed.exe`). `"steam"` is the Steam client's
/// process name on Linux, always running on a Deck: the substring list only
/// knew the Windows `steam.exe`, so every folder written while Steam was up
/// could be pinned on it (and from there named after the one catalogue game
/// that lists `steam` as its launcher).
const NON_GAME_PROCESS_EXACT: &[&str] = &[
    "steam",
    // Steam's Windows service and its macOS binary.
    "steamservice.exe",
    "steam_osx",
    // Hoard itself (`hoard-desktop`, `hoard-screen` and the rest go by prefix).
    "hoard",
    "hoardd",
    "hoardd.exe",
    // Wine's own loader and Proton's launcher script.
    "wine",
    "proton",
    // Clients, browsers and runtimes that used to go by substring and ate the
    // games that only contain their name (`sevenscarletsteam.exe`,
    // `felixthereaper.exe`, `anodeheart.exe`, `uruexplorer.exe`). See
    // [`NON_GAME_PROCESS_PREFIX`] for the count.
    "steam.exe",
    "origin.exe",
    "explorer.exe",
    "brave",
    "brave.exe",
    "chrome",
    "chrome.exe",
    "node",
    "node.exe",
    "nodejs",
    "reaper",
    "reaper.exe",
    "electron",
    "electron.exe",
    "code",
    "code.exe",
    "upc",
    "upc.exe",
    "setup",
    "setup.exe",
    "achievements",
    "achievements.exe",
    "cursor",
    "cursor.exe",
    "zed",
    "zed.exe",
    // A browser (Perplexity's) and AMD's command-line helper: too short to match
    // by substring without catching some game's executable.
    "comet",
    "comet.exe",
    "cncmd",
    "cncmd.exe",
    // Compilers and build tools burn a core for minutes and asked for a
    // detection scan on every build.
    "rustc",
    "rustc.exe",
    "cargo",
    "cargo.exe",
    "cc1",
    "cc1plus",
    "cl.exe",
    "link.exe",
    "ld",
    "ld.lld",
    // Same laptop, same days: `bash` seven times, `llama-bench` four. `python3`
    // and `java` stay out on purpose: Ren'Py games and Minecraft run under
    // those names.
    "bash",
    "snap",
    "llama-bench",
    "odoo",
];

/// Never a game, matched at the START of the process or executable name: families
/// whose members share a stem (`wineserver`, `wine64-preloader`, `winedevice.exe`;
/// `kwin_wayland`, `kwin_x11`; `Google Chrome Helper`) where a substring would also
/// eat the games that merely contain it. Run over the manifest's 31,061 launch
/// executables on 26-11-2026, the substring rules rejected 275 of them:
/// `horrorwine.exe`, `blackwind.exe`, `badbusiness.x86_64`, `bravehand.exe` and
/// 140 builds named `*steam.exe` among them.
///
/// Each stem names the real programs, not a word: a bare "wine", "steam ",
/// "wayland", "proton" or "hoard" still ate `winexy.exe`, `Steam Marines.exe`,
/// `Waylanders.exe`, `ProtonGame.exe` and `HoardingSimulator.exe` (01-12-2026).
const NON_GAME_PROCESS_PREFIX: &[&str] = &[
    // Wine's programs, as Proton Experimental ships them (`files/bin` and
    // `lib/wine/*-windows`), plus the loaders' `wine-preloader`, `wine64*` and
    // the `wine-ge`/`wine-tkg` builds. Linux cuts `winemenubuilder.exe` to
    // `winemenubuilder`, hence prefixes.
    "wine-",
    "wine64",
    "wineserver",
    "wineboot",
    "winebrowser",
    "winecfg",
    "wineconsole",
    "winedbg",
    "winedevice",
    "winefile",
    "winemenubuilder",
    "winemine",
    "winemsibuilder",
    "winepath",
    "winetricks",
    "protontricks",
    "protonup",
    "protonplus",
    "kwin",
    "dbus",
    // `Xwayland`, `xwaylandvideobridge` and the `wayland-*` helpers; GDM's
    // session wrapper is `gdm-wayland-session`.
    "xwayland",
    "wayland-",
    "gdm-",
    // The macOS client's `Steam Helper (GPU)` and siblings.
    "steam helper",
    "hoard-",
    "hoard.",
    "brave browser",
    "google chrome",
    "chrome_",
];

/// Folders under `steamapps/common` that hold Steam's own tools, not a game,
/// matched at the start of the lowercase folder name. Proton's go by the
/// shapes Valve gives them (`Proton - Experimental`, `Proton 9.0 (Beta)`,
/// `Proton Hotfix`, the anticheat runtimes): a bare "proton" would take the
/// game Protonwar with them.
const STEAM_TOOL_FOLDERS: &[&str] = &[
    "proton - ",
    "proton hotfix",
    "proton easyanticheat",
    "proton battleye",
    "steamlinuxruntime",
    "steamworks shared",
    "steam controller configs",
    "steamvr",
];

/// Steam's client and its runtime on Linux, and where custom Proton builds go:
/// nothing in them is a game.
const STEAM_CLIENT_DIRS: &[&str] = &[
    "/steamrt64/",
    "/ubuntu12_32/",
    "/ubuntu12_64/",
    "/compatibilitytools.d/",
];

/// A process born inside this window after the SYSTEM booted is autostart
/// infrastructure (chat clients, trays, GPU overlays, `node` daemons), not a game
/// the user launched. It is vetoed as a correlation SOURCE rather than as a game
/// outright: `is_game_like` is untouched, so a game auto-launched at boot is still
/// detected by name or handle; it just is not used to ATTRIBUTE a save folder,
/// which is where the poison came from (a chat client alive since boot inheriting
/// a game's save).
const BOOT_AUTOSTART_GRACE_SECS: u64 = 120;

/// How many consecutive ticks a process other than the attributed one has to win
/// before it steals an already-settled correlation. Without this, `record` was
/// last-writer-wins: one unlucky tick (a chat client primary while Steam Cloud
/// rewrote the save) clobbered the game's real exe.
const ATTRIBUTION_SWITCH_STREAK: u32 = 3;

/// Minimum CPU for a process to count as the SOURCE of a correlation. Whatever
/// wrote the folder was executing; a resident at about 0% cannot have been, and
/// that is exactly how the store got poisoned: something else rewrote the folder
/// (Steam Cloud, GSE) with the game not alive, and the attribution fell on the
/// first "game-like" process on the system even after hours asleep (the MOUSE
/// case: an hourly task inherited the folder and fired GameStarted every hour for
/// days). The threshold is low on purpose: the sample arrives just after the
/// write, when the real writer always shows some CPU.
const CORRELATION_SOURCE_MIN_CPU_PCT: f32 = 0.5;

/// Consecutive phantom sessions (started and stopped on a weak signal without a
/// single write to the folder) that bring the observation down. A real game writes
/// its save while being played, and every write re-records the observation and
/// resets the strikes ([`CorrelationStore::record`]), so only a poisoned
/// attribution accumulates. See [`CorrelationStore::strike_phantom`].
pub const PHANTOM_SESSION_STRIKES: u32 = 2;

/// Un proceso vivo candidato a juego.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameProcess {
    pub name: String,
    pub exe: Option<PathBuf>,
}

/// SYSTEM path prefixes: an executable under them is not a game (daemons,
/// libraries, packaged-app runtimes). Games live in the user's home (Steam, Wine
/// `~/.wine*`, Lutris, Heroic, Flatpak data) or in `/opt/<game>`, never in `/usr`
/// or `/lib`. This filters the bulk of the observed junk (Brave threads in
/// `/opt/brave.com`, Electron in `/usr/lib/...`, `gsd-*` in `/usr/libexec`).
/// It covers Linux, SteamOS and macOS (`/System/` is system daemons; mac games
/// live in `/Applications/*.app`, not here).
/// Lowercase, as the path is compared lowercased: an uppercase `/System/` here
/// never matched anything.
const SYSTEM_EXE_PREFIXES: &[&str] = &[
    "/usr/", "/lib", "/lib64", "/bin", "/sbin", "/run/", "/system/",
];

/// The same for Windows: an exe under the Windows directory (`C:\Windows\`,
/// System32, SysWOW64, WinSxS) is the system's, never a game. Matched by the
/// substring `:/windows/` (slashes already turned forward) to cover any drive
/// letter. This filters
/// `RuntimeBroker.exe`, `ssh.exe`, `conhost.exe` and the rest, which on Windows
/// poisoned correlation because `SYSTEM_EXE_PREFIXES` held only Linux paths.
/// Inside a Wine prefix the same folder is `drive_c/windows/`, where a program
/// installed into System32 (a redistributable) runs from.
fn is_windows_system_exe(path: &str) -> bool {
    path.contains(":/windows/") || path.contains("/drive_c/windows/")
}

/// Wine's own programs as [`crate::process_image`] finds them, mapped from the
/// Wine build rather than the prefix: `services.exe`, `explorer.exe`,
/// `winedevice.exe` and the rest of what runs next to every game, from
/// `lib/wine/x86_64-windows/` (`i386-`, `aarch64-`), or the `.exe.so` straight
/// in `lib/wine/` of builds before 6.0. A runner that Lutris, Bottles or Heroic
/// downloaded lives in the home, outside the system paths.
fn is_wine_builtin(path: &str) -> bool {
    ["/lib/wine/", "/lib32/wine/", "/lib64/wine/"]
        .iter()
        .any(|d| path.contains(d))
        || path
            .split('/')
            .collect::<Vec<_>>()
            .windows(2)
            .any(|w| w[0] == "wine" && w[1].ends_with("-windows"))
}

/// `true` when the process looks like a game rather than system, launcher or
/// browser. It uses the name and, when available, the executable's path: a generic
/// thread name (`ThreadPoolForeg`) does not give the browser away, but its exe
/// does.
pub fn is_game_like(name: &str, exe: Option<&Path>) -> bool {
    is_named_like_game(name, exe) && !exe.is_some_and(is_system_exe)
}

/// [`is_game_like`] with the process model deciding first, on one look. When it is
/// off, unsure or the process has no executable on disk, the name lists decide as
/// before. It may turn down a process inside a game's own folder: a crash handler or
/// a launcher shipped with the game is no more the game than a browser is.
///
/// For a person picking from a list, who is the one watching. Where the agent acts
/// on its own it asks [`is_game_like_live`].
pub fn looks_like_game_now(
    sys: &System,
    pid: sysinfo::Pid,
    proc: &sysinfo::Process,
    name: &str,
    exe: Option<&Path>,
) -> bool {
    use crate::ai::process::{decide_sysinfo, Verdict};
    match exe
        .and_then(|e| decide_sysinfo(sys, pid, proc, name, e))
        .map(|d| d.verdict)
    {
        Some(Verdict::Game) => true,
        Some(Verdict::NonGame) => false,
        _ => is_game_like(name, exe),
    }
}

/// [`looks_like_game_now`], watched. With the process model on, a process is a game
/// only once it has lived a minute and kept looking like one across looks
/// ([`crate::ai::process::watch`]): a helper a compile starts and ends inside a
/// second never is. With the model off the lists decide on one look, as in 1.3.
pub fn is_game_like_live(
    sys: &System,
    pid: sysinfo::Pid,
    proc: &sysinfo::Process,
    name: &str,
    exe: Option<&Path>,
) -> bool {
    use crate::ai::process::{decide_sysinfo, watch, Verdict};
    let Some(decision) = exe.and_then(|e| decide_sysinfo(sys, pid, proc, name, e)) else {
        return is_game_like(name, exe);
    };
    let now = match decision.verdict {
        Verdict::Game => true,
        Verdict::NonGame => false,
        Verdict::Uncertain => is_game_like(name, exe),
    };
    watch::held(pid.as_u32(), proc.start_time(), now)
}

/// Which of the live game processes wrote `dir`, when one can be named. The models
/// answer, not the process list: [`crate::ai::process`] already said each of these is
/// a game, and [`crate::ai::writer`] says which one that folder belongs to. Being the
/// only game open proves nothing, and with two that fit it is nobody: a save may go on
/// with no process, a wrong one would count its hours and hold its restores.
///
/// `save_name` is the game the folder is tracked as, empty when it isn't tracked.
/// With the process model off it changes nothing, as in 1.3.
pub fn writer_for(games: Vec<GameProcess>, dir: &Path, save_name: &str) -> Vec<GameProcess> {
    use crate::ai::writer::{judge, Fit};
    if !crate::ai::process::is_enabled() {
        return games;
    }
    let mut fits = games.into_iter().filter(|g| {
        g.exe
            .as_deref()
            .and_then(|exe| judge(exe, dir, save_name))
            .is_some_and(|v| v.fit == Fit::Fits)
    });
    match (fits.next(), fits.next()) {
        (Some(only), None) => vec![only],
        _ => Vec::new(),
    }
}

/// [`is_game_like`] without the system-path half: nothing in the process name or
/// the executable's basename says system, launcher, browser or installer.
///
/// Inside a game's own Steam folder the exact names stop counting: there
/// `chrome.exe` is the game Chrome and `cargo.exe` is Leviathan: The Cargo, while
/// the browser and Rust's tool live elsewhere. Only the exact list; a launcher,
/// helper or installer shipped next to the game is still caught by the rest.
pub fn is_named_like_game(name: &str, exe: Option<&Path>) -> bool {
    let exact = !exe.is_some_and(is_in_steam_game_folder);
    let lower = name.trim().to_lowercase();
    if lower.is_empty() || is_non_game_name(&lower, exact) {
        return false;
    }
    // The process name can be a generic thread's, so also check the
    // executable's basename against the blacklist.
    match exe.and_then(|e| e.file_name()).and_then(|s| s.to_str()) {
        Some(base) => !is_non_game_name(&base.to_lowercase(), exact),
        None => true,
    }
}

fn is_non_game_name(lower: &str, exact: bool) -> bool {
    NON_GAME_PROCESS.iter().any(|bad| lower.contains(bad))
        || (exact && NON_GAME_PROCESS_EXACT.contains(&lower))
        || NON_GAME_PROCESS_PREFIX
            .iter()
            .any(|bad| lower.starts_with(bad))
        || is_installer_like(lower)
}

/// The executable is inside a game's folder of a Steam library
/// (`<library>/steamapps/common/<game>/...`), on any OS. The folders of Steam's
/// own tools (Proton, the Linux runtimes, the shared redistributables) do not
/// count.
fn is_in_steam_game_folder(exe: &Path) -> bool {
    let path = exe.to_string_lossy().to_lowercase().replace('\\', "/");
    let Some((_, rest)) = path.split_once("/steamapps/common/") else {
        return false;
    };
    let Some((folder, inner)) = rest.split_once('/') else {
        return false;
    };
    !folder.is_empty() && !inner.is_empty() && !is_steam_tool_folder(folder)
}

fn is_steam_tool_folder(folder: &str) -> bool {
    STEAM_TOOL_FOLDERS.iter().any(|t| folder.starts_with(t))
        || folder
            .strip_prefix("proton ")
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
}

/// Steam's own programs: the client and its runtime, and the tools Steam
/// installs as if they were games. With Steam open its runtime's `srt-logger`,
/// `srt-client-container` and `x86_64-linux-gnu-srt-launcher-service` passed for
/// games, and so did Proton's `xalia.exe` next to the game it ran (01-12-2026).
fn is_steam_tool_exe(path: &str) -> bool {
    STEAM_CLIENT_DIRS.iter().any(|d| path.contains(d))
        || path
            .split_once("/steamapps/common/")
            .and_then(|(_, rest)| rest.split_once('/'))
            .is_some_and(|(folder, _)| is_steam_tool_folder(folder))
}

/// The executable lives where the system, or Steam, keeps its own programs.
/// Compared lowercase and with forward slashes, whichever OS wrote the path.
pub fn is_system_exe(exe: &Path) -> bool {
    let path = exe.to_string_lossy().to_lowercase().replace('\\', "/");
    SYSTEM_EXE_PREFIXES.iter().any(|p| path.starts_with(p))
        || is_windows_system_exe(&path)
        || is_wine_builtin(&path)
        || is_steam_tool_exe(&path)
}

/// Multi-word installers and uninstallers that [`NON_GAME_PROCESS_EXACT`]'s EXACT
/// veto (only `setup` and `setup.exe`) does not catch: an exe like
/// `Codex Windows Sandbox Setup.exe` or `Elden Ring Installer.exe` passed
/// `is_game_like`, poisoned the correlation of the folder it rewrote, and in
/// `attribute_game_name` christened the save with its name. A "setup" substring
/// cannot be used, since it would catch games with the word inside; here we demand
/// it be the LAST token of the basename (or the name itself start with `unins`),
/// which tells an installer from a game that happens to mention the word.
pub(crate) fn is_installer_like(name: &str) -> bool {
    let stem = name.strip_suffix(".exe").unwrap_or(name).trim();
    if stem.starts_with("unins") {
        return true;
    }
    let last = stem.rsplit([' ', '_', '-']).next().unwrap_or(stem);
    matches!(last, "setup" | "installer" | "install" | "uninstall")
}

/// A snapshot of the live processes that look like games. `sys` must arrive
/// already refreshed by the caller: the agent maintains and refreshes a `System`
/// on its activity tick, so the idea is to reuse it rather than create another.
///
/// Two hard filters beyond [`is_game_like`], learned from real junk observed in
/// production (kernel threads `cpuhp/0`, `nv_open_q`, `ib_srv_wkr-2`, and
/// `tokio-runtime-w` threads, all attributed as "game"):
/// - THREADS are discarded, kernel and userland alike: a game is a PROCESS, not
///   somebody else's thread, and `thread_kind().is_some()` gives them away;
/// - an EXECUTABLE on disk is required: a game always has a binary, and kernel
///   threads do not (`exe()` is `None`). This is load-bearing, because correlation
///   feeds playtime, and attributing a save to a kernel worker, which lives 24/7,
///   would accumulate hours forever.
pub fn sample_game_processes(sys: &System) -> Vec<GameProcess> {
    let boot = System::boot_time();
    let mut scored: Vec<(f32, GameProcess)> = Vec::new();
    for (pid, proc) in sys.processes() {
        if proc.thread_kind().is_some() {
            continue;
        }
        let image = crate::process_image::Image::of(*pid, proc);
        let Some(exe) = image.exe().map(|p| p.to_path_buf()) else {
            continue;
        };
        // The autostart veto: a resident born alongside the system is not the
        // source of a save correlation. `start_time` and `boot_time` are in epoch
        // seconds, so the subtraction is its age after boot.
        if proc.start_time().saturating_sub(boot) < BOOT_AUTOSTART_GRACE_SECS {
            continue;
        }
        // The sleeping-resident veto: whatever wrote the folder was executing, so
        // it shows CPU over the sampling interval. A process at about 0% wrote
        // nothing, and attributing the save to it is the poison.
        if proc.cpu_usage() < CORRELATION_SOURCE_MIN_CPU_PCT {
            continue;
        }
        let name = image.name().to_string();
        if is_game_like_live(sys, *pid, proc, &name, Some(&exe)) {
            scored.push((
                proc.cpu_usage(),
                GameProcess {
                    name,
                    exe: Some(exe),
                },
            ));
        }
    }
    // Ordered by descending CPU: the real game burns CPU while the background
    // helpers (overlays, brokers, Steam Cloud) sit near zero. `record()` attributes
    // by `.first()`, so this ordering points the correlation at the game rather
    // than at whichever process the map happened to yield. Ties keep a stable
    // order.
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().map(|(_, p)| p).collect()
}

/// A write observed on a directory, attributed to a game process.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteObservation {
    pub dir: PathBuf,
    pub process_name: String,
    pub exe: Option<PathBuf>,
    pub observed_at_ms: u64,
    /// How many times it has been re-observed; more hits mean more confidence.
    pub hits: u32,
    /// A candidate process other than the attributed one, and its run of
    /// consecutive ticks as primary. Stops a single tick stealing the attribution;
    /// it only wins after `ATTRIBUTION_SWITCH_STREAK`. `default` for reading older
    /// stores.
    #[serde(default)]
    challenger: Option<GameProcess>,
    #[serde(default)]
    challenger_streak: u32,
    /// Accumulated phantom sessions: the attributed process "started" and
    /// "stopped" without the folder receiving a single write. At
    /// [`PHANTOM_SESSION_STRIKES`] the observation is dropped, since the
    /// attribution is poisoned. Any real write ([`CorrelationStore::record`])
    /// resets the counter. `default` for reading older stores.
    #[serde(default)]
    phantom_strikes: u32,
}

/// What a writer is assumed to have been doing when it was seen: busy. The store
/// keeps no load figures, and an observation is only made while the process writes a
/// save. With them at zero the model reads an idle process, and turns down real
/// games that way (`DDLC.sh` at 0.019, 0.989 busy).
const SEEN_WRITING_CPU: f32 = 25.0;
const SEEN_WRITING_MEM: u64 = 512 << 20;

/// The process model turns a stored writer down. Not when its name is in the folder
/// it wrote: a game's own executable beside its own saves is the one case the model
/// gets wrong on names and paths alone (`REPO.exe` run from a downloads folder reads
/// 0.043, next to `semiwork/REPO/saves`).
fn disowned(name: &str, exe: &Path, dir: &Path) -> bool {
    use crate::ai::process::{decide, LiveProcess, Verdict};
    let verdict = decide(&LiveProcess {
        name,
        exe,
        parent_name: None,
        cpu_pct: SEEN_WRITING_CPU,
        mem_bytes: SEEN_WRITING_MEM,
        age_after_boot_secs: None,
    })
    .map(|d| d.verdict);
    verdict == Some(Verdict::NonGame) && !named_in(name, dir)
}

/// A word of the executable's name (three letters or more, not a number) among the
/// last folders of `dir`.
fn named_in(name: &str, dir: &Path) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
            .map(str::to_lowercase)
            .collect()
    };
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mine = words(&stem);
    dir.components()
        .rev()
        .take(5)
        .flat_map(|c| words(&c.as_os_str().to_string_lossy()))
        .any(|w| mine.contains(&w))
}

/// The persisted correlations, keyed by the folder observed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorrelationStore {
    #[serde(default)]
    observations: HashMap<PathBuf, WriteObservation>,
    /// Executables of catalogue games seen running while nothing tracked
    /// accounted for them, with when (ms). Detection reads the install folder off
    /// them: a game copied into `C:\Games` has no launcher record, and without
    /// its folder the saves it keeps inside it are never found.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    launched: HashMap<PathBuf, u64>,
    /// The process model the writers were last asked about (see [`model_key`]).
    #[serde(skip)]
    reviewed_with: Option<(u32, bool)>,
    /// The same, for [`CorrelationStore::review_writers`].
    #[serde(skip)]
    writers_reviewed_with: Option<(u32, bool)>,
    /// Writers dropped since the store was last handed back for writing.
    #[serde(skip)]
    pruned_unsaved: bool,
}

/// Which process model answers now: its build, and whether it is on.
fn model_key() -> (u32, bool) {
    (
        crate::ai::process::active_build_id(),
        crate::ai::process::is_enabled(),
    )
}

/// Plenty for every game a person runs; the oldest goes first, and running it
/// again notes it again.
const MAX_LAUNCHED: usize = 200;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl CorrelationStore {
    /// Default path on disk, next to `state.json`.
    pub fn default_path() -> Result<PathBuf> {
        Ok(crate::config::CliConfig::state_dir()?.join("correlation.json"))
    }

    /// Loads the store; a missing or corrupt file produces an empty one (the
    /// observations can be collected again, they are not critical).
    pub fn load(path: &Path) -> Self {
        let mut store: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        store.prune_invalid();
        store
    }

    /// Drops observations that no longer pass `is_game_like`'s CURRENT rules, that
    /// have no exe on disk, or whose process the process model now turns down. It
    /// cleans a store poisoned by earlier versions with looser filters: background
    /// utilities (`ctfmon`, `RTSS`, `taskhostw`, `RadeonSoftware`) and kernel
    /// threads with no exe (`System`) that slipped through as "game" and fired "it
    /// started", and, before the model, whatever the lists let by (a laptop kept an
    /// AI coding tool as the writer of its Factorio saves, 561 hits, and 22 builds of
    /// another as writers of temp folders). Self-healing: as soon as a real session
    /// rewrites the folder, the right correlation is learned again.
    fn prune_invalid(&mut self) -> usize {
        self.reviewed_with = Some(model_key());
        let before = self.observations.len();
        self.observations.retain(|dir, o| {
            o.exe.as_deref().is_some_and(|exe| {
                is_game_like(&o.process_name, Some(exe)) && !disowned(&o.process_name, exe, dir)
            })
        });
        let dropped = before - self.observations.len();
        if dropped > 0 {
            tracing::info!(dropped, "correlation: dropped writers that are not games");
            self.pruned_unsaved = true;
        }
        dropped
    }

    /// Asks again about every writer when the process model is not the one asked
    /// last: one the update channel installed, or the model switched on. The store
    /// only holds what detection learned on its own; the processes a person picked
    /// live in the save's row and never pass through here. `true` when writers went
    /// that are still on disk, the load's own pruning included, so the caller writes
    /// the store back: pruned only in memory, the file kept them and every load
    /// dropped them again.
    pub fn review_if_new_model(&mut self) -> bool {
        if self.reviewed_with != Some(model_key()) {
            self.prune_invalid();
        }
        std::mem::take(&mut self.pruned_unsaved)
    }

    /// Asks whether each stored program is the one that writes its folder, and drops the
    /// ones that clearly aren't: what a Windows had learned by 23-12-2026 held Rust as
    /// the writer of Fallout 4 and Factorio as that of three other games. Doubt keeps
    /// what is there. `save_name` names the game a folder is tracked as.
    ///
    /// Waits for the catalogue: without it, a game that saves under a codename reads
    /// as a stranger to its own folder. `true` when something went.
    pub fn review_writers(&mut self, save_name: impl Fn(&Path) -> Option<String>) -> bool {
        use crate::ai::writer::{judge, Fit};
        if self.writers_reviewed_with == Some(model_key()) || !hoard_manifest::ludusavi::is_loaded()
        {
            return false;
        }
        self.writers_reviewed_with = Some(model_key());
        let before = self.observations.len();
        self.observations.retain(|dir, o| {
            let name = save_name(dir).unwrap_or_default();
            let foreign = o
                .exe
                .as_deref()
                .and_then(|exe| judge(exe, dir, &name))
                .is_some_and(|v| v.fit == Fit::Foreign);
            if foreign {
                tracing::info!(
                    process = %o.process_name,
                    dir = %dir.display(),
                    hits = o.hits,
                    "correlation: dropped a writer that belongs to another game"
                );
            }
            !foreign
        });
        self.observations.len() < before
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).context("serializing correlation store")?;
        crate::atomic_write::write_atomic(path, text.as_bytes())
            .with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    /// Notes that `exe` ran. `true` when it was new, so the caller only rewrites
    /// the file for news.
    pub fn record_launch(&mut self, exe: &Path) -> bool {
        let fresh = self.launched.insert(exe.to_path_buf(), now_ms()).is_none();
        if self.launched.len() > MAX_LAUNCHED {
            if let Some(oldest) = self
                .launched
                .iter()
                .min_by_key(|(_, at)| **at)
                .map(|(p, _)| p.clone())
            {
                self.launched.remove(&oldest);
            }
        }
        fresh
    }

    pub fn launched_exes(&self) -> impl Iterator<Item = &Path> {
        self.launched.keys().map(PathBuf::as_path)
    }

    /// Records a write on `dir` that happened while `processes` were alive. With
    /// no game process there is no correlation and nothing is stored. With several
    /// games alive it is attributed to the first (fine-grained attribution is
    /// best-effort; for the "this is a save" signal it is enough that ANY game was
    /// alive).
    ///
    /// The attribution is NOT last-writer-wins: once settled, a different process
    /// only replaces it after being primary for `ATTRIBUTION_SWITCH_STREAK`
    /// consecutive ticks. That way an isolated hit from a resident (a chat client
    /// while something rewrites the save) does not clobber the game's real exe.
    pub fn record(&mut self, dir: &Path, processes: &[GameProcess]) {
        let Some(primary) = processes.first() else {
            return;
        };
        let entry = self
            .observations
            .entry(dir.to_path_buf())
            .or_insert_with(|| WriteObservation {
                dir: dir.to_path_buf(),
                process_name: primary.name.clone(),
                exe: primary.exe.clone(),
                observed_at_ms: 0,
                hits: 0,
                challenger: None,
                challenger_streak: 0,
                phantom_strikes: 0,
            });
        entry.observed_at_ms = now_ms();
        entry.hits = entry.hits.saturating_add(1);
        // A real write absolves: the folder is alive and the attribution is being
        // re-earned right now.
        entry.phantom_strikes = 0;

        if primary.name == entry.process_name {
            // Confirms the standing attribution; refreshes the exe and drops the challenger.
            entry.exe = primary.exe.clone();
            entry.challenger = None;
            entry.challenger_streak = 0;
            return;
        }
        // Proceso distinto: acumula racha en vez de machacar.
        if entry
            .challenger
            .as_ref()
            .is_some_and(|c| c.name == primary.name)
        {
            entry.challenger_streak = entry.challenger_streak.saturating_add(1);
        } else {
            entry.challenger = Some(primary.clone());
            entry.challenger_streak = 1;
        }
        if entry.challenger_streak >= ATTRIBUTION_SWITCH_STREAK {
            entry.process_name = primary.name.clone();
            entry.exe = primary.exe.clone();
            entry.challenger = None;
            entry.challenger_streak = 0;
        }
    }

    /// Returns the observation that corroborates `dir`: an exact match, or any
    /// observed dir that is `dir` or an ancestor of it (the watcher is recursive,
    /// so the write can be recorded on a parent).
    pub fn signal_for(&self, dir: &Path) -> Option<&WriteObservation> {
        self.observed_key(dir)
            .and_then(|k| self.observations.get(&k))
    }

    /// Whether a game was seen writing `path` itself, whatever is known of the
    /// folders above it.
    pub fn saw_writes_at(&self, path: &Path) -> bool {
        self.observations.contains_key(path)
    }

    /// The store's real key that corroborates `dir` (the same ancestor resolution
    /// as [`signal_for`], but returning the key so it can be mutated).
    fn observed_key(&self, dir: &Path) -> Option<PathBuf> {
        let mut cur = Some(dir);
        while let Some(d) = cur {
            if self.observations.contains_key(d) {
                return Some(d.to_path_buf());
            }
            cur = d.parent();
        }
        None
    }

    /// Records a phantom session against the observation corroborating `dir`: its
    /// attributed process was born and died without a single write to the folder.
    /// A real game writes while being played, so only a poisoned attribution (an
    /// hourly task, a resident) accumulates strikes; at
    /// [`PHANTOM_SESSION_STRIKES`] the observation is dropped and the weak signal
    /// dies with it, to be re-learned on its own in the next real session. Returns
    /// `Some(true)` when the observation fell, `Some(false)` when it took a strike
    /// and survived, `None` when `dir` had no observation.
    pub fn strike_phantom(&mut self, dir: &Path) -> Option<bool> {
        let key = self.observed_key(dir)?;
        let obs = self.observations.get_mut(&key)?;
        obs.phantom_strikes = obs.phantom_strikes.saturating_add(1);
        if obs.phantom_strikes >= PHANTOM_SESSION_STRIKES {
            self.observations.remove(&key);
            return Some(true);
        }
        Some(false)
    }

    /// Clears the strikes on the observation corroborating `dir`: the session that
    /// just closed DID write the folder, so the attribution is legitimate.
    pub fn absolve(&mut self, dir: &Path) {
        if let Some(key) = self.observed_key(dir) {
            if let Some(obs) = self.observations.get_mut(&key) {
                obs.phantom_strikes = 0;
            }
        }
    }

    /// The process name attributed to `dir`, without the `.exe` extension. Useful
    /// for phase 4's attribution (naming the save in the library).
    pub fn attributed_name(&self, dir: &Path) -> Option<String> {
        self.signal_for(dir).map(|o| {
            o.process_name
                .strip_suffix(".exe")
                .unwrap_or(&o.process_name)
                .to_string()
        })
    }

    /// Iterates the raw observations (dir to observation). The detection
    /// diagnostics trace uses it to show which watched dirs the store attributes
    /// to a slug, which is phase 4's signal.
    pub fn iter(&self) -> impl Iterator<Item = (&PathBuf, &WriteObservation)> {
        self.observations.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.observations.is_empty()
    }

    pub fn len(&self) -> usize {
        self.observations.len()
    }
}

/// Static scoring ([`crate::scoring::score_dir`]) plus the correlation bonus when
/// the store corroborates the dir. It keeps `scoring.rs` free of runtime
/// dependencies; the bonus is added here.
pub fn score_with_correlation(
    path: &Path,
    name: &str,
    store: &CorrelationStore,
) -> crate::scoring::ScoreBreakdown {
    let mut b = crate::scoring::score_dir(path, name);
    if !b.screenshots_only {
        if let Some(obs) = store.signal_for(path) {
            b.score = (b.score + CORRELATION_BONUS).clamp(0.0, 1.0);
            b.reasons
                .push(format!("process correlation ({})", obs.process_name));
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_tools_from_the_oct_2026_log_are_not_games() {
        for name in [
            "comet.exe",
            "AMDRSServ.exe",
            "cncmd.exe",
            "MSIAfterburner.exe",
            "NX Optimizer.exe",
        ] {
            assert!(!is_game_like(name, None), "{name} passed for a game");
        }
        // Exact match only: a game with the word in its executable still counts.
        assert!(is_game_like("CometStriker.exe", None));
    }

    #[test]
    fn is_game_like_rejects_system_and_launchers() {
        assert!(!is_game_like("svchost.exe", None));
        assert!(!is_game_like("steamwebhelper", None));
        assert!(!is_game_like("steam", None));
        assert!(!is_game_like("rustc", None));
        assert!(!is_game_like("cc1plus", None));
        assert!(!is_game_like(
            "steam",
            Some(Path::new("/home/deck/.local/share/Steam/ubuntu12_32/steam"))
        ));
        assert!(is_game_like("SteamWorld Dig 2.exe", None));
        assert!(!is_game_like("hoard-agent", None));
        assert!(!is_game_like("chrome", None));
        assert!(!is_game_like("", None));
        // Un juego cualquiera pasa.
        assert!(is_game_like("eldenring.exe", None));
        assert!(is_game_like("Hades.exe", None));
    }

    #[test]
    fn is_game_like_rejects_background_overlays_and_tools() {
        // Background utilities seen correlating wrongly with save folders (the
        // real poisoned-store case).
        for n in [
            "ctfmon.exe",
            "taskhostw.exe",
            "RTSS.exe",
            "EncoderServer.exe",
            "RadeonSoftware.exe",
            "windhawk.exe",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered out");
        }
    }

    #[test]
    fn load_prunes_poisoned_observations() {
        // A store with the bug's real entries: background utils and no exe.
        let json = r#"{"observations":{
            "/saves/ark":{"dir":"/saves/ark","process_name":"RTSS.exe","exe":"C:/RivaTuner/RTSS.exe","observed_at_ms":1,"hits":9},
            "/saves/repo":{"dir":"/saves/repo","process_name":"ctfmon.exe","exe":"C:/Windows/System32/ctfmon.exe","observed_at_ms":1,"hits":9},
            "/saves/ksp":{"dir":"/saves/ksp","process_name":"windhawk.exe","exe":null,"observed_at_ms":1,"hits":9},
            "/saves/eu5":{"dir":"/saves/eu5","process_name":"System","exe":null,"observed_at_ms":1,"hits":9},
            "/saves/real":{"dir":"/saves/real","process_name":"eldenring.exe","exe":"D:/Games/eldenring.exe","observed_at_ms":1,"hits":9}
        }}"#;
        let tmp = std::env::temp_dir().join(format!("hoard-corr-prune-{}.json", now_ms()));
        std::fs::write(&tmp, json).unwrap();
        let store = CorrelationStore::load(&tmp);
        let _ = std::fs::remove_file(&tmp);
        // Only the real game survives.
        assert_eq!(store.len(), 1);
        assert!(store.signal_for(Path::new("/saves/real")).is_some());
        assert!(store.signal_for(Path::new("/saves/ark")).is_none());
        assert!(store.signal_for(Path::new("/saves/repo")).is_none());
        assert!(store.signal_for(Path::new("/saves/ksp")).is_none());
    }

    #[test]
    fn is_game_like_rejects_wine_proton_infrastructure() {
        // The Linux wrappers live alongside the game without BEING it; without
        // filtering them, `.first()` attributed the save to a wrapper.
        for n in [
            "wineserver",
            "wine64-preloader",
            "winedevice.exe",
            "proton",
            "reaper",
            "pv-bwrap",
            "pressure-vessel-wrap",
            "steam-runtime-launcher-service",
            "gameoverlayui",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered out");
        }
        // The game's real executable (the same name sysinfo would see under
        // Proton) still passes.
        assert!(is_game_like("eu5.exe", None));
        // What `process_image` finds mapped: Wine's own programs come from the
        // Wine build, wherever it is installed, and the game from its folder.
        for exe in [
            "/home/u/.steam/steam/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-windows/services.exe",
            "/usr/lib/x86_64-linux-gnu/wine/x86_64-windows/explorer.exe",
            "/home/u/.local/share/lutris/runners/wine/wine-ge-8-26-x86_64/lib/wine/x86_64-windows/plugplay.exe",
            "/home/u/.local/share/lutris/runners/wine/lutris-7.2-x86_64/lib64/wine/svchost.exe.so",
            "/home/u/.config/heroic/tools/wine/Wine-GE-Proton8-26/lib/wine/i386-windows/rpcss.exe",
            "/opt/wine-staging/lib64/wine/x86_64-windows/tabtip.exe",
        ] {
            let p = Path::new(exe);
            let name = p.file_name().unwrap().to_str().unwrap();
            assert!(!is_game_like(name, Some(p)), "{exe}");
        }
        // A game in a folder that only mentions Wine is still a game.
        let p = Path::new("/home/u/Games/wine/Seven Windows/seven.exe");
        assert!(is_game_like("seven.exe", Some(p)));
        // A program installed into the prefix's System32 is the system's too.
        let pfx = "/home/u/.local/share/Steam/steamapps/compatdata/1/pfx/drive_c";
        for exe in [
            "windows/system32/tabtip.exe",
            "windows/syswow64/rundll32.exe",
        ] {
            let p = Path::new(pfx).join(exe);
            let name = p.file_name().unwrap().to_str().unwrap();
            assert!(!is_game_like(name, Some(&p)), "{exe}");
        }
        let game = Path::new(pfx).join("Program Files/Game/Game.exe");
        assert!(is_game_like("game.exe", Some(&game)));
        assert!(is_game_like(
            "game.exe",
            Some(Path::new(
                "/home/u/.local/share/Steam/steamapps/common/Game/Game.exe"
            ))
        ));
    }

    #[test]
    fn the_stems_name_programs_not_words() {
        // The real programs each stem is there for, as Linux names them (cut to
        // 15 bytes where the kernel cuts them).
        for n in [
            "wine",
            "wine-preloader",
            "wine64",
            "winemenubuilder",
            "winecfg.exe",
            "wineboot.exe",
            "winetricks",
            "protontricks",
            "protonup-qt",
            "xwayland",
            "xwaylandvideobridge",
            "gdm-wayland-ses",
            "steam helper (gpu)",
            "steamservice.exe",
            "hoard",
            "hoardd",
            "hoard-desktop",
            "hoard-screen.exe",
            "hoard.appimage",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered out");
        }
        // Games that only start like them, from the manifest's launch lists.
        for n in [
            "winexy.exe",
            "winenv.exe",
            "steam marines.exe",
            "steam and metal.exe",
            "waylanders.exe",
            "protongame.exe",
            "hoardingsimulator.exe",
            "hoardsteam.app",
        ] {
            assert!(is_game_like(n, None), "{n} is a game");
        }
    }

    #[test]
    fn a_steam_game_folder_lifts_only_the_exact_names() {
        let lib = Path::new("/home/u/.local/share/Steam/steamapps/common");
        // `chrome.exe` is the game Chrome there, under Proton or on Windows.
        assert!(is_game_like(
            "chrome.exe",
            Some(&lib.join("Chrome/chrome.exe"))
        ));
        assert!(is_game_like(
            "cargo.exe",
            Some(Path::new(
                r"D:\SteamLibrary\steamapps\common\Leviathan The Cargo\cargo.exe"
            ))
        ));
        assert!(is_game_like(
            "electron",
            Some(&lib.join("We Know the Devil/electron"))
        ));
        // The browser and the tool elsewhere are still what they always were.
        assert!(!is_game_like(
            "chrome.exe",
            Some(Path::new(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe"
            ))
        ));
        assert!(!is_game_like(
            "cargo",
            Some(Path::new("/home/u/.cargo/bin/cargo"))
        ));
        // Steam's own tools keep every rule, and so does what ships next to a game
        // that only the substring, prefix or installer rules catch.
        assert!(!is_game_like(
            "proton",
            Some(&lib.join("Proton - Experimental/proton"))
        ));
        assert!(!is_game_like(
            "steam.exe",
            Some(&lib.join("SteamLinuxRuntime_sniper/steam.exe"))
        ));
        assert!(!is_game_like(
            "setup.exe",
            Some(&lib.join("Mafia/setup.exe"))
        ));
        assert!(!is_game_like(
            "crashpad_handler",
            Some(&lib.join("Game/crashpad_handler"))
        ));
        assert!(!is_game_like("chrome.exe", Some(&lib.join("chrome.exe"))));
    }

    #[test]
    fn system_paths_match_whatever_the_case_and_slashes() {
        let mac = Path::new("/System/Library/CoreServices/launchservicesd");
        assert!(!is_game_like("launchservicesd", Some(mac)));
        let win = Path::new(r"C:\Windows\System32\RuntimeBroker.exe");
        assert!(!is_game_like("runtimebroker.exe", Some(win)));
        let wine = Path::new(r"/home/u/pfx/drive_c\windows/system32\tabtip.exe");
        assert!(!is_game_like("tabtip.exe", Some(wine)));
    }

    #[test]
    fn a_save_write_goes_to_the_program_that_fits_the_folder_or_to_nobody() {
        let _switches = crate::ai::channel::switches_lock();
        crate::ai::process::set_enabled(true);
        let p = |exe: &str| GameProcess {
            name: exe.rsplit('\\').next().unwrap().into(),
            exe: Some(PathBuf::from(exe)),
        };
        let factorio = p(r"C:\Games\Factorio\bin\x64\factorio.exe");
        let rust = p(r"C:\Program Files (x86)\Steam\steamapps\common\Rust\RustClient.exe");
        let elden = p(r"C:\Games\ELDEN RING\Game\eldenring.exe");
        let saves = Path::new(r"C:\Users\u\AppData\Roaming\Factorio\saves");
        let fallout = Path::new(r"C:\Users\u\Documents\My Games\Fallout4\Saves");

        // The one that fits, whatever burned more CPU that second.
        assert_eq!(
            writer_for(vec![elden.clone(), factorio.clone()], saves, "Factorio"),
            vec![factorio.clone()]
        );
        assert_eq!(
            writer_for(vec![factorio.clone()], saves, ""),
            vec![factorio.clone()]
        );
        // The only game open is still nobody when the folder isn't its own.
        assert!(writer_for(vec![rust.clone()], fallout, "Fallout 4").is_empty());
        assert!(writer_for(vec![rust.clone()], fallout, "").is_empty());
        assert!(writer_for(vec![rust.clone(), elden.clone()], saves, "Factorio").is_empty());
        // A folder under a codename, tracked by the game's name.
        let trek = p(r"C:\Games\Trek to Yomi\TrekToYomi.exe");
        let ronin = Path::new(r"C:\Users\u\AppData\Local\Ronin\Saved\SaveGames");
        assert_eq!(
            writer_for(vec![trek.clone()], ronin, "Trek to Yomi"),
            vec![trek]
        );

        // With the model off nothing changes.
        crate::ai::process::set_enabled(false);
        let both = vec![rust, elden];
        assert_eq!(writer_for(both.clone(), saves, "Factorio"), both);
        crate::ai::process::set_enabled(true);
    }

    #[test]
    fn the_review_drops_the_writers_of_other_games_once() {
        let _switches = crate::ai::channel::switches_lock();
        crate::ai::process::set_enabled(true);
        hoard_manifest::ludusavi::catalog();
        let mut store = CorrelationStore::default();
        let learn = |store: &mut CorrelationStore, exe: &str, dir: &str| {
            let name = exe.rsplit('\\').next().unwrap().to_string();
            store.record(
                Path::new(dir),
                &[GameProcess {
                    name,
                    exe: Some(PathBuf::from(exe)),
                }],
            );
        };
        let factorio = r"C:\Games\Factorio\bin\x64\factorio.exe";
        let fallout = r"C:\Users\u\Documents\My Games\Fallout4\Saves";
        let ronin = r"C:\Users\u\AppData\Local\Ronin\Saved\SaveGames";
        learn(&mut store, r"C:\Games\Rust\RustClient.exe", fallout);
        learn(
            &mut store,
            factorio,
            r"C:\Users\u\Documents\My Games\Offworld\Saves",
        );
        learn(
            &mut store,
            factorio,
            r"C:\Users\u\AppData\Roaming\Factorio\saves",
        );
        learn(&mut store, r"C:\Games\Trek to Yomi\TrekToYomi.exe", ronin);

        assert!(store.review_writers(|_| None));
        assert_eq!(store.len(), 2);
        assert!(store.signal_for(Path::new(fallout)).is_none());
        assert!(store.signal_for(Path::new(ronin)).is_some());
        assert!(!store.review_writers(|_| None), "asked once per model");
    }

    #[test]
    fn steam_s_own_programs_are_never_games() {
        // Seen as games with Steam open and Doki Doki running under Proton
        // Experimental, 01-12-2026.
        let root = Path::new("/home/u/.steam/debian-installation");
        let tools = root.join("steamrt64/pv-runtime/steam-runtime-steamrt/pressure-vessel/libexec/steam-runtime-tools-0");
        for n in [
            "srt-logger",
            "srt-client-container",
            "x86_64-linux-gnu-srt-launcher-service",
        ] {
            assert!(!is_game_like(n, Some(&tools.join(n))), "{n}");
            assert!(!is_game_like(n, None), "{n} by name");
        }
        let xalia = root.join("steamapps/common/Proton - Experimental/files/share/xalia/xalia.exe");
        assert!(!is_game_like("xalia.exe", Some(&xalia)));
        for p in [
            "steamapps/common/Proton 9.0 (Beta)/files/bin/thing",
            "steamapps/common/SteamLinuxRuntime_4/pressure-vessel/bin/thing",
            "steamapps/common/SteamVR/bin/linux64/vrmonitor",
            "ubuntu12_32/steam-launch-wrapper",
        ] {
            assert!(!is_game_like("thing", Some(&root.join(p))), "{p}");
        }
        let custom =
            Path::new("/home/u/.steam/root/compatibilitytools.d/GE-Proton9-20/files/xalia.exe");
        assert!(!is_game_like("xalia.exe", Some(custom)));
        // The game, and a game whose folder only starts like Proton's.
        let ddlc =
            root.join("steamapps/common/Doki Doki Literature Club/lib/windows-i686/DDLC.exe");
        assert!(is_game_like("DDLC.exe", Some(&ddlc)));
        let protonwar = root.join("steamapps/common/Protonwar/protongame.exe");
        assert!(is_game_like("protongame.exe", Some(&protonwar)));
    }

    #[test]
    fn is_game_like_rejects_by_exe_path_and_basename() {
        // A generic Brave thread: the name does not give it away, the exe does.
        assert!(!is_game_like(
            "ThreadPoolForeg",
            Some(Path::new("/opt/brave.com/brave/brave"))
        ));
        // Runtime de Electron / apps en /usr.
        assert!(!is_game_like(
            "electro:disk$0",
            Some(Path::new(
                "/usr/lib/claude-desktop/node_modules/electron/dist/electron"
            ))
        ));
        assert!(!is_game_like(
            "gmain",
            Some(Path::new("/usr/libexec/gsd-sound"))
        ));
        // Un juego de Wine en el home pasa.
        assert!(is_game_like(
            "factorio.exe",
            Some(Path::new(
                "/home/u/.wine64/drive_c/Factorio/bin/factorio.exe"
            ))
        ));
    }

    #[test]
    fn is_game_like_rejects_windows_system_and_overlays() {
        // Windows background processes that poisoned real correlation:
        // ssh.exe / RuntimeBroker.exe under C:\Windows\ (a system path)...
        assert!(!is_game_like(
            "ssh.exe",
            Some(Path::new("C:\\Windows\\System32\\OpenSSH\\ssh.exe"))
        ));
        assert!(!is_game_like(
            "RuntimeBroker.exe",
            Some(Path::new("C:\\Windows\\System32\\RuntimeBroker.exe"))
        ));
        // ...and an NVIDIA overlay in Program Files (the path misses it, the name
        // does not).
        assert!(!is_game_like(
            "NVIDIA Overlay.exe",
            Some(Path::new(
                "C:\\Program Files\\NVIDIA Corporation\\NVIDIA app\\NVIDIA Overlay.exe"
            ))
        ));
        // A drive other than C: also counts as system.
        assert!(!is_game_like(
            "conhost.exe",
            Some(Path::new("D:\\Windows\\System32\\conhost.exe"))
        ));
        // eu5.exe instalado en la biblioteca de Steam pasa el filtro.
        assert!(is_game_like(
            "eu5.exe",
            Some(Path::new(
                "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Europa Universalis V\\eu5.exe"
            ))
        ));
    }

    #[test]
    fn is_game_like_rejects_onedrive_xbox_gamingservices_opencode() {
        // OneDrive sync daemon, Xbox infrastructure, GamingServices, opencode.
        for n in [
            "OneDrive.exe",
            "xbox.exe",
            "GamingServices.exe",
            "opencode",
            "opencode.exe",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered");
        }
        // Real games still pass.
        assert!(is_game_like("eldenring.exe", None));
        assert!(is_game_like("Hades.exe", None));
    }

    #[test]
    fn is_game_like_rejects_desktop_ai_and_sync_apps() {
        // The real case (jul-2026 report): the app lives in
        // `%LOCALAPPDATA%\Programs\...`, so no PATH rule reached it and its
        // process name is not "electron". It passed the filter and inherited
        // another game's folder.
        for n in [
            "ChatGPT.exe",
            "chatgpt",
            "Cursor.exe",
            "zed",
            "ollama.exe",
            "obs64.exe",
            "Streamlabs OBS.exe",
            "Dropbox.exe",
            "syncthing",
            "nextcloud.exe",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered");
        }
        // The EXACT matches must not eat a game that contains them.
        assert!(is_game_like("Precursor.exe", None));
        assert!(is_game_like("Fuzed.exe", None));
    }

    #[test]
    fn is_game_like_rejects_multiword_installers() {
        // The real case: an installer the EXACT "setup" veto did not catch, which
        // poisoned one game's folder and renamed it.
        for n in [
            "Codex Windows Sandbox Setup.exe",
            "Codex Windows Sandbox Setup",
            "Elden Ring Installer.exe",
            "vcredist_x64 setup",
            "unins000.exe",
            "MyGame-Uninstall.exe",
        ] {
            assert!(
                !is_game_like(n, None),
                "{n} should be filtered as installer"
            );
        }
        // False positives it must NOT bring down: a game that mentions the word in
        // the middle, rather than as the last token, still passes.
        assert!(is_game_like("Setup Simulator.exe", None));
        assert!(is_game_like("Installer Tycoon.exe", None));
    }

    #[test]
    fn is_game_like_rejects_code_by_exact_basename_not_substring() {
        // "code" as a substring would clobber codename.exe, decode.exe, etc.
        // The exact match catches VSCode without false positives.
        assert!(!is_game_like("code", None));
        assert!(!is_game_like("Code.exe", None));
        assert!(!is_game_like("code.exe", None));
        // Substring matches that look like "code" but aren't exact still pass.
        assert!(is_game_like("codename.exe", None));
        assert!(is_game_like("decode.exe", None));
        // By the exe's basename too, which is the case the basename exists to
        // cover: a generic thread name (which gives nothing away) plus an exe
        // OUTSIDE a system path (VSCode installed in the home, which
        // `SYSTEM_EXE_PREFIXES` does not reach). Mind how these pins are written:
        // with `/usr/...` the path rule decides and with `C:\...` the name does,
        // and neither reaches the basename, so both would pass with the basename
        // block deleted.
        assert!(!is_game_like(
            "ThreadPoolForeg",
            Some(Path::new("/home/u/.local/share/apps/vscode/code"))
        ));
        // A game whose basename is NOT "code" still passes from the same path.
        assert!(is_game_like(
            "ThreadPoolForeg",
            Some(Path::new(
                "/home/u/.local/share/apps/eldenring/eldenring.exe"
            ))
        ));
    }

    #[test]
    fn is_game_like_rejects_ubisoft_client() {
        // The client Ubisoft-on-Steam games launch inside the prefix: it rewrites
        // the save folder with its own cloud sync and outlives the game (the PoP
        // 2008 incident, jul-2026).
        assert!(!is_game_like("upc.exe", None));
        assert!(!is_game_like("UPC.exe", None));
        assert!(!is_game_like("upc", None));
        assert!(!is_game_like("UbisoftGameLauncher.exe", None));
        assert!(!is_game_like("UbisoftGameLauncher64.exe", None));
        // By the exe's basename too (the name can be a generic thread's). The path
        // is as the agent sees it in the Deck's Proton prefix: the basename is only
        // extracted with the native separator, so a Windows "Z:\..." path would
        // not work as a pin here.
        let prefix = "/home/deck/.steam/steam/steamapps/compatdata/19900/pfx/drive_c\
            /Program Files (x86)/Ubisoft/Ubisoft Game Launcher";
        assert!(!is_game_like(
            "ThreadPoolForeg",
            Some(&Path::new(prefix).join("upc.exe"))
        ));
        assert!(!is_game_like(
            "ThreadPoolForeg",
            Some(&Path::new(prefix).join("UbisoftGameLauncher64.exe"))
        ));
        // "upc" is in the EXACT list for precisely this reason: as a substring it
        // would eat legitimate exes.
        assert!(is_game_like("upcoming.exe", None));
    }

    #[test]
    fn record_and_signal_with_ancestor_match() {
        let mut store = CorrelationStore::default();
        let save = PathBuf::from("/home/u/.local/share/Game/Saves");
        store.record(
            &save,
            &[GameProcess {
                name: "game.exe".into(),
                exe: None,
            }],
        );
        // Exact match.
        assert!(store.signal_for(&save).is_some());
        // A child of the watched dir corroborates too (the watcher is recursive).
        assert!(store.signal_for(&save.join("slot1")).is_some());
        // An unrelated dir does not.
        assert!(store.signal_for(Path::new("/etc")).is_none());
        assert_eq!(store.attributed_name(&save).as_deref(), Some("game"));
    }

    #[test]
    fn record_attribution_survives_single_intruder_tick() {
        // Settled correlation with the real game.
        let mut store = CorrelationStore::default();
        let dir = PathBuf::from("/home/u/.local/share/Game/Saves");
        let game = GameProcess {
            name: "game.exe".into(),
            exe: Some(PathBuf::from("/games/game.exe")),
        };
        let intruder = GameProcess {
            name: "discord.exe".into(),
            exe: Some(PathBuf::from("/apps/discord.exe")),
        };
        for _ in 0..5 {
            store.record(&dir, std::slice::from_ref(&game));
        }
        assert_eq!(store.attributed_name(&dir).as_deref(), Some("game"));
        // A single tick from an intruder does NOT steal the attribution...
        store.record(&dir, std::slice::from_ref(&intruder));
        assert_eq!(store.attributed_name(&dir).as_deref(), Some("game"));
        // ...and the real game, on reappearing, resets the intruder's run.
        store.record(&dir, std::slice::from_ref(&game));
        store.record(&dir, std::slice::from_ref(&intruder));
        store.record(&dir, std::slice::from_ref(&game));
        assert_eq!(store.attributed_name(&dir).as_deref(), Some("game"));
        // Only after ATTRIBUTION_SWITCH_STREAK ticks in a row does the challenger win.
        for _ in 0..ATTRIBUTION_SWITCH_STREAK {
            store.record(&dir, std::slice::from_ref(&intruder));
        }
        assert_eq!(store.attributed_name(&dir).as_deref(), Some("discord"));
    }

    #[test]
    fn is_game_like_rejects_desktop_tools_and_managers() {
        // Real tools from the jul-2026 log that passed the filter and fired "heavy
        // untracked game-like process", or worse, stayed on as a correlation
        // source.
        for n in [
            "Playnite.DesktopApp.exe",
            "AutoHotkey64.exe",
            "mspaint.exe",
            "Topaz Photo AI.exe",
            "WinRAR.exe",
            "QuickLook.exe",
            "Microsoft.Media.Player.exe",
            "GameBar.exe",
            "GameBarFTServer.exe",
            "sdxhelper.exe",
            "devenv.exe",
            "WINWORD.EXE",
            "CrossDeviceService.exe",
            "LogiPluginService.exe",
            "generate_emu_config.exe",
            "setup.exe",
            "achievements.exe",
        ] {
            assert!(!is_game_like(n, None), "{n} should be filtered out");
        }
        // "setup" and "achievements" go by EXACT match: they eat no legitimate
        // names.
        assert!(is_game_like("setupgame.exe", None));
        assert!(is_game_like("myachievements2.exe", None));
        // Juegos reales siguen pasando.
        assert!(is_game_like("eldenring.exe", None));
        assert!(is_game_like("doomx64.exe", None));
    }

    #[test]
    fn phantom_strikes_drop_poisoned_observation() {
        let mut store = CorrelationStore::default();
        let dir = PathBuf::from("/home/u/AppData/LocalLow/Fumi Games/MOUSE/Save");
        let task = GameProcess {
            name: "hourlytask.exe".into(),
            exe: Some(PathBuf::from("/apps/hourlytask.exe")),
        };
        store.record(&dir, std::slice::from_ref(&task));
        // First phantom session: a strike, but the observation survives.
        assert_eq!(store.strike_phantom(&dir), Some(false));
        assert!(store.signal_for(&dir).is_some());
        // Second in a row: it falls. The weak signal dies with it.
        assert_eq!(store.strike_phantom(&dir), Some(true));
        assert!(store.signal_for(&dir).is_none());
        // With no observation, the strike is a no-op.
        assert_eq!(store.strike_phantom(&dir), None);
    }

    #[test]
    fn real_write_resets_phantom_strikes() {
        let mut store = CorrelationStore::default();
        let dir = PathBuf::from("/home/u/.local/share/EU5/save games");
        let game = GameProcess {
            name: "eu5.exe".into(),
            exe: Some(PathBuf::from("/games/eu5.exe")),
        };
        store.record(&dir, std::slice::from_ref(&game));
        assert_eq!(store.strike_phantom(&dir), Some(false));
        // A real write (record) absolves; the next strike is the first again and
        // the observation survives.
        store.record(&dir, std::slice::from_ref(&game));
        assert_eq!(store.strike_phantom(&dir), Some(false));
        assert!(store.signal_for(&dir).is_some());
        // An explicit `absolve` resets too (a session with had_pending).
        store.absolve(&dir);
        assert_eq!(store.strike_phantom(&dir), Some(false));
        assert!(store.signal_for(&dir).is_some());
        // The strike resolves by ancestor just as `signal_for` does (the watcher
        // is recursive, so the observation can live on a parent).
        assert_eq!(store.strike_phantom(&dir.join("slot1")), Some(true));
        assert!(store.signal_for(&dir).is_none());
    }

    #[test]
    fn no_game_process_records_nothing() {
        let mut store = CorrelationStore::default();
        store.record(Path::new("/x"), &[]);
        assert!(store.is_empty());
    }

    #[test]
    fn correlation_rescues_invisible_folder() {
        // A folder with an opaque name (a GUID) and nothing in it: statically it
        // is INVISIBLE, below SCORE_POSSIBLE, and the walker discards it.
        let tmp = std::env::temp_dir().join("hoard-corr-test-guid-1234");
        let _ = std::fs::create_dir_all(&tmp);
        let static_only = crate::scoring::score_dir(&tmp, "guid-1234");
        assert!(static_only.score < crate::scoring::SCORE_POSSIBLE);

        // Correlation alone (+0.50) lifts it to "possible", so it stops being
        // discarded. To AUTO-confirm (0.60 or more) the ADR also asks for a weak
        // signal, which is deliberate.
        let mut store = CorrelationStore::default();
        store.record(
            &tmp,
            &[GameProcess {
                name: "weirdgame.exe".into(),
                exe: None,
            }],
        );
        let correlated = score_with_correlation(&tmp, "guid-1234", &store);
        assert!(correlated.score >= crate::scoring::SCORE_POSSIBLE);
        assert!(correlated.score < crate::scoring::SCORE_CONFIRMED);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn correlation_plus_content_auto_confirms() {
        // The ADR's golden path: an opaque name plus one recent save plus process
        // correlation gives an auto-confirm with room to spare.
        let tmp = std::env::temp_dir().join(format!("hoard-corr-golden-{}", now_ms()));
        let _ = std::fs::create_dir_all(&tmp);
        std::fs::write(tmp.join("game.sav"), b"binary").unwrap();

        let mut store = CorrelationStore::default();
        store.record(
            &tmp,
            &[GameProcess {
                name: "weirdgame.exe".into(),
                exe: None,
            }],
        );
        let correlated = score_with_correlation(&tmp, "12345", &store);
        assert!(correlated.score >= crate::scoring::SCORE_CONFIRMED);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn store_round_trips_to_disk() {
        let tmp = std::env::temp_dir().join(format!("hoard-corr-{}.json", now_ms()));
        let mut store = CorrelationStore::default();
        store.record(
            Path::new("/games/Hades/Saves"),
            &[GameProcess {
                name: "Hades.exe".into(),
                exe: Some(PathBuf::from("/games/Hades/x64/Hades.exe")),
            }],
        );
        store.save(&tmp).unwrap();
        let loaded = CorrelationStore::load(&tmp);
        assert_eq!(loaded.len(), 1);
        assert!(loaded.signal_for(Path::new("/games/Hades/Saves")).is_some());
        let _ = std::fs::remove_file(&tmp);
    }

    /// The laptop's own store from 17-12-2026: the coding tools go, the games stay,
    /// and so does a game the model misreads but whose folder carries its name.
    #[test]
    fn the_process_model_prunes_writers_that_are_not_games() {
        let _switches = crate::ai::channel::switches_lock();
        crate::ai::process::set_enabled(true);
        let json = r#"{"observations":{
            "/home/u/.wine64/drive_c/users/u/AppData/Roaming/Factorio/saves":{"dir":"/home/u/.wine64/drive_c/users/u/AppData/Roaming/Factorio/saves","process_name":"agy","exe":"/home/u/.local/bin/agy","observed_at_ms":1,"hits":561},
            "/tmp/.tmpVQTRDh":{"dir":"/tmp/.tmpVQTRDh","process_name":"flyctl","exe":"/home/u/.fly/bin/flyctl","observed_at_ms":1,"hits":1},
            "/home/u/pfx/Saved Games/CD Projekt Red/Cyberpunk 2077":{"dir":"/home/u/pfx/Saved Games/CD Projekt Red/Cyberpunk 2077","process_name":"gamescope-wl","exe":"/home/u/gamescope/build/src/gamescope","observed_at_ms":1,"hits":2},
            "/home/u/.wine64/drive_c/Games/Factorio":{"dir":"/home/u/.wine64/drive_c/Games/Factorio","process_name":"factorio.exe","exe":"/home/u/.wine64/drive_c/Games/Factorio/bin/x64/factorio.exe","observed_at_ms":1,"hits":23938},
            "/home/u/pfx/AppData/LocalLow/semiwork/REPO/saves":{"dir":"/home/u/pfx/AppData/LocalLow/semiwork/REPO/saves","process_name":"REPO.exe","exe":"/home/u/Downloads/repo/REPO/REPO.exe","observed_at_ms":1,"hits":1}
        }}"#;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("correlation.json");
        std::fs::write(&path, json).unwrap();
        let store = CorrelationStore::load(&path);
        let mut kept: Vec<&str> = store.iter().map(|(_, o)| o.process_name.as_str()).collect();
        kept.sort_unstable();
        assert_eq!(kept, vec!["REPO.exe", "factorio.exe"]);
    }

    /// Loaded with the model off, the coding tool stays; the model coming on asks
    /// again and it goes, without waiting for the next load. Asked once per model.
    #[test]
    fn a_new_model_asks_again_about_the_writers() {
        let _switches = crate::ai::channel::switches_lock();
        let json = r#"{"observations":{
            "/home/u/.wine64/drive_c/users/u/AppData/Roaming/Factorio/saves":{"dir":"/home/u/.wine64/drive_c/users/u/AppData/Roaming/Factorio/saves","process_name":"agy","exe":"/home/u/.local/bin/agy","observed_at_ms":1,"hits":561},
            "/home/u/.wine64/drive_c/Games/Factorio":{"dir":"/home/u/.wine64/drive_c/Games/Factorio","process_name":"factorio.exe","exe":"/home/u/.wine64/drive_c/Games/Factorio/bin/x64/factorio.exe","observed_at_ms":1,"hits":23938}
        }}"#;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("correlation.json");
        std::fs::write(&path, json).unwrap();

        crate::ai::process::set_enabled(false);
        let mut store = CorrelationStore::load(&path);
        assert_eq!(
            store.len(),
            2,
            "with the model off the lists decide, as in 1.3"
        );
        assert!(!store.review_if_new_model(), "same model, nothing to ask");

        crate::ai::process::set_enabled(true);
        assert!(store.review_if_new_model());
        let kept: Vec<&str> = store.iter().map(|(_, o)| o.process_name.as_str()).collect();
        assert_eq!(kept, vec!["factorio.exe"]);
        assert!(!store.review_if_new_model(), "asked already");
    }

    /// What the load drops reaches the disk at the next review, once.
    #[test]
    fn writers_dropped_on_load_are_handed_back_for_writing() {
        let _switches = crate::ai::channel::switches_lock();
        crate::ai::process::set_enabled(true);
        let json = r#"{"observations":{
            "/tmp/.tmpVQTRDh":{"dir":"/tmp/.tmpVQTRDh","process_name":"flyctl","exe":"/home/u/.fly/bin/flyctl","observed_at_ms":1,"hits":1}
        }}"#;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("correlation.json");
        std::fs::write(&path, json).unwrap();
        let mut store = CorrelationStore::load(&path);
        assert_eq!(store.len(), 0);
        assert!(
            store.review_if_new_model(),
            "dropped on load, not on disk yet"
        );
        assert!(!store.review_if_new_model());
    }

    #[test]
    fn a_name_counts_only_as_a_word_of_the_folder() {
        assert!(named_in(
            "REPO.exe",
            Path::new("/pfx/LocalLow/semiwork/REPO/saves")
        ));
        assert!(!named_in(
            "agy",
            Path::new("/AppData/Roaming/Factorio/saves")
        ));
        // A version number is no name.
        assert!(!named_in("2.1.332", Path::new("/tmp/2.1.332")));
        assert!(!named_in("ab.exe", Path::new("/games/ab/saves")));
    }

    #[test]
    fn a_launch_is_news_once_and_survives_the_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("correlation.json");
        let exe = Path::new("/games/Hades/x64/Hades.exe");
        let mut store = CorrelationStore::default();

        assert!(store.record_launch(exe));
        assert!(!store.record_launch(exe), "seen again is not news");
        store.save(&path).unwrap();

        let loaded = CorrelationStore::load(&path);
        assert_eq!(loaded.launched_exes().collect::<Vec<_>>(), vec![exe]);
    }

    #[test]
    fn a_store_written_before_launches_were_noted_still_loads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("correlation.json");
        std::fs::write(&path, r#"{"observations":{}}"#).unwrap();
        assert_eq!(CorrelationStore::load(&path).launched_exes().count(), 0);
    }

    #[test]
    fn the_oldest_launch_goes_first_past_the_cap() {
        let mut store = CorrelationStore::default();
        for i in 0..MAX_LAUNCHED {
            store
                .launched
                .insert(PathBuf::from(format!("/g/{i}.exe")), i as u64);
        }
        store.record_launch(Path::new("/g/new.exe"));
        assert_eq!(store.launched.len(), MAX_LAUNCHED);
        assert!(!store.launched.contains_key(Path::new("/g/0.exe")));
        assert!(store.launched.contains_key(Path::new("/g/new.exe")));
    }

    #[test]
    fn correlation_does_not_promote_screenshots_only_but_still_helps_json_saves() {
        let shots = tempfile::tempdir().unwrap();
        std::fs::write(shots.path().join("shot01.png"), b"png").unwrap();
        let json_dir = tempfile::tempdir().unwrap();
        std::fs::write(json_dir.path().join("progress.json"), b"{}").unwrap();

        let mut store = CorrelationStore::default();
        let proc = [GameProcess {
            name: "mygame.exe".into(),
            exe: Some(PathBuf::from("/games/mygame.exe")),
        }];
        store.record(shots.path(), &proc);
        store.record(json_dir.path(), &proc);

        let shots_score = score_with_correlation(shots.path(), "Saves", &store);
        assert!(shots_score.screenshots_only);
        assert!(
            shots_score.score < crate::scoring::SCORE_POSSIBLE,
            "screenshots-only folder must stay below candidate floor: {shots_score:?}"
        );

        let json_score = score_with_correlation(json_dir.path(), "Saves", &store);
        assert!(!json_score.screenshots_only);
        assert!(
            json_score.score >= crate::scoring::SCORE_CONFIRMED,
            "json save folder with real process correlation should still confirm: {json_score:?}"
        );
    }
}
