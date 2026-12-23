//! Features of a running process for the game/non-game model, 1:1 with
//! `executables/features.py` in the hoard-ai repository.
//!
//! Only the process name, its executable path, the parent's name, coarse resource
//! counters and the level-1 entries next to the executable are read: never process
//! memory, command lines or environment.

use std::collections::HashMap;
use std::path::Path;

use crate::ai_triage::features::fnv1a_32;

pub const PROC_SCHEMA_VERSION: u32 = 1;
pub const PROC_HASH_BUCKETS: usize = 8192;
pub const TABULAR_FEATURE_COUNT: usize = 32;

pub const OS_WINDOWS: u8 = 1;
pub const OS_LINUX: u8 = 2;
pub const OS_MACOS: u8 = 3;

pub const ZONE_UNKNOWN: u8 = 0;
pub const ZONE_STEAM_GAME: u8 = 1;
pub const ZONE_STEAM_TOOL: u8 = 2;
pub const ZONE_GAME_LIBRARY: u8 = 3;
pub const ZONE_WINE_PREFIX_GAME: u8 = 4;
pub const ZONE_WINE_BUILTIN: u8 = 5;
pub const ZONE_OS_SYSTEM: u8 = 6;
pub const ZONE_USER_APPS: u8 = 7;
pub const ZONE_PROGRAM_FILES: u8 = 8;
pub const ZONE_USER_MEDIA: u8 = 9;

const HELPER_EXACT_TOKENS: &[&str] = &[
    "setup",
    "installer",
    "install",
    "uninstall",
    "uninstaller",
    "updater",
    "update",
    "launcher",
    "prelauncher",
    "bootstrapper",
    "crashhandler",
    "crashreporter",
    "crashreportclient",
    "errorreporter",
    "bugreport",
    "bugsplat",
    "minidump",
    "anticheat",
    "easyanticheat",
    "battleye",
    "beservice",
    "beclient",
    "vgc",
    "helper",
    "webhelper",
    "webview",
    "cefprocess",
    "subprocess",
    "service",
    "daemon",
    "agent",
    "broker",
    "worker",
    "host",
    "watchdog",
    "monitor",
    "tray",
    "overlay",
    "config",
    "configurator",
    "settings",
    "redist",
    "vcredist",
    "dxsetup",
    "prereq",
    "modmanager",
    "optimizer",
];

const HELPER_SUB_TOKENS: &[&str] = &[
    "crashhandler",
    "crashreport",
    "errorreport",
    "errorhandler",
    "bugreport",
    "bugsplat",
    "anticheat",
    "battleye",
    "webhelper",
    "webview",
    "qtwebengine",
    "cefsharp",
    "prelauncher",
    "launcher",
    "bootstrapper",
    "unins0",
    "vcredist",
    "dxsetup",
    "prereq",
    "updater",
    "installer",
    "uninstall",
    "helper",
    "overlay",
    "service",
    "daemon",
    "configtool",
    "modmanager",
];

const GAME_LAUNCHER_PARENTS: &[&str] = &[
    "steam",
    "steam.exe",
    "reaper",
    "proton",
    "wine",
    "wine64",
    "wine-preloader",
    "wine64-preloader",
    "pressure-vessel",
    "pv-bwrap",
    "srt-bwrap",
    "heroic",
    "lutris",
    "bottles",
    "legendary",
    "epicgameslauncher",
    "epicgameslauncher.exe",
    "galaxyclient",
    "galaxyclient.exe",
    "eadesktop",
    "eadesktop.exe",
    "upc",
    "upc.exe",
    "ubisoftgamelauncher",
    "battle.net",
    "battle.net.exe",
    "playnite.desktopapp",
    "playnite.fullscreenapp",
    "gamemoderun",
    "gamescope",
    "mangohud",
    "faugus-launcher",
    "umu-run",
];

