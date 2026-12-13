//! Path normalization, FNV-1a signed feature hashing, route features, and disk scanning.
//! Kept in lockstep with `python/features.py`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub const NUM_HASH_BUCKETS: usize = 8192;
pub const FEATURE_SCHEMA_VERSION: u32 = 2;
pub const ROUTE_FEATURE_COUNT: usize = 30;
pub const DISK_FEATURE_COUNT: usize = 17;
pub const FULL_FEATURE_COUNT: usize = ROUTE_FEATURE_COUNT + DISK_FEATURE_COUNT;

pub const ROOT_UNKNOWN: usize = 0;
pub const ROOT_LOCALAPPDATA: usize = 1;
pub const ROOT_APPDATA: usize = 2;
pub const ROOT_LOCALLOW: usize = 3;
pub const ROOT_MYGAMES: usize = 4;
pub const ROOT_DOCUMENTS: usize = 5;
pub const ROOT_SAVEDGAMES: usize = 6;
pub const ROOT_PUBLICDOCS: usize = 7;
pub const ROOT_PROGRAMDATA: usize = 8;
pub const ROOT_STEAMCLOUD: usize = 9;
pub const ROOT_GAMEDIR: usize = 10;
pub const ROOT_PROGFILES: usize = 11;
pub const ROOT_XDGDATA: usize = 12;
pub const ROOT_XDGCONFIG: usize = 13;
pub const ROOT_MACAPPSUPPORT: usize = 14;
pub const ROOT_HOME: usize = 15;
pub const ROOT_SYSTEM_TEMP: usize = 16;
pub const ROOT_USER_MEDIA: usize = 17;
pub const ROOT_EMUCLOUD: usize = 18;

pub const ROOT_NAMES: [&str; 19] = [
    "<other>",
    "<localappdata>",
    "<appdata>",
    "<locallow>",
    "<mygames>",
    "<documents>",
    "<savedgames>",
    "<publicdocs>",
    "<programdata>",
    "<steamcloud>",
    "<gamedir>",
    "<progfiles>",
    "<xdgdata>",
    "<xdgconfig>",
    "<macappsupport>",
    "<home>",
    "<sys>",
    "<media>",
    "<emucloud>",
];

pub const OS_UNKNOWN: u8 = 0;
pub const OS_WINDOWS: u8 = 1;
pub const OS_LINUX: u8 = 2;
pub const OS_MACOS: u8 = 3;

const SAVE_EXACT_VOCAB: &[&str] = &[
    "save", "saves", "savegame", "savegames", "save games", "save_games",
    "savedata", "save data", "save_data", "savefile", "savefiles",
    "autosave", "autosaves", "quicksave", "quicksaves", "remote",
    "sauvegarde", "sauvegardes", "speichern", "spielstand", "spielstaende",
    "partida", "partidas", "guardado", "guardados", "salvataggi", "salvataggio",
    "сохранения", "セーブ", "存档",
];

const SAVE_SUB_TOKENS: &[&str] = &[
    "save", "slot", "profile", "remote", "savedata", "partida", "sauvegarde", "spielstand",
];

const NEG_EXACT_VOCAB: &[&str] = &[
    "config", "configs", "configuration", "settings", "setting", "preferences", "prefs",
    "cache", "caches", "cacheddata", "shadercache", "shadercachedb", "shaders",
    "shadercompiler", "dx12cache", "dxcache", "d3dcache", "d3dscache", "dxil", "dxbc",
    "pipelinecache", "psocache", "derivedatacache", "ddc", "gpucache", "glcache",
    "vulkancache", "nvidiacache", "webcache", "mediacache", "code cache",
    "temp", "tmp", "logs", "log", "crashes", "crashdumps", "crashpad", "crashreports",
    "telemetry", "analytics", "screenshots", "screenshot", "videos", "replays",
    "recordings", "mods", "mod", "modding", "workshop", "addons", "addon", "plugins",
    "redist", "_commonredist", "directx", "vcredist", "dotnet", "support",
    "binaries", "engine", "content", "paks", "assets", "movies", "audio", "sound",
    "uninstall", "installer", "setup", "updates", "patch", "patches", "downloads",
    "minimap", "minimaps", "thumbnails", "thumbs", "portraits", "avatars", "icons",
    "persistentdownloaddir", "crashreportclient", "shaderprecomp", "webdata",
    "libraries", "resourcepacks", "shaderpacks", "texturepacks", "datapacks",
    "versions", "webstorage", "localstorage", "sessionstorage", "blobstorage",
    "indexeddb", "serviceworker", "lootprelude", "metadb", "aclib", "f4se", "skse",
];

const UNITY_OR_ENGINE_DIR_EXACT: &[&str] = &[
    "managed", "streamingassets", "paks", "binaries", "win64", "win32",
    "linux64", "engine", "content", "il2cpp_data", "monobleedingedge",
];

const WRAPPER_CONTAINERS: &[&str] = &[
    "gse saves", "goldberg steamemu saves", "goldberg uplayemu saves", "uplayemu",
    "smartsteamemu", "skidrow", "flt", "ali", "codex", "rune", "tenoke", "empress",
    "onlinefix", "cpy_saves", "3dmgame", "rld!", "steamemu",
];

const EMULATOR_ROOT_TAILS: &[&[&str]] = &[
    &["rpcs3"],
    &["rpcs3", "dev_hdd0"],
    &["rpcs3", "dev_hdd0", "savedata"],
    &["dev_hdd0", "savedata"],
    &["pcsx2"],
    &["duckstation"],
    &["shadps4"],
    &["vita3k"],
    &["vita3k", "ux0", "user"],
    &["ux0", "user"],
    &["ppsspp"],
    &["ppsspp", "memstick", "psp", "savedata"],
    &["dolphin-emu"],
    &["dolphin emulator"],
    &["dolphin-emu", "gc"],
    &["dolphin-emu", "wii"],
    &["dolphin emulator", "gc"],
    &["dolphin emulator", "wii"],
    &["cemu"],
    &["ryujinx"],
    &["ryujinx", "bis"],
    &["ryujinx", "bis", "user", "save"],
    &["yuzu"],
    &["yuzu", "nand"],
    &["yuzu", "nand", "user", "save"],
    &["citra"],
    &["citra-emu"],
    &["citra-emu", "sdmc"],
    &["azahar"],
    &["xemu"],
    &["flycast"],
    &["retroarch"],
    &["mgba"],
    &["melonds"],
    &["project64"],
];

const LIBRARY_ROOT_NAMES: &[&str] = &[
    "games", "juegos", "steamlibrary", "steamapps", "common", "epic games",
    "gog games", "xboxgames", "repacks", "emulators", "roms", "appdata", "users",
    "userdata", "compatdata", "pfx", "drive_c", "wine", ".local", ".var",
];

const SUSPICIOUS_SLUGS: &[&str] = &[
    "settings", "config", "cache", "temp", "tmp", "logs", "log", "data",
    "saved", "save", "saves", "backup", "backups", "wine", "pfx", "drive-c",
    "dev-hdd0", "ux0", "steamemu", "codex", "rune", "tenoke", "gse", "gse-saves",
    "wbasdk", "naninoveldata", "dialogic", "b1", "game", "games", "bin",
    "binaries", "windows", "users", "appdata", "documents", "desktop",
    "downloads", "videos", "music", "pictures", "steam", "common", "defaultcompany",
];