const SHELL_OR_DEV_PARENTS: &[&str] = &[
    "systemd",
    "init",
    "launchd",
    "services.exe",
    "svchost.exe",
    "wininit.exe",
    "bash",
    "zsh",
    "fish",
    "sh",
    "dash",
    "tmux",
    "screen",
    "sshd",
    "pwsh",
    "powershell.exe",
    "cmd.exe",
    "wt.exe",
    "conhost.exe",
    "cargo",
    "make",
    "ninja",
    "cmake",
    "node",
    "npm",
    "pnpm",
    "python",
    "python3",
    "code",
    "code.exe",
    "cursor",
    "windsurf",
    "zed",
    "devenv.exe",
    "agy",
    "claude",
    "antigravity",
    "gnome-shell",
    "plasmashell",
    "kwin_wayland",
    "sway",
    "hyprland",
];

const INTERPRETER_BASENAMES: &[&str] = &[
    "java",
    "java.exe",
    "javaw",
    "javaw.exe",
    "python",
    "python.exe",
    "python3",
    "pythonw.exe",
];

const STEAM_TOOL_PREFIXES: &[&str] = &[
    "proton - ",
    "proton hotfix",
    "proton easyanticheat",
    "proton battleye",
    "steamlinuxruntime",
    "steamworks shared",
    "steam controller configs",
    "steamvr",
];

const STEAM_CLIENT_SEGMENTS: &[&str] = &[
    "/steamrt64/",
    "/ubuntu12_32/",
    "/ubuntu12_64/",
    "/compatibilitytools.d/",
];

const UNITY_MARKERS: &[&str] = &[
    "unityplayer.dll",
    "unityplayer.so",
    "gameassembly.dll",
    "gameassembly.so",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "monobleedingedge",
];
const UNREAL_MARKERS: &[&str] = &[
    "engine",
    "ue4prereqsetup_x64.exe",
    "ueprereqsetup_x64.exe",
    "tbbmalloc.dll",
    "apexframework_x64.dll",
    "oo2core_8_win64.dll",
    "oo2core_9_win64.dll",
];
const GAME_SDK_PREFIXES: &[&str] = &[
    "steam_api",
    "libsteam_api",
    "eossdk",
    "galaxy64",
    "galaxy.dll",
    "fmod",
    "libfmod",
    "bink2",
    "binkw",
    "physx",
    "nvngx_dlss",
    "xess",
    "d3dcompiler",
    "xinput",
    "sdl2",
    "libsdl2",
    "sdl3",
    "libsdl3",
    "openal",
    "libopenal",
    "allegro",
    "sfm",
    "renpy",
];
const GAME_ARCHIVE_EXTS: &[&str] = &[
    "pak", "pck", "rpa", "bsa", "ba2", "vpk", "wad", "pk3", "esm", "esp", "assets", "ress",
    "bundle", "forge", "bif", "mpq", "arc", "ucas", "utoc", "cpk", "xp3", "rgss3a", "rgssad",
    "npa", "gpk", "upk", "uasset",
];
const ELECTRON_BROWSER_MARKERS: &[&str] = &[
    "icudtl.dat",
    "v8_context_snapshot.bin",
    "snapshot_blob.bin",
    "chrome_100_percent.pak",
    "chrome_200_percent.pak",
    "resources.pak",
    "libcef.so",
    "libcef.dll",
    "libelectron.so",
    "webview2loader.dll",
    "app.asar",
    "chrome-sandbox",
    "vk_swiftshader_icd.json",
    "libxul.so",
    "xul.dll",
    "omni.ja",
    "libgkcodecs.so",
    "dependentlibs.list",
];
const DEV_TOOLCHAIN_MARKERS: &[&str] = &[
    "node_modules",
    "cargo.toml",
    "package.json",
    "pyproject.toml",
    "site-packages",
    "libllvm",
    "libclang",
    "rustc",
    "cargo",
    "gcc",
    "clang",
    "go.mod",
    "makefile",
    "cmakelists.txt",
    "tsconfig.json",
];
const SAVE_SUBDIR_NAMES: &[&str] = &[
    "save",
    "saves",
    "savegame",
    "savegames",
    "savedata",
    "saved",
    "userdata",
    "profiles",
    "game",
];

const BINARY_DIR_NAMES: &[&str] = &[
    "win64",
    "win32",
    "linux",
    "linux64",
    "x64",
    "x86",
    "bin",
    "binaries",
    "windows-i686",
    "windows-x86_64",
    "py2-windows-i686",
    "py3-windows-x86_64",
    "linux-x86_64",
    "py3-linux-x86_64",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExeDirContext {
    pub has_unity: bool,
    pub has_unreal: bool,
    pub has_game_sdk: bool,
    pub has_game_archives: bool,
    pub has_electron_browser: bool,
    pub has_dev_toolchain: bool,
    pub dll_so_count: u32,
    pub exe_sibling_count: u32,
    pub has_save_subdir: bool,
}

#[derive(Debug, Clone)]
pub struct ProcessInput {
    pub proc_name: String,
    pub exe_path: Option<String>,
    pub parent_name: Option<String>,
    pub os_kind: u8,
    pub cpu_pct: f64,
    pub mem_mb: f64,
    pub age_after_boot_secs: f64,
    pub is_wine_or_proton: bool,
    pub is_thread: bool,
    pub exe_size_bytes: f64,
    pub in_ludusavi_launch: f64,
    pub in_emulator_list: f64,
    pub in_steam_index: f64,
    pub dir_ctx: Option<ExeDirContext>,
}

pub fn host_os_kind() -> u8 {
    if cfg!(windows) {
        OS_WINDOWS
    } else if cfg!(target_os = "macos") {
        OS_MACOS
    } else {
        OS_LINUX
    }
}

// ---- text helpers, as Python's `[^a-z0-9]+` split and code-point slicing

fn split_words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|w| !w.is_empty())
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn prefix_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn char_ngrams(text: &str, prefix: &str, ns: &[usize], out: &mut Vec<String>) {
    let padded: Vec<char> = format!("^{text}$").chars().collect();
    for &n in ns {
        if padded.len() < n {
            continue;
        }
        for i in 0..=padded.len() - n {
            let gram: String = padded[i..i + n].iter().collect();
            out.push(format!("{prefix}{gram}"));
        }
    }
}

fn signed_hash_tokens(tokens: &[String], buckets: usize) -> Vec<(usize, f64)> {
    let mut counts: Vec<(usize, f64)> = Vec::new();
    let mut index: HashMap<usize, usize> = HashMap::new();
    for tok in tokens {
        let h = fnv1a_32(tok.as_bytes());
        let idx = (h as usize) % buckets;
        let sign = if (h >> 31) & 1 == 0 { 1.0 } else { -1.0 };
        match index.get(&idx) {
            Some(&at) => counts[at].1 += sign,
            None => {
                index.insert(idx, counts.len());
                counts.push((idx, sign));
            }
        }
    }
    let norm = counts.iter().map(|(_, v)| v * v).sum::<f64>().sqrt();
    if norm > 0.0 {
        let inv = 1.0 / norm;
        for (_, v) in &mut counts {
            *v *= inv;
        }
    }
    counts
}

fn norm_path(path: &str) -> String {
    path.trim().replace('\\', "/")
}

fn is_steam_tool_folder(folder_low: &str) -> bool {
    if STEAM_TOOL_PREFIXES
        .iter()
        .any(|p| folder_low.starts_with(p))
    {
        return true;
    }
    let chars: Vec<char> = folder_low.chars().collect();
    folder_low.starts_with("proton ") && chars.len() > 7 && chars[7].is_ascii_digit()
}