const DOCUMENTS_LOCALIZED: &[&str] = &[
    "documents", "my documents", "documentos", "dokumente", "documenti",
    "documenten", "dokumenty", "mes documents", "документы", "dokumentumok",
    "dokumenter", "asiakirjat", "belgeler",
];

const MEDIA_FOLDERS: &[&str] = &["desktop", "downloads", "videos", "music", "pictures", "onedrive"];

const NONGAME_APP_NAMES: &[&str] = &[
    "amd", "amdinstallmanager", "amdsoftwareinstaller", "nvidia", "nvidiacorporation", "intel",
    "microsoft", "google", "bravesoftware", "mozilla", "firefox", "waterfox", "librewolf",
    "opera", "vivaldi", "chromium", "cef", "thunderbird",
    "discord", "spotify", "slack", "telegram", "teams", "zoom", "whatsapp", "obsstudio", "overwolf",
    "syncthing", "tailscale", "onedrive", "dropbox", "icloud", "rclone", "megasync", "nextcloud",
    "bittorrenthelper", "qbittorrent",
    "nuget", "pnpm", "npm", "yarn", "uv", "pip", "cargo", "rustup", "tauri", "netbeans",
    "jetbrains", "vscode", "code", "cmaketools", "kotlin", "pygpt", "openai", "claude",
    "anthropicclaude", "claudeclinodejs", "claudecoderouter", "windsurf", "postman", "dbeaver",
    "gitkrakencli", "warp", "virtualstore", "packages", "programs", "userdata",
    "connecteddevicesplatform", "comms", "publishers", "peerdistrepub", "placeholdertilelogofolder",
    "hoard", "steam", "epicgameslauncher", "ubisoftgamelauncher", "eadesktop", "origin", "gogcom",
    "battle.net", "battlenet", "riotgames", "battleye", "easyanticheat", "vanguard",
    "unrealengine", "unrealenginelauncher", "stardock", "dlss5manager",
    "anybrainsdk", "bytedance", "dbg", "embody", "pub", "speech", "dartserver", "telemetrylogs",
    "obsidian", "vortex", "curseforge", "nexusmods", "modorganizer", "modorganizer2",
    "opautoclicker", "autohotkey", "virtualbox", "vmware", "wireshark", "blenderfoundation",
    "audacity", "handbrake", "powertoys", "sharex", "flameshot", "elgato", "corsair",
    "logioptionsplus", "steelseries", "armourycrate", "rivatuner", "playnite", "prismlauncher",
    "multimc", "modrinth", "atlauncher", "parsec", "zerotier", "wireguard", "openvpn",
    "protonvpn", "nordvpn", "mullvad", "bitwarden", "1password", "keepass", "keepassxc",
    "veracrypt", "adobe", "autodesk",
];

const NONGAME_CONTAINER_EXEMPT: &[&str] = &[
    "packages", "programs", "userdata", "microsoft", "steam", "hoard",
];

const NONGAME_APP_SUFFIXES: &[&str] = &[
    "updater", "installer", "launcher", "sdk", "installmanager", "helper", "cli",
];

/// Save-only extensions gathered from Ludusavi templates and common emulators.
const STRONG_EXTS: &[&str] = &[
    "sav", "save", "sl2", "ess", "dsav", "fos", "f4se", "skse",
    "rpgsave", "rvdata2", "rvdata", "rxdata", "rmmzsave", "lsd", "ksd",
    "es3", "lsv", "sfs", "fmf", "sol",
    "eu4", "ck3", "hoi4", "v3", "wld", "plr",
    "srm", "mcr", "mcd", "ps2", "gci", "dsv", "eep", "fla", "sra", "mpk", "vmu",
];
/// Database and engine save extensions that need corroboration or a save-like path.
const WEAK_EXTS: &[&str] = &[
    "dat", "bin", "profile", "db", "sqlite", "sqlite3", "data", "bytes",
    "gam", "sv", "state", "craft", "mca", "persistent",
];
const NOISY_EXTS: &[&str] = &["json", "xml", "ini", "cfg", "log", "txt"];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];
const PAYLOAD_EXTS: &[&str] = &[
    "exe", "dll", "so", "dylib", "pak", "pak2", "ucas", "utoc", "msi", "cab", "pdb",
];
/// Extensions excluded from the homogeneous-recent-extension heuristic.
const JUNK_EXTS: &[&str] = &[
    "tmp", "temp", "bak", "old", "dmp", "mdmp", "crash", "cache", "lock", "lck",
    "vdf", "manifest", "url", "lnk", "bat", "cmd", "sh", "ps1", "reg", "db-wal", "db-shm",
];
const GENERIC_PATH_SEGS: &[&str] = &[
    "saved", "saves", "save", "savegame", "savegames", "savedata", "remote",
    "games", "game", "steam", "local", "roaming", "locallow", "appdata",
    "documents", "mygames", "savedgames", "config", "cache", "backup",
    "backups", "profile", "profiles", "players", "storage", "users", "user",
    "common", "steamapps", "windows", "linux", "macos", "public", "default",
    "data", "files", "slots", "slot", "autosave", "steamcloud", "win64",
];
const INSTALL_MARKERS: &[&str] = &[
    "unityplayer.dll", "unityplayer.so", "unitycrashhandler64.exe",
    "unitycrashhandler32.exe", "steam_api.dll", "steam_api64.dll",
    "libsteam_api.so", "unins000.exe", "unins000.dat",
];

#[inline]
pub fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

pub fn normalize_sep_name(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-' | '.'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub fn ends_with_backup_suffix(name: &str) -> bool {
    let lower = name.to_lowercase();
    for suf in ["backup", "backups", "bak"] {
        if lower.ends_with(suf) {
            return true;
        }
    }
    if let Some(head) = lower.strip_suffix("old") {
        if head.is_empty() {
            return true;
        }
        let raw: Vec<char> = name.chars().collect();
        let cut = head.chars().count();
        if let Some(&prev) = raw.get(cut.wrapping_sub(1)) {
            if matches!(prev, ' ' | '_' | '-' | '.') {
                return true;
            }
            if prev.is_lowercase() && raw.get(cut).is_some_and(|c| c.is_uppercase()) {
                return true;
            }
        }
    }
    false
}

pub fn is_cache_or_neg_dir(name: &str) -> bool {
    let norm = normalize_sep_name(name);
    if norm.is_empty() {
        return false;
    }
    let low = name.to_lowercase();
    if NEG_EXACT_VOCAB.contains(&norm.as_str()) || NEG_EXACT_VOCAB.contains(&low.as_str()) {
        return true;
    }
    norm.ends_with("cache") || norm.ends_with("crashdumps") || norm.ends_with("crashpad")
}