/// Structural zone of an executable path, and its non-empty segments.
pub fn classify_path_zone(exe_path: Option<&str>) -> (u8, Vec<String>) {
    let Some(exe_path) = exe_path.filter(|p| !p.is_empty()) else {
        return (ZONE_UNKNOWN, Vec::new());
    };
    let norm = norm_path(exe_path);
    let low = norm.to_lowercase();
    let segs: Vec<String> = norm
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let low_segs: Vec<String> = segs.iter().map(|s| s.to_lowercase()).collect();

    if STEAM_CLIENT_SEGMENTS.iter().any(|s| low.contains(s)) {
        return (ZONE_STEAM_TOOL, segs);
    }
    if let Some((_, rest)) = low.split_once("/steamapps/common/") {
        if let Some((folder, _)) = rest.split_once('/') {
            if is_steam_tool_folder(folder) {
                return (ZONE_STEAM_TOOL, segs);
            }
            return (ZONE_STEAM_GAME, segs);
        }
        return (ZONE_STEAM_TOOL, segs);
    }

    if ["/lib/wine/", "/lib32/wine/", "/lib64/wine/"]
        .iter()
        .any(|p| low.contains(p))
    {
        return (ZONE_WINE_BUILTIN, segs);
    }
    if low_segs
        .windows(2)
        .any(|w| w[0] == "wine" && w[1].ends_with("-windows"))
    {
        return (ZONE_WINE_BUILTIN, segs);
    }

    if low.contains(":/windows/") || low.contains("/drive_c/windows/") {
        return (ZONE_OS_SYSTEM, segs);
    }
    if [
        "/usr/", "/lib/", "/lib64/", "/lib32/", "/bin/", "/sbin/", "/run/", "/system/",
    ]
    .iter()
    .any(|p| low.starts_with(p))
    {
        return (ZONE_OS_SYSTEM, segs);
    }

    if low.contains("/drive_c/") || low.contains("/compatdata/") {
        return (ZONE_WINE_PREFIX_GAME, segs);
    }

    if [
        "/epic games/",
        "/gog galaxy/games/",
        "/gog games/",
        "/xboxgames/",
        "/heroic/",
        "/lutris/",
        "/bottles/",
        "/games/",
        "/juegos/",
        "/itch/",
        "/ryujinx/",
        "/emulation/",
        "/roms/",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        return (ZONE_GAME_LIBRARY, segs);
    }

    if [
        "/appdata/local/programs/",
        "/appdata/roaming/",
        "/appdata/local/",
        "/.local/bin/",
        "/.local/share/",
        "/.cache/",
        "/.config/",
        "/.cargo/",
        "/.rustup/",
        "/.nvm/",
        "/.pyenv/",
        "/.bun/",
        "/.nix-profile/",
        "/.vscode",
        "/.antigravity",
        "/.gemini/",
        "/.claude/",
        "/.opencode/",
        "/snap/",
        "/var/lib/flatpak/",
        "/opt/",
        "/node_modules/",
        "/target/release/",
        "/target/debug/",
        "/.venv/",
        "/venv/",
    ]
    .iter()
    .any(|t| low.contains(t))
    {
        return (ZONE_USER_APPS, segs);
    }

    if low.contains("/home/") && low_segs.len() > 3 {
        let hidden = low_segs[2..low_segs.len() - 1].iter().any(|s| {
            s.starts_with('.') && !matches!(s.as_str(), ".steam" | ".wine" | ".playonlinux")
        });
        if hidden {
            return (ZONE_USER_APPS, segs);
        }
    }

    if ["/downloads/", "/desktop/", "/temp/", "/tmp/", "/documents/"]
        .iter()
        .any(|t| low.contains(t))
    {
        return (ZONE_USER_MEDIA, segs);
    }

    if low.contains(":/program files/")
        || low.contains(":/program files (x86)/")
        || low.starts_with("/applications/")
    {
        return (ZONE_PROGRAM_FILES, segs);
    }

    (ZONE_UNKNOWN, segs)
}

pub fn is_interpreter_basename(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    INTERPRETER_BASENAMES.contains(&low.as_str())
        || low.starts_with("python3.")
        || low.starts_with("python2.")
}

fn strip_exe(low: &str) -> &str {
    low.strip_suffix(".exe").unwrap_or(low)
}

pub fn is_installer_basename(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    let stem = strip_exe(&low);
    if stem.starts_with("unins") {
        return true;
    }
    split_words(stem).last().is_some_and(|w| {
        matches!(
            w,
            "setup" | "installer" | "install" | "uninstall" | "uninstaller"
        )
    })
}

pub fn has_helper_token(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    let stem = strip_exe(&low);
    if HELPER_SUB_TOKENS.iter().any(|t| stem.contains(t)) {
        return true;
    }
    let exact = split_words(stem).any(|w| HELPER_EXACT_TOKENS.contains(&w));
    exact
}

fn basename_from_path(path: Option<&str>) -> String {
    match path {
        Some(p) if !p.is_empty() => {
            let norm = norm_path(p);
            norm.rsplit('/').next().unwrap_or("").to_string()
        }
        _ => String::new(),
    }
}

fn stem(name: &str) -> String {
    let low = name.trim().to_lowercase();
    for suf in [
        ".exe",
        ".x86_64",
        ".x86",
        ".bin",
        ".sh",
        ".appimage",
        ".app",
    ] {
        if let Some(s) = low.strip_suffix(suf) {
            return s.to_string();
        }
    }
    low
}

// ---- level-1 executable directory scan

/// Level-1 entries of the executable's folder, plus one or two levels up when the
/// binary sits in an engine's `Binaries/Win64` or `lib/windows-*` folder.
pub fn scan_exe_dir(exe_path: &Path) -> Option<ExeDirContext> {
    let parent = exe_path.parent()?;
    if !parent.is_dir() {
        return None;
    }
    let mut ctx = ExeDirContext::default();
    let mut dirs = vec![parent.to_path_buf()];
    let p_low = parent
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if BINARY_DIR_NAMES.contains(&p_low.as_str()) {
        if let Some(gp) = parent.parent() {
            if gp.is_dir() {
                dirs.push(gp.to_path_buf());
            }
            let gp_low = gp
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if let Some(ggp) = gp.parent() {
                if ggp.is_dir() && matches!(gp_low.as_str(), "binaries" | "lib") {
                    dirs.push(ggp.to_path_buf());
                }
            }
        }
    }

    for (idx, d) in dirs.iter().enumerate() {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        for (count, entry) in rd.flatten().enumerate() {
            if count >= 250 {
                break;
            }
            let name_low = entry.file_name().to_string_lossy().to_lowercase();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if name_low.ends_with("_data")
                    || matches!(name_low.as_str(), "monobleedingedge" | "il2cpp_data")
                {
                    ctx.has_unity = true;
                }
                if matches!(name_low.as_str(), "engine" | "paks") {
                    ctx.has_unreal = true;
                }
                if DEV_TOOLCHAIN_MARKERS.contains(&name_low.as_str()) {
                    ctx.has_dev_toolchain = true;
                }
                if SAVE_SUBDIR_NAMES.contains(&name_low.as_str()) {
                    ctx.has_save_subdir = true;
                }
                if name_low == "resources" && entry.path().join("app.asar").exists() {
                    ctx.has_electron_browser = true;
                }
                continue;
            }
            if UNITY_MARKERS.contains(&name_low.as_str()) {
                ctx.has_unity = true;
            }
            if UNREAL_MARKERS.contains(&name_low.as_str()) {
                ctx.has_unreal = true;
            }
            if GAME_SDK_PREFIXES.iter().any(|p| name_low.starts_with(p)) {
                ctx.has_game_sdk = true;
            }
            if ELECTRON_BROWSER_MARKERS.contains(&name_low.as_str()) {
                ctx.has_electron_browser = true;
            }
            if DEV_TOOLCHAIN_MARKERS.contains(&name_low.as_str())
                || name_low.starts_with("libllvm")
                || name_low.starts_with("libclang")
            {
                ctx.has_dev_toolchain = true;
            }
            let ext = name_low.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            let is_browser_pak = ext == "pak"
                && (ELECTRON_BROWSER_MARKERS.contains(&name_low.as_str())
                    || ["chrome", "resources", "brave", "edge", "cef", "headless"]
                        .iter()
                        .any(|t| name_low.contains(t)));
            if GAME_ARCHIVE_EXTS.contains(&ext) && !is_browser_pak {
                ctx.has_game_archives = true;
            }
            if idx == 0 {
                if matches!(ext, "dll" | "so" | "dylib") || name_low.contains(".so.") {
                    ctx.dll_so_count += 1;
                }
                if matches!(ext, "exe" | "x86_64" | "bin") {
                    ctx.exe_sibling_count += 1;
                }
            }
        }
    }
    if ctx.has_electron_browser && !(ctx.has_unity || ctx.has_unreal || ctx.has_game_sdk) {
        ctx.has_game_archives = false;
    }
    Some(ctx)
}