fn is_steam64(s: &str) -> bool {
    s.len() == 17 && s.starts_with("7656119") && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_uuid_or_hex(s: &str) -> bool {
    let trimmed = s.trim_start_matches('{').trim_end_matches('}');
    if trimmed.len() == 36 {
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() == 5
            && [8, 4, 4, 4, 12]
                .iter()
                .zip(parts.iter())
                .all(|(&len, p)| p.len() == len && p.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return true;
        }
    }
    (16..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_pure_num_5(s: &str) -> bool {
    s.len() >= 5 && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_drive_letter(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

#[derive(Debug, Clone)]
pub struct CanonicalPath {
    pub root_kind: usize,
    pub segments: Vec<String>,
    pub raw_segments: Vec<String>,
    pub is_wine_prefix: bool,
    pub canonical_str: String,
}

pub fn canonicalize_path(raw_path: &str) -> CanonicalPath {
    let s = raw_path
        .trim()
        .replace('\\', "/")
        .replace("Application/ Support", "Application Support");
    let mut raw_parts: Vec<String> = s
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .map(|p| p.to_string())
        .collect();
    let mut low_parts: Vec<String> = raw_parts.iter().map(|p| p.to_lowercase()).collect();

    let mut is_wine = false;
    if let Some(idx) = low_parts.iter().rposition(|p| p == "drive_c") {
        is_wine = true;
        if idx + 1 < low_parts.len() {
            raw_parts = raw_parts[idx + 1..].to_vec();
            low_parts = low_parts[idx + 1..].to_vec();
        } else {
            return CanonicalPath {
                root_kind: ROOT_SYSTEM_TEMP,
                segments: vec!["drive_c".into()],
                raw_segments: vec!["drive_c".into()],
                is_wine_prefix: true,
                canonical_str: "<sys>/drive_c".into(),
            };
        }
    } else if low_parts
        .last()
        .is_some_and(|p| matches!(p.as_str(), "pfx" | "compatdata" | "wine"))
        || low_parts.iter().any(|p| p == "compatdata")
    {
        is_wine = true;
    }

    if low_parts.first().is_some_and(|p| is_drive_letter(p)) {
        raw_parts.remove(0);
        low_parts.remove(0);
    }

    let mut root_kind = ROOT_UNKNOWN;
    let mut off = 0usize;

    if let Some(first) = low_parts.first() {
        match first.as_str() {
            "<locallow>" => {
                root_kind = ROOT_LOCALLOW;
                off = 1;
            }
            "<localappdata>" => {
                root_kind = ROOT_LOCALAPPDATA;
                off = 1;
            }
            "<appdata>" => {
                root_kind = ROOT_APPDATA;
                off = 1;
            }
            "<savedgames>" => {
                root_kind = ROOT_SAVEDGAMES;
                off = 1;
            }
            "<mygames>" => {
                root_kind = ROOT_MYGAMES;
                off = 1;
            }
            "<documents>" => {
                if low_parts.get(1).is_some_and(|s| s == "my games") {
                    root_kind = ROOT_MYGAMES;
                    off = 2;
                } else {
                    root_kind = ROOT_DOCUMENTS;
                    off = 1;
                }
            }
            "<publicdocs>" => {
                root_kind = ROOT_PUBLICDOCS;
                off = 1;
            }
            "<public>" => {
                root_kind = ROOT_PUBLICDOCS;
                off = if low_parts.get(1).is_some_and(|s| DOCUMENTS_LOCALIZED.contains(&s.as_str())) {
                    2
                } else {
                    1
                };
            }
            "<programdata>" => {
                root_kind = ROOT_PROGRAMDATA;
                off = 1;
            }
            "<steamcloud>" => {
                root_kind = ROOT_STEAMCLOUD;
                off = 1;
            }
            "<gamedir>" => {
                root_kind = ROOT_GAMEDIR;
                off = 1;
            }
            "<progfiles>" => {
                root_kind = ROOT_PROGFILES;
                off = 1;
            }
            "<xdgdata>" => {
                root_kind = ROOT_XDGDATA;
                off = 1;
            }
            "<xdgconfig>" => {
                root_kind = ROOT_XDGCONFIG;
                off = 1;
            }
            "<macappsupport>" => {
                root_kind = ROOT_MACAPPSUPPORT;
                off = 1;
            }
            "<sys>" => {
                root_kind = ROOT_SYSTEM_TEMP;
                off = 1;
            }
            "<media>" => {
                root_kind = ROOT_USER_MEDIA;
                off = 1;
            }
            "<emucloud>" => {
                root_kind = ROOT_EMUCLOUD;
                off = 1;
            }
            "<other>" => {
                root_kind = ROOT_UNKNOWN;
                off = 1;
            }
            "<home>" => {
                root_kind = ROOT_HOME;
                off = 1;
            }
            _ => {}
        }
    }

    let mut rest_raw = raw_parts[off..].to_vec();
    let mut rest_low = low_parts[off..].to_vec();

    if root_kind == ROOT_UNKNOWN && !rest_low.is_empty() {
        match rest_low[0].as_str() {
            "windows" | "etc" | "usr" | "var" | "tmp" | "proc" | "sys" => {
                root_kind = ROOT_SYSTEM_TEMP;
                rest_raw = rest_raw[1..].to_vec();
                rest_low = rest_low[1..].to_vec();
            }
            "program files" | "program files (x86)" => {
                root_kind = ROOT_PROGFILES;
                rest_raw = rest_raw[1..].to_vec();
                rest_low = rest_low[1..].to_vec();
            }
            "programdata" => {
                root_kind = ROOT_PROGRAMDATA;
                rest_raw = rest_raw[1..].to_vec();
                rest_low = rest_low[1..].to_vec();
            }
            "users" if rest_low.len() >= 2 => {
                if rest_low[1] == "public" {
                    let drop = if rest_low
                        .get(2)
                        .is_some_and(|s| DOCUMENTS_LOCALIZED.contains(&s.as_str()))
                    {
                        3
                    } else {
                        2
                    };
                    root_kind = ROOT_PUBLICDOCS;
                    rest_raw = rest_raw[drop..].to_vec();
                    rest_low = rest_low[drop..].to_vec();
                } else {
                    root_kind = ROOT_HOME;
                    rest_raw = rest_raw[2..].to_vec();
                    rest_low = rest_low[2..].to_vec();
                }
            }
            "home" if rest_low.len() >= 2 => {
                root_kind = ROOT_HOME;
                rest_raw = rest_raw[2..].to_vec();
                rest_low = rest_low[2..].to_vec();
            }
            _ => {}
        }
    }

    if root_kind == ROOT_HOME && !rest_low.is_empty() {
        if rest_low[0] == "onedrive" && rest_low.len() >= 2 {
            rest_raw = rest_raw[1..].to_vec();
            rest_low = rest_low[1..].to_vec();
        }
        if rest_low[0] == "appdata" && rest_low.len() >= 2 {
            match rest_low[1].as_str() {
                "local" => {
                    root_kind = ROOT_LOCALAPPDATA;
                    rest_raw = rest_raw[2..].to_vec();
                    rest_low = rest_low[2..].to_vec();
                }
                "roaming" => {
                    root_kind = ROOT_APPDATA;
                    rest_raw = rest_raw[2..].to_vec();
                    rest_low = rest_low[2..].to_vec();
                }
                "locallow" => {
                    root_kind = ROOT_LOCALLOW;
                    rest_raw = rest_raw[2..].to_vec();
                    rest_low = rest_low[2..].to_vec();
                }
                _ => {}
            }
        } else if rest_low[0] == "saved games" {
            root_kind = ROOT_SAVEDGAMES;
            rest_raw = rest_raw[1..].to_vec();
            rest_low = rest_low[1..].to_vec();
        } else if DOCUMENTS_LOCALIZED.contains(&rest_low[0].as_str()) {
            if rest_low.get(1).is_some_and(|s| s == "my games") {
                root_kind = ROOT_MYGAMES;
                rest_raw = rest_raw[2..].to_vec();
                rest_low = rest_low[2..].to_vec();
            } else {
                root_kind = ROOT_DOCUMENTS;
                rest_raw = rest_raw[1..].to_vec();
                rest_low = rest_low[1..].to_vec();
            }
        } else if rest_low[0] == ".local" && rest_low.get(1).is_some_and(|s| s == "share") {
            root_kind = ROOT_XDGDATA;
            rest_raw = rest_raw[2..].to_vec();
            rest_low = rest_low[2..].to_vec();
        } else if rest_low[0] == ".config" {
            root_kind = ROOT_XDGCONFIG;
            rest_raw = rest_raw[1..].to_vec();
            rest_low = rest_low[1..].to_vec();
        } else if rest_low[0] == "library"
            && rest_low.get(1).is_some_and(|s| s == "application support")
        {
            root_kind = ROOT_MACAPPSUPPORT;
            rest_raw = rest_raw[2..].to_vec();
            rest_low = rest_low[2..].to_vec();
        } else if MEDIA_FOLDERS.contains(&rest_low[0].as_str()) {
            root_kind = ROOT_USER_MEDIA;
        }
    }

    // steamapps/common or userdata/<id>/<appid> anywhere
    for i in 0..rest_low.len() {
        if rest_low[i] == "steamapps" && rest_low.get(i + 1).is_some_and(|s| s == "common") {
            root_kind = ROOT_GAMEDIR;
            rest_raw = rest_raw[i + 2..].to_vec();
            rest_low = rest_low[i + 2..].to_vec();
            break;
        }
        if rest_low[i] == "userdata"
            && i + 2 < rest_low.len()
            && (rest_low[i + 1].bytes().all(|b| b.is_ascii_digit())
                || matches!(
                    rest_low[i + 1].as_str(),
                    "<uid>" | "<numid>" | "<steamid>" | "<steamid64>" | "<steamid3>" | "*"
                ))
        {
            root_kind = ROOT_STEAMCLOUD;
            rest_raw = rest_raw[i + 1..].to_vec();
            rest_low = rest_low[i + 1..].to_vec();
            break;
        }
    }

    // Steam-emulator / wrapper per-AppID save folders (`GSE Saves/<appid>/...`, `RUNE/<appid>/...`)
    if root_kind != ROOT_STEAMCLOUD && root_kind != ROOT_EMUCLOUD {
        for i in 0..rest_low.len() {
            if WRAPPER_CONTAINERS.contains(&rest_low[i].as_str()) && i + 1 < rest_low.len() {
                let nxt = &rest_low[i + 1];
                if nxt.bytes().all(|b| b.is_ascii_digit())
                    || matches!(nxt.as_str(), "<numid>" | "<uid>" | "*")
                {
                    root_kind = ROOT_EMUCLOUD;
                    rest_raw = rest_raw[i + 1..].to_vec();
                    rest_low = rest_low[i + 1..].to_vec();
                    break;
                }
            }
        }
    }

    let segments: Vec<String> = rest_low
        .iter()
        .map(|seg| match seg.as_str() {
            "<uid>" | "<steamid>" | "<steamid64>" | "<steamid3>" | "<storeuserid>" | "*" => "<uid>".to_string(),
            "<guid>" => "<guid>".to_string(),
            "<numid>" => "<numid>".to_string(),
            "<user>" | "<osusername>" => "<user>".to_string(),
            _ if is_steam64(seg) => "<uid>".to_string(),
            _ if is_uuid_or_hex(seg) => "<guid>".to_string(),
            _ if is_pure_num_5(seg) => "<numid>".to_string(),
            _ => seg.clone(),
        })
        .collect();

    let root_tok = ROOT_NAMES[root_kind];
    let canonical_str = if segments.is_empty() {
        root_tok.to_string()
    } else {
        format!("{root_tok}/{}", segments.join("/"))
    };

    CanonicalPath {
        root_kind,
        segments,
        raw_segments: rest_raw,
        is_wine_prefix: is_wine,
        canonical_str,
    }
}

/// Signed, L2-normalized FNV-1a hashed char n-grams + segment tokens.
/// Returns sparse `(bucket_idx, weight)` entries (typically ~40-150 entries, tiny memory).
pub fn extract_hashed_text_features(cp: &CanonicalPath) -> Vec<(usize, f32)> {
    let mut counts: HashMap<usize, f64> = HashMap::with_capacity(128);

    let mut add = |token: &str, weight: f64| {
        let h = fnv1a_32(token.as_bytes());
        let idx = (h as usize) & (NUM_HASH_BUCKETS - 1);
        let sign = if ((h >> 13) & 1) == 0 { 1.0 } else { -1.0 };
        *counts.entry(idx).or_insert(0.0) += sign * weight;
    };

    let root_tok = ROOT_NAMES[cp.root_kind];
    add(&format!("R:{root_tok}"), 2.0);
    if cp.is_wine_prefix {
        add("F:wine", 1.0);
    }

    let n = cp.segments.len();
    for (i, seg) in cp.segments.iter().enumerate() {
        let is_leaf = i + 1 == n;
        let is_parent = i + 2 == n;
        add(&format!("S:{seg}"), if is_leaf { 1.5 } else { 1.0 });
        if is_leaf {
            add(&format!("L:{seg}"), 2.5);
        } else if is_parent {
            add(&format!("P:{seg}"), 1.5);
        }

        // Split on non-[a-z0-9<>]
        for w in seg.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '<' || c == '>')) {
            if w.len() >= 2 {
                add(&format!("W:{w}"), if is_leaf { 1.5 } else { 0.8 });
                if is_leaf {
                    add(&format!("LW:{w}"), 2.0);
                }
            }
        }

        let bounded = format!("^{seg}$");
        let chars: Vec<char> = bounded.chars().collect();
        let blen = chars.len();
        let ng_weight = if is_leaf { 1.0 } else { 0.5 };
        for ng in [3usize, 4, 5] {
            if blen >= ng {
                for start in 0..=(blen - ng) {
                    let sub: String = chars[start..start + ng].iter().collect();
                    add(&format!("C{ng}:{sub}"), ng_weight);
                }
            }
        }
    }

    if n >= 1 {
        add(&format!("B:{root_tok}/{}", cp.segments[0]), 1.5);
    }
    for i in 0..n.saturating_sub(1) {
        add(
            &format!("B:{}/{}", cp.segments[i], cp.segments[i + 1]),
            if i + 2 == n { 2.0 } else { 1.0 },
        );
    }

    let norm_sq: f64 = counts.values().map(|v| v * v).sum();
    if norm_sq <= 0.0 {
        return Vec::new();
    }
    let inv = 1.0 / norm_sq.sqrt();
    counts
        .into_iter()
        .map(|(k, v)| (k, (v * inv) as f32))
        .collect()
}

fn split_alnum_3(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 3)
        .map(|t| t.to_string())
        .collect()
}

pub fn slug_path_overlap(slug: Option<&str>, segs: &[String], root_kind: usize) -> f32 {
    let Some(slug) = slug else {
        return f32::NAN;
    };
    if slug.trim().is_empty() {
        return f32::NAN;
    }
    if root_kind == ROOT_STEAMCLOUD || root_kind == ROOT_EMUCLOUD {
        return f32::NAN;
    }
    let s_concat = normalize_sep_name(slug);
    let clean_segs: Vec<String> = segs
        .iter()
        .filter(|s| !(s.starts_with('<') && s.ends_with('>')))
        .map(|s| normalize_sep_name(s))
        .collect();
    let p_concat = clean_segs.join(" ");
    if s_concat.len() >= 4 && p_concat.contains(&s_concat) {
        return 1.0;
    }
    for seg_n in &clean_segs {
        if seg_n.len() >= 5
            && !GENERIC_PATH_SEGS.contains(&seg_n.as_str())
            && s_concat.contains(seg_n.as_str())
        {
            return 1.0;
        }
    }
    let s_toks: HashSet<String> = split_alnum_3(slug).into_iter().collect();
    if s_toks.is_empty() {
        return 0.0;
    }
    let mut p_toks: HashSet<String> = HashSet::new();
    for seg in segs {
        if seg.starts_with('<') && seg.ends_with('>') {
            continue;
        }
        for t in split_alnum_3(seg) {
            p_toks.insert(t);
        }
    }
    if p_toks.is_empty() {
        return 0.0;
    }
    let mut hits = 0usize;
    for st in &s_toks {
        if p_toks.contains(st)
            || p_toks
                .iter()
                .any(|pt| pt.len() >= 4 && (st.contains(pt.as_str()) || pt.contains(st.as_str())))
        {
            hits += 1;
        }
    }
    hits as f32 / s_toks.len() as f32
}

pub fn is_suspicious_slug(slug: Option<&str>) -> f32 {
    let Some(slug) = slug else {
        return f32::NAN;
    };
    let s = slug.trim().to_lowercase();
    if s.is_empty() {
        return f32::NAN;
    }
    if s.len() <= 2 || s.bytes().all(|b| b.is_ascii_digit()) {
        return 1.0;
    }
    if SUSPICIOUS_SLUGS.contains(&s.as_str()) {
        return 1.0;
    }
    0.0
}

pub fn is_dangerous_root_canon(cp: &CanonicalPath) -> bool {
    if cp.root_kind == ROOT_SYSTEM_TEMP {
        return true;
    }
    if cp.segments.is_empty() {
        return matches!(
            cp.root_kind,
            ROOT_UNKNOWN
                | ROOT_LOCALAPPDATA
                | ROOT_APPDATA
                | ROOT_LOCALLOW
                | ROOT_MYGAMES
                | ROOT_DOCUMENTS
                | ROOT_SAVEDGAMES
                | ROOT_PUBLICDOCS
                | ROOT_PROGRAMDATA
                | ROOT_PROGFILES
                | ROOT_XDGDATA
                | ROOT_XDGCONFIG
                | ROOT_MACAPPSUPPORT
                | ROOT_HOME
                | ROOT_USER_MEDIA
                | ROOT_GAMEDIR
                | ROOT_STEAMCLOUD
        );
    }
    let leaf = cp.segments.last().map(String::as_str).unwrap_or("");
    if matches!(leaf, "pfx" | "compatdata" | "drive_c" | "wine" | "steamapps" | "common") {
        return true;
    }
    if cp.segments.len() >= 2 && cp.segments[cp.segments.len() - 2] == "compatdata" {
        return true;
    }
    if cp.root_kind == ROOT_STEAMCLOUD && cp.segments.len() <= 1 {
        return true;
    }
    if cp.segments.len() == 1 && LIBRARY_ROOT_NAMES.contains(&leaf) {
        return true;
    }
    if cp.root_kind == ROOT_HOME
        && (matches!(
            cp.segments.as_slice(),
            [s] if matches!(s.as_str(), "onedrive" | ".local" | ".var" | "games")
        ) || matches!(
            cp.segments.as_slice(),
            [a, b] if a == ".var" && b == "app"
        ))
    {
        return true;
    }
    if cp.root_kind == ROOT_LOCALAPPDATA
        && cp.segments.len() == 1
        && matches!(
            cp.segments[0].as_str(),
            "programs" | "packages" | "user data" | "virtualstore" | "temp"
        )
    {
        return true;
    }
    if cp.root_kind == ROOT_APPDATA
        && ((cp.segments.len() == 1 && matches!(cp.segments[0].as_str(), "renpy" | "godot" | "love"))
            || matches!(cp.segments.as_slice(), [a, b] if a == "godot" && b == "app_userdata"))
    {
        return true;
    }
    if cp.root_kind == ROOT_LOCALLOW
        && cp.segments.len() == 1
        && cp.segments[0] == "defaultcompany"
    {
        return true;
    }
    if cp.root_kind == ROOT_XDGDATA
        && ((cp.segments.len() == 1 && matches!(cp.segments[0].as_str(), "renpy" | "godot" | "love"))
            || matches!(cp.segments.as_slice(), [a, b] if a == "godot" && b == "app_userdata"))
    {
        return true;
    }
    if cp.root_kind == ROOT_USER_MEDIA && cp.segments.len() <= 1 {
        return true;
    }
    false
}

pub fn is_nongame_app_dir(cp: &CanonicalPath) -> bool {
    let Some(leaf) = cp.segments.last() else {
        return false;
    };
    let norm = normalize_sep_name(leaf);
    if norm.is_empty() {
        return false;
    }
    if NONGAME_APP_NAMES.contains(&norm.as_str())
        && (cp.segments.len() <= 2
            || matches!(
                cp.root_kind,
                ROOT_LOCALAPPDATA | ROOT_APPDATA | ROOT_XDGCONFIG | ROOT_XDGDATA
            ))
    {
        return true;
    }
    if (leaf.starts_with("com.")
        || leaf.starts_with("dev.")
        || leaf.starts_with("org.")
        || leaf.starts_with("net.")
        || leaf.starts_with("io."))
        && leaf.matches('.').count() >= 2
    {
        return true;
    }
    if leaf.starts_with('@')
        || leaf.starts_with(".dart")
        || leaf.starts_with(".npm")
        || leaf.starts_with(".cache")
    {
        return true;
    }
    if NONGAME_APP_SUFFIXES.iter().any(|suf| norm.ends_with(suf)) && cp.segments.len() <= 2 {
        return true;
    }
    if cp.segments.len() >= 2
        && matches!(
            cp.root_kind,
            ROOT_LOCALAPPDATA | ROOT_APPDATA | ROOT_XDGCONFIG | ROOT_XDGDATA | ROOT_MACAPPSUPPORT
        )
    {
        let top_norm = normalize_sep_name(&cp.segments[0]);
        if NONGAME_APP_NAMES.contains(&top_norm.as_str())
            && !NONGAME_CONTAINER_EXEMPT.contains(&top_norm.as_str())
        {
            return true;
        }
    }
    false
}

pub fn is_wrapper_root_canon(cp: &CanonicalPath) -> bool {
    let Some(leaf) = cp.segments.last() else {
        return false;
    };
    if WRAPPER_CONTAINERS.contains(&leaf.as_str()) {
        return true;
    }
    if cp.segments.len() >= 2 {
        let parent = &cp.segments[cp.segments.len() - 2];
        if WRAPPER_CONTAINERS.contains(&parent.as_str())
            && matches!(leaf.as_str(), "settings" | "config" | "cache" | "logs")
        {
            return true;
        }
    }
    false
}

pub fn is_emulator_root_canon(cp: &CanonicalPath) -> bool {
    let n = cp.segments.len();
    for tail in EMULATOR_ROOT_TAILS {
        let k = tail.len();
        if n >= k
            && cp.segments[n - k..]
                .iter()
                .map(|s| s.as_str())
                .eq(tail.iter().copied())
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Default)]
pub struct CatalogContext {
    pub slug: Option<String>,
    pub os_kind: u8,
    pub catalog_confidence: f32, // NaN if unknown; 0.0 Low, 0.5 Medium, 1.0 High
    pub is_catalog_exact: f32,   // NaN or 0.0 / 1.0
    pub source_kind: f32,        // NaN or 0..7
    pub num_candidates: f32,     // NaN or count
    pub candidate_rank: f32,     // NaN or index
}

impl CatalogContext {
    pub fn empty(os_kind: u8) -> Self {
        Self {
            slug: None,
            os_kind,
            catalog_confidence: f32::NAN,
            is_catalog_exact: f32::NAN,
            source_kind: f32::NAN,
            num_candidates: f32::NAN,
            candidate_rank: f32::NAN,
        }
    }
}

pub fn extract_route_tabular_features(cp: &CanonicalPath, p_text: f32, ctx: &CatalogContext) -> [f32; ROUTE_FEATURE_COUNT] {
    let leaf = cp.segments.last().map(String::as_str).unwrap_or("");
    let raw_leaf = cp.raw_segments.last().map(String::as_str).unwrap_or("");
    let leaf_norm = normalize_sep_name(leaf);

    let leaf_is_id = if matches!(leaf, "<uid>" | "<guid>" | "<numid>") { 1.0 } else { 0.0 };
    let has_id_in_path = if cp
        .segments
        .iter()
        .any(|s| matches!(s.as_str(), "<uid>" | "<guid>" | "<numid>"))
    {
        1.0
    } else {
        0.0
    };

    let leaf_save_exact = if SAVE_EXACT_VOCAB.contains(&leaf)
        || SAVE_EXACT_VOCAB.contains(&leaf_norm.as_str())
    {
        1.0
    } else {
        0.0
    };
    let leaf_save_sub = if SAVE_SUB_TOKENS.iter().any(|tok| leaf_norm.contains(tok)) {
        1.0
    } else {
        0.0
    };
    let any_save_seg = if cp.segments.iter().any(|s| {
        let sn = normalize_sep_name(s);
        SAVE_EXACT_VOCAB.contains(&s.as_str()) || SAVE_SUB_TOKENS.iter().any(|tok| sn.contains(tok))
    }) {
        1.0
    } else {
        0.0
    };

    let leaf_neg_exact = if is_cache_or_neg_dir(leaf) { 1.0 } else { 0.0 };
    let any_neg_seg = if cp.segments.iter().any(|s| is_cache_or_neg_dir(s)) { 1.0 } else { 0.0 };

    let leaf_backup_suffix = if !raw_leaf.is_empty() && ends_with_backup_suffix(raw_leaf) {
        1.0
    } else {
        0.0
    };
    let any_backup_seg = if cp.raw_segments.iter().any(|rs| ends_with_backup_suffix(rs)) {
        1.0
    } else {
        0.0
    };

    let leaf_is_unreal_saved = if leaf == "saved" { 1.0 } else { 0.0 };
    let leaf_is_engine_dir = if leaf.ends_with("_data") || UNITY_OR_ENGINE_DIR_EXACT.contains(&leaf) {
        1.0
    } else {
        0.0
    };

    let wrap = if is_wrapper_root_canon(cp) { 1.0 } else { 0.0 };
    let emu = if is_emulator_root_canon(cp) { 1.0 } else { 0.0 };
    let danger = if is_dangerous_root_canon(cp) { 1.0 } else { 0.0 };
    let nongame = if is_nongame_app_dir(cp) { 1.0 } else { 0.0 };

    let slug_ref = ctx.slug.as_deref();
    let overlap = slug_path_overlap(slug_ref, &cp.segments, cp.root_kind);
    let s_len = slug_ref.filter(|s| !s.is_empty()).map(|s| s.len() as f32).unwrap_or(f32::NAN);
    let s_susp = is_suspicious_slug(slug_ref);

    [
        p_text,
        cp.root_kind as f32,
        if cp.is_wine_prefix { 1.0 } else { 0.0 },
        ctx.os_kind as f32,
        cp.segments.len() as f32,
        cp.canonical_str.chars().count() as f32,
        leaf.chars().count() as f32,
        leaf_is_id,
        has_id_in_path,
        leaf_save_exact,
        leaf_save_sub,
        any_save_seg,
        leaf_neg_exact,
        any_neg_seg,
        leaf_backup_suffix,
        any_backup_seg,
        leaf_is_unreal_saved,
        leaf_is_engine_dir,
        wrap,
        emu,
        danger,
        overlap,
        s_len,
        s_susp,
        ctx.catalog_confidence,
        ctx.is_catalog_exact,
        ctx.source_kind,
        ctx.num_candidates,
        ctx.candidate_rank,
        nongame,
    ]
}

#[derive(Debug, Clone)]
pub struct DiskFeatures {
    pub values: [f32; DISK_FEATURE_COUNT],
    pub top_files: usize,
    pub files: usize,
    pub subdirs: usize,
    pub total_bytes: u64,
    pub leaf_is_save_named: bool,
    pub summary_tags: Vec<String>,
}

/// Fast bounded disk scan matching Hoard's `scoring.rs` / `junkdirs.rs` budgets.
pub fn scan_disk_features(dir: &Path, correlation_hits: u32) -> Option<DiskFeatures> {
    if !dir.is_dir() {
        return None;
    }
    let read = fs::read_dir(dir).ok()?;
    let now = SystemTime::now();
    let recent_window = Duration::from_secs(180 * 86_400);

    let mut files = 0usize;
    let mut subdirs = 0usize;
    let mut sub_files = 0usize;
    let mut strong = 0usize;
    let mut strong_sub = 0usize;
    let mut weak = 0usize;
    let mut noisy = 0usize;
    let mut images = 0usize;
    let mut payload = 0usize;
    let mut sizes: Vec<u64> = Vec::new();
    let mut newest: Option<SystemTime> = None;
    let mut unknown_recent: HashMap<String, usize> = HashMap::new();
    let mut child_dirs: HashSet<String> = HashSet::new();
    let mut child_files: HashSet<String> = HashSet::new();

    let mut junk_files = 0usize;
    let mut child_dir_paths: Vec<std::path::PathBuf> = Vec::new();
    let mut sub_budget = 512usize;

    for entry in read.flatten().take(1024) {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let name_os = entry.file_name();
        let name_low = name_os.to_string_lossy().to_lowercase();
        if ft.is_dir() {
            subdirs += 1;
            child_dirs.insert(name_low);
            let sub_path = entry.path();
            if child_dir_paths.len() < 16 {
                child_dir_paths.push(sub_path.clone());
            }
            // Depth 1..2 bounded peek for nested save slots (openttd/save/autosave, REPO/saves/slot_N,
            // saves/profiles/slot1/*.sav, Minecraft saves/World1/region/*.mca)
            if sub_budget > 0 {
                if let Ok(sub_read) = fs::read_dir(&sub_path) {
                    for se in sub_read.flatten().take(128) {
                        if sub_budget == 0 {
                            break;
                        }
                        let Ok(sft) = se.file_type() else { continue };
                        if sft.is_symlink() {
                            continue;
                        }
                        if sft.is_dir() {
                            if let Ok(sub2) = fs::read_dir(se.path()) {
                                for s2 in sub2.flatten().take(64) {
                                    if sub_budget == 0 {
                                        break;
                                    }
                                    if !s2.file_type().is_ok_and(|t| t.is_file()) {
                                        continue;
                                    }
                                    sub_budget -= 1;
                                    sub_files += 1;
                                    let s2_low = s2.file_name().to_string_lossy().to_lowercase();
                                    if let Ok(meta) = s2.metadata() {
                                        sizes.push(meta.len());
                                        if let Ok(mt) = meta.modified() {
                                            if newest.is_none_or(|cur| mt > cur) {
                                                newest = Some(mt);
                                            }
                                            let is_recent = now
                                                .duration_since(mt)
                                                .map(|d| d <= recent_window)
                                                .unwrap_or(true);
                                            if let Some((_, ext)) = s2_low.rsplit_once('.') {
                                                if STRONG_EXTS.contains(&ext) {
                                                    strong_sub += 1;
                                                } else if WEAK_EXTS.contains(&ext) {
                                                    weak += 1;
                                                } else if NOISY_EXTS.contains(&ext) {
                                                    noisy += 1;
                                                } else if IMAGE_EXTS.contains(&ext) {
                                                    images += 1;
                                                } else if JUNK_EXTS.contains(&ext) {
                                                    junk_files += 1;
                                                } else if !PAYLOAD_EXTS.contains(&ext) && is_recent && ext.len() <= 10 {
                                                    *unknown_recent.entry(ext.to_string()).or_default() += 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        } else if sft.is_file() {
                            sub_budget -= 1;
                            sub_files += 1;
                            let sp = se.path();
                            let sname_low = se.file_name().to_string_lossy().to_lowercase();
                            if let Ok(meta) = se.metadata() {
                                sizes.push(meta.len());
                                if let Ok(mt) = meta.modified() {
                                    if newest.is_none_or(|cur| mt > cur) {
                                        newest = Some(mt);
                                    }
                                    let is_recent = now
                                        .duration_since(mt)
                                        .map(|d| d <= recent_window)
                                        .unwrap_or(true);
                                    if let Some((_, ext)) = sname_low.rsplit_once('.') {
                                        if STRONG_EXTS.contains(&ext) {
                                            strong_sub += 1;
                                        } else if WEAK_EXTS.contains(&ext) {
                                            weak += 1;
                                        } else if NOISY_EXTS.contains(&ext) {
                                            noisy += 1;
                                        } else if IMAGE_EXTS.contains(&ext) {
                                            images += 1;
                                        } else if JUNK_EXTS.contains(&ext) {
                                            junk_files += 1;
                                        } else if !PAYLOAD_EXTS.contains(&ext) && is_recent && ext.len() <= 10 {
                                            *unknown_recent.entry(ext.to_string()).or_default() += 1;
                                        }
                                    }
                                }
                            } else if let Some(ext) = sp.extension().and_then(|e| e.to_str()) {
                                if STRONG_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
                                    strong_sub += 1;
                                }
                            }
                        }
                    }
                }
            }
        } else if ft.is_file() {
            files += 1;
            child_files.insert(name_low.clone());
            if let Ok(meta) = entry.metadata() {
                sizes.push(meta.len());
                if let Ok(mt) = meta.modified() {
                    if newest.is_none_or(|cur| mt > cur) {
                        newest = Some(mt);
                    }
                    let is_recent = now
                        .duration_since(mt)
                        .map(|d| d <= recent_window)
                        .unwrap_or(true);
                    if let Some((_, ext)) = name_low.rsplit_once('.') {
                        if STRONG_EXTS.contains(&ext) {
                            strong += 1;
                        } else if WEAK_EXTS.contains(&ext) {
                            weak += 1;
                        } else if NOISY_EXTS.contains(&ext) {
                            noisy += 1;
                        } else if IMAGE_EXTS.contains(&ext) {
                            images += 1;
                        } else if PAYLOAD_EXTS.contains(&ext) {
                            payload += 1;
                        } else if JUNK_EXTS.contains(&ext) {
                            junk_files += 1;
                        } else if is_recent && ext.len() <= 10 {
                            *unknown_recent.entry(ext.to_string()).or_default() += 1;
                        }
                    }
                }
            }
        }
    }

    let eff_files = files + sub_files;
    let total_bytes: u64 = sizes.iter().copied().sum();
    sizes.sort_unstable();
    let med_bytes = if sizes.is_empty() {
        0.0f64
    } else {
        sizes[sizes.len() / 2] as f64
    };

    let leaf_raw = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let leaf_low = leaf_raw.to_lowercase();
    let leaf_norm = normalize_sep_name(&leaf_low);
    let leaf_is_save_named = SAVE_EXACT_VOCAB.contains(&leaf_low.as_str())
        || SAVE_EXACT_VOCAB.contains(&leaf_norm.as_str())
        || SAVE_SUB_TOKENS.iter().any(|t| leaf_norm.contains(t));

    // Only let unknown extensions trigger `has_strong_rot` when the folder itself is save-named,
    // so driver shader caches or sync apps under AppData\Local do not trip homogeneous-ext.
    let is_empty = if eff_files == 0 && subdirs == 0 { 1.0 } else { 0.0 };
    let strong_total = strong + strong_sub;
    let unk_dom = unknown_recent.values().copied().max().unwrap_or(0);
    let unk_qualifies = leaf_is_save_named && unk_dom >= 3;
    let has_strong_rot = if strong_total >= 3 || unk_qualifies { 1.0 } else { 0.0 };
    let noisy_only = if eff_files > 0 && (noisy + junk_files) == eff_files && strong_total == 0 && weak == 0 { 1.0 } else { 0.0 };
    let images_only = if eff_files > 0 && images == eff_files && strong_total == 0 { 1.0 } else { 0.0 };

    // Detect a game container holding a populated dedicated save subfolder
    // (e.g. `My Games\Fallout4` with `Saves\`, or `AppData\Local\HumanitZ` with `Saved\SaveGames\`).
    let mut has_save_subdir = 0.0f32;
    if !leaf_is_save_named {
        for sub_p in &child_dir_paths {
            let sn = sub_p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let sn_norm = normalize_sep_name(&sn);
            let sub_non_empty = fs::read_dir(sub_p)
                .ok()
                .is_some_and(|mut r| r.next().is_some());
            if !sub_non_empty {
                continue;
            }
            if (SAVE_EXACT_VOCAB.contains(&sn.as_str())
                || SAVE_EXACT_VOCAB.contains(&sn_norm.as_str())
                || matches!(sn.as_str(), "memcards" | "gamesaves" | "worlds" | "worlds_local" | "playerprofiles"))
                && !ends_with_backup_suffix(&sn)
            {
                has_save_subdir = 1.0;
                break;
            }
            if sn == "saved" && sub_p.join("SaveGames").is_dir() {
                has_save_subdir = 1.0;
                break;
            }
            // Catch `<Game>/<uid>/Saves` layouts (e.g. Plan B: Terraform, Jurassic World Evolution 3).
            if is_steam64(&sn) || is_uuid_or_hex(&sn) || is_pure_num_5(&sn) {
                if let Ok(uid_read) = fs::read_dir(sub_p) {
                    for ue in uid_read.flatten().take(16) {
                        if !ue.file_type().is_ok_and(|t| t.is_dir()) {
                            continue;
                        }
                        let un = ue.file_name().to_string_lossy().to_lowercase();
                        let un_norm = normalize_sep_name(&un);
                        if (SAVE_EXACT_VOCAB.contains(&un.as_str())
                            || SAVE_EXACT_VOCAB.contains(&un_norm.as_str())
                            || matches!(un.as_str(), "gamesaves" | "worlds" | "worlds_local"))
                            && !ends_with_backup_suffix(&un)
                            && fs::read_dir(ue.path()).ok().is_some_and(|mut r| r.next().is_some())
                        {
                            has_save_subdir = 1.0;
                            break;
                        }
                    }
                }
                if has_save_subdir > 0.5 {
                    break;
                }
            }
        }
    }

    let mut has_install = 0.0f32;
    let is_setup_dir = |cf: &HashSet<String>| {
        (cf.contains("setup.exe") || cf.contains("install.exe") || cf.contains("installer.exe"))
            && cf.iter().any(|n| {
                n.rsplit_once('.').is_some_and(|(_, e)| {
                    matches!(e, "bin" | "7z" | "rar" | "msi" | "cab")
                })
            })
    };
    if child_dirs.contains("drive_c")
        && (child_dirs.contains("dosdevices") || child_files.contains("system.reg") || child_files.contains("user.reg"))
    {
        has_install = 1.0;
    }
    if is_setup_dir(&child_files)
        || INSTALL_MARKERS.iter().any(|m| child_files.contains(*m))
        || child_dirs.iter().any(|d| d.ends_with("_data"))
        || (leaf_low.ends_with("_data")
            && (child_dirs.contains("managed")
                || child_files.contains("globalgamemanagers")
                || child_files.contains("resources.assets")
                || child_files.contains("data.unity3d")))
        || (child_dirs.contains("engine") && dir.join("Engine").join("Binaries").is_dir())
        || (child_dirs.contains("content") && dir.join("Content").join("Paks").is_dir())
        || payload >= 2
    {
        has_install = 1.0;
    }
    // Repack wrapper one level above the game directory: install markers inside an immediate child.
    if has_install < 0.5 {
        for cp_sub in &child_dir_paths {
            if let Ok(sr) = fs::read_dir(cp_sub) {
                let mut scf: HashSet<String> = HashSet::new();
                let mut scd: HashSet<String> = HashSet::new();
                for e in sr.flatten().take(128) {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        scd.insert(n);
                    } else if e.file_type().is_ok_and(|t| t.is_file()) {
                        scf.insert(n);
                    }
                }
                if is_setup_dir(&scf)
                    || INSTALL_MARKERS.iter().any(|m| !m.starts_with("unins") && scf.contains(*m))
                    || scd.iter().any(|d| d.ends_with("_data"))
                    || cp_sub.join("Engine").join("Binaries").is_dir()
                    || cp_sub.join("Content").join("Paks").is_dir()
                {
                    has_install = 1.0;
                    break;
                }
            }
        }
    }

    let unreal_no_saves = if leaf_low == "saved"
        && (child_dirs.contains("config") || child_dirs.contains("logs"))
        && !child_dirs.contains("savegames")
    {
        1.0
    } else {
        0.0
    };

    let mut has_better_sibling = 0.0f32;
    if ["mods", "workshop", "shadercache", "dx12cache"]
        .iter()
        .any(|d| child_dirs.contains(*d))
    {
        has_better_sibling = 1.0;
    }
    if ends_with_backup_suffix(leaf_raw) {
        if let Some(parent) = dir.parent() {
            if let Ok(sibs) = fs::read_dir(parent) {
                for sib in sibs.flatten() {
                    if sib.file_type().is_ok_and(|t| t.is_dir()) {
                        let sn = sib.file_name().to_string_lossy().to_string();
                        if sn != leaf_raw && !ends_with_backup_suffix(&sn) {
                            let prefix_len = sn.len().min(4);
                            if prefix_len >= 3
                                && leaf_low.starts_with(&sn.to_lowercase()[..prefix_len])
                            {
                                has_better_sibling = 1.0;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let age_days = newest
        .and_then(|mt| now.duration_since(mt).ok())
        .map(|d| d.as_secs_f64() / 86_400.0)
        .unwrap_or(999.0);

    let mut tags = Vec::new();
    if is_empty > 0.5 {
        tags.push("empty".into());
    }
    if strong_total > 0 {
        tags.push(format!("{strong_total} strong-ext"));
    }
    if unk_qualifies {
        tags.push(format!("{unk_dom} homogeneous-ext"));
    }
    if has_save_subdir > 0.5 {
        tags.push("has-save-subdir".into());
    }
    if noisy_only > 0.5 {
        tags.push("noisy-only".into());
    }
    if images_only > 0.5 {
        tags.push("images-only".into());
    }
    if has_install > 0.5 {
        tags.push("install/payload".into());
    }
    if unreal_no_saves > 0.5 {
        tags.push("unreal-saved-no-savegames".into());
    }
    if has_better_sibling > 0.5 {
        tags.push("better-sibling/foreign".into());
    }
    if correlation_hits > 0 {
        tags.push(format!("corr={correlation_hits}"));
    }

    let values = [
        1.0,
        is_empty,
        (eff_files as f64).ln_1p() as f32,
        (subdirs as f64).ln_1p() as f32,
        (total_bytes as f64).ln_1p() as f32,
        med_bytes.ln_1p() as f32,
        strong_total as f32 / eff_files.max(1) as f32,
        has_strong_rot,
        weak as f32 / eff_files.max(1) as f32,
        noisy_only,
        images_only,
        has_install,
        age_days.ln_1p() as f32,
        unreal_no_saves,
        has_better_sibling,
        (correlation_hits as f64).ln_1p() as f32,
        has_save_subdir,
    ];

    Some(DiskFeatures {
        values,
        top_files: files,
        files: eff_files,
        subdirs,
        total_bytes,
        leaf_is_save_named,
        summary_tags: tags,
    })
}

pub fn host_os_kind() -> u8 {
    if cfg!(target_os = "windows") {
        OS_WINDOWS
    } else if cfg!(target_os = "macos") {
        OS_MACOS
    } else if cfg!(target_os = "linux") {
        OS_LINUX
    } else {
        OS_UNKNOWN
    }
}