// ---- features

fn push_words(tokens: &mut Vec<String>, prefix: &str, s: &str) {
    for w in split_words(s) {
        if char_len(w) >= 2 {
            tokens.push(format!("{prefix}{w}"));
        }
    }
}

/// Signed FNV-1a text features over the process name, the executable's basename,
/// its two parent folders and the parent process.
pub fn extract_text_features(inp: &ProcessInput) -> Vec<(usize, f64)> {
    let mut tokens: Vec<String> = Vec::new();
    let proc_low = inp.proc_name.trim().to_lowercase();
    let base = basename_from_path(inp.exe_path.as_deref()).to_lowercase();
    let (_, segs) = classify_path_zone(inp.exe_path.as_deref());
    let low_segs: Vec<String> = segs.iter().map(|s| s.to_lowercase()).collect();

    if !proc_low.is_empty() {
        tokens.push(format!("p={proc_low}"));
        let p_stem = stem(&proc_low);
        tokens.push(format!("ps={p_stem}"));
        push_words(&mut tokens, "pw=", &p_stem);
        char_ngrams(&prefix_chars(&p_stem, 32), "pg:", &[3, 4], &mut tokens);
    }

    if !base.is_empty() {
        tokens.push(format!("b={base}"));
        let b_stem = stem(&base);
        tokens.push(format!("bs={b_stem}"));
        push_words(&mut tokens, "bw=", &b_stem);
        if b_stem != stem(&proc_low) {
            char_ngrams(&prefix_chars(&b_stem, 32), "bg:", &[3, 4], &mut tokens);
        }
    }

    let dir_segs: &[String] = if !base.is_empty() && !low_segs.is_empty() {
        &low_segs[..low_segs.len() - 1]
    } else {
        &low_segs
    };
    if let Some(parent_dir) = dir_segs.last() {
        if !matches!(parent_dir.as_str(), "users" | "home") {
            tokens.push(format!("d1={parent_dir}"));
            push_words(&mut tokens, "d1w=", parent_dir);
            char_ngrams(&prefix_chars(parent_dir, 24), "d1g:", &[3], &mut tokens);
        }
    }
    if dir_segs.len() >= 2 {
        let gp = &dir_segs[dir_segs.len() - 2];
        if !matches!(gp.as_str(), "users" | "home") {
            tokens.push(format!("d2={gp}"));
            push_words(&mut tokens, "d2w=", gp);
        }
    }

    if let Some(par) = inp.parent_name.as_deref() {
        let par = par.trim().to_lowercase();
        if !par.is_empty() {
            tokens.push(format!("par={par}"));
            tokens.push(format!("pars={}", stem(&par)));
        }
    }

    signed_hash_tokens(&tokens, PROC_HASH_BUCKETS)
}

fn words_min3(s: &str) -> std::collections::HashSet<String> {
    split_words(s)
        .filter(|w| char_len(w) >= 3)
        .map(str::to_string)
        .collect()
}

fn joined_alnum(s: &str) -> String {
    split_words(s).collect::<Vec<_>>().concat()
}

fn bit(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

pub fn extract_tabular_features(inp: &ProcessInput, p_text: f64) -> [f64; TABULAR_FEATURE_COUNT] {
    let (zone, segs) = classify_path_zone(inp.exe_path.as_deref());
    let proc_low = inp.proc_name.trim().to_lowercase();
    let base = {
        let b = basename_from_path(inp.exe_path.as_deref()).to_lowercase();
        if b.is_empty() {
            proc_low.clone()
        } else {
            b
        }
    };
    let b_stem = stem(&base);
    let p_stem = stem(&proc_low);
    let low_segs: Vec<String> = segs.iter().map(|s| s.to_lowercase()).collect();
    let dir_segs: &[String] = if low_segs.is_empty() {
        &[]
    } else {
        &low_segs[..low_segs.len() - 1]
    };
    let last_two = &dir_segs[dir_segs.len().saturating_sub(2)..];

    let name_words = words_min3(&b_stem);
    let mut dir_words = std::collections::HashSet::new();
    for d in last_two {
        dir_words.extend(words_min3(d));
    }
    let mut overlap = 0.0;
    if !name_words.is_empty() && !dir_words.is_empty() {
        let common = name_words.intersection(&dir_words).count();
        if common > 0 {
            overlap = common as f64 / name_words.len() as f64;
        } else {
            let joined_dir = joined_alnum(&last_two.concat());
            let joined_name = joined_alnum(&b_stem);
            if char_len(&joined_name) >= 4
                && (joined_dir.contains(&joined_name)
                    || joined_dir.starts_with(&prefix_chars(&joined_name, 6)))
            {
                overlap = 0.8;
            }
        }
    }

    let par_low = inp
        .parent_name
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let par_stem = stem(&par_low);
    let par_launcher = GAME_LAUNCHER_PARENTS.contains(&par_low.as_str())
        || GAME_LAUNCHER_PARENTS.contains(&par_stem.as_str());
    let par_shell = SHELL_OR_DEV_PARENTS.contains(&par_low.as_str())
        || SHELL_OR_DEV_PARENTS.contains(&par_stem.as_str());
    let par_explorer = matches!(par_low.as_str(), "explorer.exe" | "explorer");

    let age = inp.age_after_boot_secs;
    let (log_age, autostart) = if age.is_nan() {
        (f64::NAN, f64::NAN)
    } else {
        (age.max(0.0).ln_1p(), bit(age < 120.0))
    };
    let log_exe_size = if inp.exe_size_bytes.is_nan() {
        f64::NAN
    } else {
        inp.exe_size_bytes.max(0.0).ln_1p()
    };

    let dir_vals: [f64; 9] = match &inp.dir_ctx {
        None => [f64::NAN; 9],
        Some(dc) => [
            bit(dc.has_unity),
            bit(dc.has_unreal),
            bit(dc.has_game_sdk),
            bit(dc.has_game_archives),
            bit(dc.has_electron_browser),
            bit(dc.has_dev_toolchain),
            (dc.dll_so_count as f64).ln_1p(),
            (dc.exe_sibling_count as f64).ln_1p(),
            bit(dc.has_save_subdir),
        ],
    };

    let has_shipping = ["win64-shipping", "win32-shipping", "linux-shipping"]
        .iter()
        .any(|s| base.contains(s));
    let has_arch = [
        ".x86_64", "_x64", "-x64", "_win64", "_dx12", "_dx11", "vulkan",
    ]
    .iter()
    .any(|s| base.contains(s));
    let helper = has_helper_token(&base) || has_helper_token(&proc_low);
    let installer = is_installer_basename(&base) || is_installer_basename(&proc_low);
    let cut_15 = inp.os_kind == OS_LINUX && char_len(&proc_low) == 15;

    [
        p_text,
        inp.os_kind as f64,
        zone as f64,
        bit(inp.is_wine_or_proton),
        bit(has_shipping),
        bit(has_arch),
        bit(helper),
        bit(installer),
        bit(cut_15),
        char_len(&p_stem).min(64) as f64,
        overlap,
        segs.len().min(16) as f64,
        log_exe_size,
        bit(par_launcher),
        bit(par_shell),
        bit(par_explorer),
        inp.cpu_pct.max(0.0).ln_1p(),
        inp.mem_mb.max(0.0).ln_1p(),
        log_age,
        autostart,
        dir_vals[0],
        dir_vals[1],
        dir_vals[2],
        dir_vals[3],
        dir_vals[4],
        dir_vals[5],
        dir_vals[6],
        dir_vals[7],
        dir_vals[8],
        inp.in_ludusavi_launch,
        inp.in_emulator_list,
        inp.in_steam_index,
    ]
}
