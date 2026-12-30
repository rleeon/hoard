//! Path normalization, FNV-1a signed feature hashing, route features, and disk scanning.
//! Kept in lockstep with `saves/features.py`.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub const NUM_HASH_BUCKETS: usize = 16384;
pub const FEATURE_SCHEMA_VERSION: u32 = 4;
/// The same features plus the mark of the file names (`names`), last in the full vector.
/// Its own number, so the channel never hands such a model to a Hoard that cannot open it.
pub const NAMES_SCHEMA_VERSION: u32 = FEATURE_SCHEMA_VERSION + 1;
pub const ROUTE_FEATURE_COUNT: usize = 32;
pub const DISK_FEATURE_COUNT: usize = 20;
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
    "save",
    "saves",
    "savegame",
    "savegames",
    "save games",
    "save_games",
    "savedata",
    "save data",
    "save_data",
    "savefile",
    "savefiles",
    "autosave",
    "autosaves",
    "quicksave",
    "quicksaves",
    "remote",
    "sauvegarde",
    "sauvegardes",
    "speichern",
    "spielstand",
    "spielstaende",
    "partida",
    "partidas",
    "guardado",
    "guardados",
    "salvataggi",
    "salvataggio",
    "сохранения",
    "セーブ",
    "存档",
];

const SAVE_SUB_TOKENS: &[&str] = &[
    "save",
    "slot",
    "profile",
    "remote",
    "savedata",
    "partida",
    "sauvegarde",
    "spielstand",
];

const NEG_EXACT_VOCAB: &[&str] = &[
    "config",
    "configs",
    "configuration",
    "settings",
    "setting",
    "preferences",
    "prefs",
    "cache",
    "caches",
    "cacheddata",
    "shadercache",
    "shadercachedb",
    "shaders",
    "shadercompiler",
    "dx12cache",
    "dxcache",
    "d3dcache",
    "d3dscache",
    "dxil",
    "dxbc",
    "pipelinecache",
    "psocache",
    "derivedatacache",
    "ddc",
    "gpucache",
    "glcache",
    "vulkancache",
    "nvidiacache",
    "webcache",
    "mediacache",
    "code cache",
    "temp",
    "tmp",
    "logs",
    "log",
    "crashes",
    "crashdumps",
    "crashpad",
    "crashreports",
    "telemetry",
    "analytics",
    "screenshots",
    "screenshot",
    "videos",
    "replays",
    "recordings",
    "mods",
    "mod",
    "modding",
    "workshop",
    "addons",
    "addon",
    "plugins",
    "redist",
    "_commonredist",
    "directx",
    "vcredist",
    "dotnet",
    "support",
    "binaries",
    "engine",
    "content",
    "paks",
    "assets",
    "movies",
    "audio",
    "sound",
    "uninstall",
    "installer",
    "setup",
    "updates",
    "patch",
    "patches",
    "downloads",
    "minimap",
    "minimaps",
    "thumbnails",
    "thumbs",
    "portraits",
    "avatars",
    "icons",
    "persistentdownloaddir",
    "crashreportclient",
    "shaderprecomp",
    "webdata",
    "libraries",
    "resourcepacks",
    "shaderpacks",
    "texturepacks",
    "datapacks",
    "versions",
    "webstorage",
    "localstorage",
    "sessionstorage",
    "blobstorage",
    "indexeddb",
    "serviceworker",
    "lootprelude",
    "metadb",
    "aclib",
    "f4se",
    "skse",
];

const UNITY_OR_ENGINE_DIR_EXACT: &[&str] = &[
    "managed",
    "streamingassets",
    "paks",
    "binaries",
    "win64",
    "win32",
    "linux64",
    "engine",
    "content",
    "il2cpp_data",
    "monobleedingedge",
];

const WRAPPER_CONTAINERS: &[&str] = &[
    "gse saves",
    "goldberg steamemu saves",
    "goldberg uplayemu saves",
    "uplayemu",
    "smartsteamemu",
    "skidrow",
    "flt",
    "ali",
    "codex",
    "rune",
    "tenoke",
    "empress",
    "onlinefix",
    "cpy_saves",
    "3dmgame",
    "rld!",
    "steamemu",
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
    "games",
    "juegos",
    "steamlibrary",
    "steamapps",
    "common",
    "epic games",
    "gog games",
    "xboxgames",
    "repacks",
    "emulators",
    "roms",
    "appdata",
    "users",
    "userdata",
    "compatdata",
    "pfx",
    "drive_c",
    "wine",
    ".local",
    ".var",
];

const SUSPICIOUS_SLUGS: &[&str] = &[
    "settings",
    "config",
    "cache",
    "temp",
    "tmp",
    "logs",
    "log",
    "data",
    "saved",
    "save",
    "saves",
    "backup",
    "backups",
    "wine",
    "pfx",
    "drive-c",
    "dev-hdd0",
    "ux0",
    "steamemu",
    "codex",
    "rune",
    "tenoke",
    "gse",
    "gse-saves",
    "wbasdk",
    "naninoveldata",
    "dialogic",
    "b1",
    "game",
    "games",
    "bin",
    "binaries",
    "windows",
    "users",
    "appdata",
    "documents",
    "desktop",
    "downloads",
    "videos",
    "music",
    "pictures",
    "steam",
    "common",
    "defaultcompany",
];

const DOCUMENTS_LOCALIZED: &[&str] = &[
    "documents",
    "my documents",
    "documentos",
    "dokumente",
    "documenti",
    "documenten",
    "dokumenty",
    "mes documents",
    "документы",
    "dokumentumok",
    "dokumenter",
    "asiakirjat",
    "belgeler",
];

const SAVED_GAMES_LOCALIZED: &[&str] = &[
    "saved games",
    "juegos guardados",
    "gespeicherte spiele",
    "parties enregistrées",
    "partite salvate",
    "opgeslagen spellen",
    "zapisane gry",
];

const MEDIA_FOLDERS: &[&str] = &[
    "desktop",
    "downloads",
    "videos",
    "music",
    "pictures",
    "onedrive",
];

/// Brand-free OS and browser internal directory names; app and vendor names live in training data.
const OS_STRUCTURAL_DIRS: &[&str] = &[
    "trash",
    "keyrings",
    "fonts",
    "icons",
    "icc",
    "fontconfig",
    "gvfs",
    "gvfsmetadata",
    "dconf",
    "systemd",
    "virtualstore",
    "connecteddevicesplatform",
    "peerdistrepub",
    "placeholdertilelogofolder",
    "gamedvr",
    "localstorage",
    "mediakeys",
    "kservices5",
    "kio",
    "addressbook",
    "packages",
    "programs",
    "userdata",
];

const NONGAME_ANYWHERE_SEGS: &[&str] = &[
    "ebwebview",
    "subresourcefilter",
    "unindexedrules",
    "indexedrules",
    "wasmttsengine",
    "pkimetadata",
    "gamedvr",
    "microsoftwindowsclientcbs",
    "dxvk",
    "dxvknvapi",
    "vkd3d",
    "treesitter",
    "localstorage",
    "mediakeys",
    "codecache",
    "gpucache",
    "indexeddb",
    "serviceworker",
    "trash",
    "addressbook",
    // Chromium/Electron profile internals: every desktop app built on a browser engine
    // carries them, and `segmentation_platform/ukm_db` was TRACKed on a real Mac (15-12-2026).
    "segmentationplatform",
    "crashpad",
    "sessionstorage",
    "blobstorage",
    "shareddictionary",
    "dawncache",
    "dawngraphitecache",
    "dawnwebgpucache",
    "graphitedawncache",
    "grshadercache",
    "sharedprotodb",
    "optimizationguidepredictionmodels",
    "localextensionsettings",
];

const DEV_RUNTIME_SEGS: &[&str] = &[
    "runtime",
    "runtimes",
    "dxvk",
    "dxvknvapi",
    "vkd3d",
    "dgvoodoo2",
    "p7zip",
    "innoextract",
    "ebwebview",
    "webview2",
    "subresourcefilter",
    "unindexedrules",
    "indexedrules",
    "wasmttsengine",
    "pkimetadata",
    "treesitter",
    "thirdparty",
    "sitepackages",
    "nodemodules",
    "include",
    "bin",
    "sbin",
    "libexec",
    "tools",
    "terminal",
    "serve",
    "gamedvr",
    "d3d12",
    "d3d11",
    "src",
    "cmd",
    "pkg",
    "dist",
    "target",
    "cmake",
    "imgui",
    "glfw",
    "search",
    "index",
];

const NONGAME_APP_SUFFIXES: &[&str] = &[
    "updater",
    "installer",
    "launcher",
    "sdk",
    "installmanager",
    "helper",
    "cli",
    "webview2",
];

const DEV_CODE_EXTS: &[&str] = &[
    "rs", "py", "pyc", "pyo", "whl", "js", "mjs", "cjs", "ts", "tsx", "jsx", "c", "cc", "cpp",
    "cxx", "h", "hh", "hpp", "go", "java", "class", "jar", "cs", "swift", "kt", "rb", "php", "md",
    "rst", "toml", "yaml", "yml", "css", "scss", "html", "htm", "svg", "wasm", "woff", "woff2",
    "ttf", "otf", "eot", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "o", "a", "lib",
    "obj", "so", "dll", "dylib", "exe", "pdb", "cmake", "gradle", "sln", "csproj", "vcxproj",
];

/// Save-only extensions gathered from Ludusavi templates and common emulators.
const STRONG_EXTS: &[&str] = &[
    "sav", "save", "sl2", "ess", "dsav", "fos", "f4se", "skse", "rpgsave", "rvdata2", "rvdata",
    "rxdata", "rmmzsave", "lsd", "ksd", "es3", "lsv", "sfs", "fmf", "sol", "eu4", "ck3", "hoi4",
    "v3", "wld", "plr", "srm", "mcr", "mcd", "ps2", "gci", "dsv", "eep", "fla", "sra", "mpk",
    "vmu",
];
/// Database and engine save extensions that need corroboration or a save-like path.
const WEAK_EXTS: &[&str] = &[
    "dat",
    "bin",
    "profile",
    "db",
    "sqlite",
    "sqlite3",
    "data",
    "bytes",
    "gam",
    "sv",
    "state",
    "craft",
    "mca",
    "persistent",
];
const NOISY_EXTS: &[&str] = &["json", "xml", "ini", "cfg", "log", "txt"];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp"];
const PAYLOAD_EXTS: &[&str] = &[
    "exe", "dll", "so", "dylib", "pak", "pak2", "ucas", "utoc", "msi", "cab", "pdb", "rpa", "vpk",
    "bsa", "ba2", "pck",
];
/// Extensions excluded from the homogeneous-recent-extension heuristic.
const JUNK_EXTS: &[&str] = &[
    "tmp", "temp", "bak", "old", "dmp", "mdmp", "crash", "cache", "lock", "lck", "vdf", "manifest",
    "url", "lnk", "bat", "cmd", "sh", "ps1", "reg", "db-wal", "db-shm", "dxil", "dxbc", "pso",
    "spv",
];
const GENERIC_PATH_SEGS: &[&str] = &[
    "saved",
    "saves",
    "save",
    "savegame",
    "savegames",
    "savedata",
    "remote",
    "games",
    "game",
    "steam",
    "local",
    "roaming",
    "locallow",
    "appdata",
    "documents",
    "mygames",
    "savedgames",
    "config",
    "cache",
    "backup",
    "backups",
    "profile",
    "profiles",
    "players",
    "storage",
    "users",
    "user",
    "common",
    "steamapps",
    "windows",
    "linux",
    "macos",
    "public",
    "default",
    "data",
    "files",
    "slots",
    "slot",
    "autosave",
    "steamcloud",
    "win64",
];
const INSTALL_MARKERS: &[&str] = &[
    "unityplayer.dll",
    "unityplayer.so",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    "steam_api.dll",
    "steam_api64.dll",
    "libsteam_api.so",
    "unins000.exe",
    "unins000.dat",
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
                off = if low_parts
                    .get(1)
                    .is_some_and(|s| DOCUMENTS_LOCALIZED.contains(&s.as_str()))
                {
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
        } else if SAVED_GAMES_LOCALIZED.contains(&rest_low[0].as_str()) {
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
        } else if rest_low[0] == ".var"
            && rest_low.get(1).is_some_and(|s| s == "app")
            && rest_low.len() >= 5
            && !rest_low[2].starts_with("org.gnome.")
            && !rest_low[2].starts_with("org.kde.")
            && !rest_low[2].starts_with("org.freedesktop.")
            && matches!(rest_low[3].as_str(), "data" | "config")
        {
            root_kind = if rest_low[3] == "data" {
                ROOT_XDGDATA
            } else {
                ROOT_XDGCONFIG
            };
            rest_raw = rest_raw[4..].to_vec();
            rest_low = rest_low[4..].to_vec();
        } else if rest_low[0] == "library"
            && rest_low.get(1).is_some_and(|s| s == "application support")
        {
            root_kind = ROOT_MACAPPSUPPORT;
            rest_raw = rest_raw[2..].to_vec();
            rest_low = rest_low[2..].to_vec();
        } else if rest_low[0] == "library"
            && rest_low.get(1).is_some_and(|s| s == "containers")
            && rest_low.len() >= 6
            && !rest_low[2].starts_with("com.apple.")
            && rest_low[3] == "data"
            && rest_low[4] == "library"
            && rest_low[5] == "application support"
        {
            root_kind = ROOT_MACAPPSUPPORT;
            rest_raw = rest_raw[6..].to_vec();
            rest_low = rest_low[6..].to_vec();
        } else if rest_low[0] == "library"
            && rest_low.get(1).is_some_and(|s| {
                matches!(
                    s.as_str(),
                    "caches" | "saved application state" | "logs" | "keychains"
                )
            })
        {
            root_kind = ROOT_SYSTEM_TEMP;
            rest_raw = rest_raw[1..].to_vec();
            rest_low = rest_low[1..].to_vec();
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
            "<uid>" | "<steamid>" | "<steamid64>" | "<steamid3>" | "<storeuserid>" | "*" => {
                "<uid>".to_string()
            }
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
        for w in seg.split(|c: char| {
            !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '<' || c == '>')
        }) {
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
    if matches!(
        leaf,
        "pfx" | "compatdata" | "drive_c" | "wine" | "steamapps" | "common"
    ) {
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
            [s] if matches!(s.as_str(), "onedrive" | ".local" | ".var" | ".steam" | "games")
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
        && ((cp.segments.len() == 1
            && matches!(cp.segments[0].as_str(), "renpy" | "godot" | "love"))
            || matches!(cp.segments.as_slice(), [a, b] if a == "godot" && b == "app_userdata"))
    {
        return true;
    }
    if cp.root_kind == ROOT_LOCALLOW && cp.segments.len() == 1 && cp.segments[0] == "defaultcompany"
    {
        return true;
    }
    if cp.root_kind == ROOT_XDGDATA
        && ((cp.segments.len() == 1
            && matches!(cp.segments[0].as_str(), "renpy" | "godot" | "love"))
            || matches!(cp.segments.as_slice(), [a, b] if a == "godot" && b == "app_userdata"))
    {
        return true;
    }
    if is_engine_userdata_root(cp) {
        return true;
    }
    if cp.root_kind == ROOT_USER_MEDIA && cp.segments.len() <= 1 {
        return true;
    }
    false
}

/// OS-specific internal system directories that never hold user game saves.
/// Scoped by `os_kind` and path root so Windows, Linux, and macOS rules never collide.
pub fn is_os_internal_dir(cp: &CanonicalPath, os_kind: u8) -> bool {
    let win_ctx = os_kind == OS_WINDOWS
        || cp.is_wine_prefix
        || matches!(
            cp.root_kind,
            ROOT_LOCALAPPDATA | ROOT_APPDATA | ROOT_LOCALLOW | ROOT_PROGRAMDATA
        );
    if win_ctx {
        const WIN_MS_INTERNALS: &[&str] = &[
            "windows",
            "vault",
            "credentials",
            "protect",
            "cryptneturlcache",
            "systemcertificates",
            "windowsapps",
            "clrsecurityconfig",
        ];
        if cp
            .segments
            .windows(2)
            .any(|w| w[0] == "microsoft" && WIN_MS_INTERNALS.contains(&w[1].as_str()))
        {
            return true;
        }
    }

    let mac_ctx = os_kind == OS_MACOS || cp.root_kind == ROOT_MACAPPSUPPORT;
    if mac_ctx {
        if cp.segments.iter().any(|s| s.starts_with("com.apple.")) {
            return true;
        }
        const MAC_SYS_DIRS: &[&str] = &[
            "mobilesync",
            "clouddocs",
            "callhistorydb",
            "callhistorytransactions",
            "addressbook",
            "knowledge",
            "dock",
            "crashreporter",
            "diagnosticreports",
            "saved application state",
            "keychains",
            "syncservices",
            "fileprovider",
            "differentialprivacy",
            "biome",
            "homekit",
            "icloud",
            "spotlight",
            "launchpad",
            "application scripts",
            "group containers",
            "coredata",
            "assistant",
            "ubiquity",
            "bird",
            "animoji",
            "corespeech",
            "geoservices",
            "passkit",
            "siri",
            "screentime",
        ];
        if cp.root_kind == ROOT_MACAPPSUPPORT
            && cp
                .segments
                .first()
                .is_some_and(|s| MAC_SYS_DIRS.contains(&s.as_str()))
        {
            return true;
        }
    }

    let linux_native = (os_kind == OS_LINUX
        || matches!(cp.root_kind, ROOT_XDGCONFIG | ROOT_XDGDATA))
        && !cp.is_wine_prefix;
    if linux_native {
        const LINUX_SYS_DIRS: &[&str] = &[
            "pulse",
            "pipewire",
            "systemd",
            "dconf",
            "ibus",
            "fcitx",
            "fcitx5",
            "fontconfig",
            "gtk-3.0",
            "gtk-4.0",
            "qt5ct",
            "qt6ct",
            "kdedefaults",
            "kxmlgui5",
            "plasma",
            "xorg",
            "autostart",
            "environment.d",
            "menus",
            "mime",
            "applications",
            "icons",
            "themes",
            "color-schemes",
            "backgrounds",
            "gvfs-metadata",
            "keyrings",
            "kwalletd",
            "baloo",
            "akonadi",
            "tracker3",
            "orca",
            "speech-dispatcher",
            "xdg-desktop-portal",
            "wayland",
            "hypr",
            "sway",
            "waybar",
            "rofi",
            "fish",
            "zsh",
            "bash",
            "procps",
            "glib-2.0",
            "gconf",
            "gnome-shell",
            "nautilus",
            "konsole",
            "kate",
        ];
        if matches!(cp.root_kind, ROOT_XDGCONFIG | ROOT_XDGDATA)
            && cp
                .segments
                .first()
                .is_some_and(|s| LINUX_SYS_DIRS.contains(&s.as_str()))
        {
            return true;
        }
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
    if OS_STRUCTURAL_DIRS.contains(&norm.as_str())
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
    if matches!(
        cp.root_kind,
        ROOT_XDGDATA | ROOT_XDGCONFIG | ROOT_LOCALAPPDATA | ROOT_APPDATA
    ) && (leaf.ends_with(".py")
        || leaf.ends_with(".sh")
        || leaf.ends_with(".js")
        || leaf.ends_with(".ts")
        || leaf.ends_with(".rb")
        || leaf.ends_with(".pl")
        || leaf.ends_with(".exe"))
    {
        return true;
    }
    if NONGAME_APP_SUFFIXES.iter().any(|suf| norm.ends_with(suf)) && cp.segments.len() <= 2 {
        return true;
    }
    for seg in &cp.segments {
        let sn = normalize_sep_name(seg);
        if NONGAME_ANYWHERE_SEGS.contains(&sn.as_str()) || sn.ends_with("webview2") {
            return true;
        }
    }
    false
}

pub fn is_version_segment(seg: &str) -> bool {
    let s = seg.trim().to_lowercase();
    if s.is_empty() || s.len() > 24 || s.contains(' ') || s.starts_with('<') {
        return false;
    }
    let bytes = s.as_bytes();
    let starts_v = bytes.len() >= 2 && bytes[0] == b'v' && bytes[1].is_ascii_digit();
    let mut body = if starts_v { &s[1..] } else { &s[..] };
    let mut has_hash_tail = false;
    if let Some((head, tail)) = body.split_once('_') {
        if tail.len() >= 6 && tail.bytes().all(|b| b.is_ascii_hexdigit()) {
            body = head;
            has_hash_tail = true;
        } else {
            return false;
        }
    }
    let parts: Vec<&str> = body.split('.').collect();
    if parts.len() < 2
        || !parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    parts.len() >= 3 || starts_v || has_hash_tail
}

pub fn is_dev_or_runtime_path(cp: &CanonicalPath) -> bool {
    for seg in &cp.segments {
        if is_version_segment(seg) {
            return true;
        }
        let sn = normalize_sep_name(seg);
        if DEV_RUNTIME_SEGS.contains(&sn.as_str()) {
            return true;
        }
    }
    false
}

pub fn effective_dangerous_zone(cp: &CanonicalPath, explicit: f32) -> f32 {
    if !explicit.is_nan() {
        return if explicit > 0.5 { 1.0 } else { 0.0 };
    }
    if matches!(
        cp.root_kind,
        ROOT_GAMEDIR
            | ROOT_PROGFILES
            | ROOT_DOCUMENTS
            | ROOT_HOME
            | ROOT_USER_MEDIA
            | ROOT_SYSTEM_TEMP
    ) {
        1.0
    } else {
        0.0
    }
}

/// The folder an engine keeps every game's user data under: Godot `app_userdata`, Ren'Py,
/// LÖVE, on all three systems. Never a save itself, always worth walking into.
pub fn is_engine_userdata_root(cp: &CanonicalPath) -> bool {
    let engine_base = matches!(
        cp.root_kind,
        ROOT_APPDATA | ROOT_XDGDATA | ROOT_MACAPPSUPPORT
    );
    let segs: Vec<&str> = cp.segments.iter().map(String::as_str).collect();
    (engine_base
        && matches!(
            segs.as_slice(),
            ["renpy" | "godot" | "love"] | ["godot", "app_userdata"]
        ))
        || (cp.root_kind == ROOT_HOME
            && matches!(segs.as_slice(), ["library", "renpy"] | [".renpy"]))
}

/// Godot's editor keeps its own settings beside the games' `app_userdata`
/// (`feature_profiles`, `script_templates`, `export_templates`): the engine's data, not a game's.
pub fn is_engine_editor_dir(cp: &CanonicalPath) -> bool {
    matches!(
        cp.root_kind,
        ROOT_APPDATA | ROOT_XDGDATA | ROOT_XDGCONFIG | ROOT_MACAPPSUPPORT
    ) && cp.segments.len() >= 2
        && cp.segments[0] == "godot"
        && cp.segments[1] != "app_userdata"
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
    pub in_dangerous_zone: f32,  // NaN = auto-infer from root_kind, 0.0 = safe, 1.0 = dangerous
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
            in_dangerous_zone: f32::NAN,
        }
    }
}

pub fn extract_route_tabular_features(
    cp: &CanonicalPath,
    p_text: f32,
    ctx: &CatalogContext,
) -> [f32; ROUTE_FEATURE_COUNT] {
    let leaf = cp.segments.last().map(String::as_str).unwrap_or("");
    let raw_leaf = cp.raw_segments.last().map(String::as_str).unwrap_or("");
    let leaf_norm = normalize_sep_name(leaf);

    let leaf_is_id = if matches!(leaf, "<uid>" | "<guid>" | "<numid>") {
        1.0
    } else {
        0.0
    };
    let has_id_in_path = if cp
        .segments
        .iter()
        .any(|s| matches!(s.as_str(), "<uid>" | "<guid>" | "<numid>"))
    {
        1.0
    } else {
        0.0
    };

    let leaf_save_exact =
        if SAVE_EXACT_VOCAB.contains(&leaf) || SAVE_EXACT_VOCAB.contains(&leaf_norm.as_str()) {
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
    let any_neg_seg = if cp.segments.iter().any(|s| is_cache_or_neg_dir(s)) {
        1.0
    } else {
        0.0
    };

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
    let leaf_is_engine_dir = if leaf.ends_with("_data") || UNITY_OR_ENGINE_DIR_EXACT.contains(&leaf)
    {
        1.0
    } else {
        0.0
    };

    let wrap = if is_wrapper_root_canon(cp) { 1.0 } else { 0.0 };
    let emu = if is_emulator_root_canon(cp) { 1.0 } else { 0.0 };
    let danger = if is_dangerous_root_canon(cp) {
        1.0
    } else {
        0.0
    };
    let nongame = if is_nongame_app_dir(cp) { 1.0 } else { 0.0 };
    let danger_zone = effective_dangerous_zone(cp, ctx.in_dangerous_zone);
    let dev_rt = if is_dev_or_runtime_path(cp) { 1.0 } else { 0.0 };

    let slug_ref = ctx.slug.as_deref();
    let overlap = slug_path_overlap(slug_ref, &cp.segments, cp.root_kind);
    let s_len = slug_ref
        .filter(|s| !s.is_empty())
        .map(|s| s.len() as f32)
        .unwrap_or(f32::NAN);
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
        danger_zone,
        dev_rt,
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
    pub has_unity_log: bool,
    pub has_code_repo_marker: bool,
    pub summary_tags: Vec<String>,
    pub identity: PeekIdentity,
    /// The files the counts were made from, up to two levels down: path below the folder,
    /// and size. Only the model reads them, here in this process.
    pub names: Vec<(String, u64)>,
}

/// Names and ids read out of small text files by the peek, resolved against the catalog by
/// the explorer. `mapped` is the launcher case the peek exists for: a folder named by an
/// opaque id (`launcher/183496491694/saves`) next to a file saying `183496491694=<title>`.
/// `fields` and `appids` come from generic `name`/`title`/`appid` keys and only ever name a
/// folder, never prove it: every app's JSON has a `name`.
#[derive(Debug, Clone, Default)]
pub struct PeekIdentity {
    pub mapped: Vec<String>,
    pub fields: Vec<String>,
    pub appids: Vec<u64>,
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
    let mut names: Vec<(String, u64)> = Vec::new();
    let mut newest: Option<SystemTime> = None;
    let mut unknown_recent: HashMap<String, usize> = HashMap::new();
    let mut child_dirs: HashSet<String> = HashSet::new();
    let mut child_files: HashSet<String> = HashSet::new();

    let mut junk_files = 0usize;
    let mut dev_code_files = 0usize;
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
            child_dirs.insert(name_low.clone());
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
                                        let mid = se.file_name();
                                        let mid = mid.to_string_lossy();
                                        names.push((
                                            format!("{name_low}/{mid}/{s2_low}"),
                                            meta.len(),
                                        ));
                                        if let Ok(mt) = meta.modified() {
                                            if newest.is_none_or(|cur| mt > cur) {
                                                newest = Some(mt);
                                            }
                                            let is_recent = now
                                                .duration_since(mt)
                                                .map(|d| d <= recent_window)
                                                .unwrap_or(true);
                                            if let Some((_, ext)) = s2_low.rsplit_once('.') {
                                                if DEV_CODE_EXTS.contains(&ext) {
                                                    dev_code_files += 1;
                                                }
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
                                                } else if !PAYLOAD_EXTS.contains(&ext)
                                                    && !DEV_CODE_EXTS.contains(&ext)
                                                    && is_recent
                                                    && ext.len() <= 10
                                                {
                                                    *unknown_recent
                                                        .entry(ext.to_string())
                                                        .or_default() += 1;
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
                                names.push((format!("{name_low}/{sname_low}"), meta.len()));
                                if let Ok(mt) = meta.modified() {
                                    if newest.is_none_or(|cur| mt > cur) {
                                        newest = Some(mt);
                                    }
                                    let is_recent = now
                                        .duration_since(mt)
                                        .map(|d| d <= recent_window)
                                        .unwrap_or(true);
                                    if let Some((_, ext)) = sname_low.rsplit_once('.') {
                                        if DEV_CODE_EXTS.contains(&ext) {
                                            dev_code_files += 1;
                                        }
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
                                        } else if !PAYLOAD_EXTS.contains(&ext)
                                            && !DEV_CODE_EXTS.contains(&ext)
                                            && is_recent
                                            && ext.len() <= 10
                                        {
                                            *unknown_recent.entry(ext.to_string()).or_default() +=
                                                1;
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
                names.push((name_low.clone(), meta.len()));
                if let Ok(mt) = meta.modified() {
                    if newest.is_none_or(|cur| mt > cur) {
                        newest = Some(mt);
                    }
                    let is_recent = now
                        .duration_since(mt)
                        .map(|d| d <= recent_window)
                        .unwrap_or(true);
                    if let Some((_, ext)) = name_low.rsplit_once('.') {
                        if DEV_CODE_EXTS.contains(&ext) {
                            dev_code_files += 1;
                        }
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
                        } else if !DEV_CODE_EXTS.contains(&ext) && is_recent && ext.len() <= 10 {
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
    let leaf_is_save_named = segment_is_save_named(leaf_raw);

    // Only let unknown extensions trigger `has_strong_rot` when the folder itself is save-named,
    // so driver shader caches or sync apps under AppData\Local do not trip homogeneous-ext.
    let is_empty = if eff_files == 0 && subdirs == 0 {
        1.0
    } else {
        0.0
    };
    let strong_total = strong + strong_sub;
    let unk_dom = unknown_recent.values().copied().max().unwrap_or(0);
    let unk_qualifies = leaf_is_save_named && unk_dom >= 3;
    let has_strong_rot = if strong_total >= 3 || unk_qualifies {
        1.0
    } else {
        0.0
    };
    let noisy_only =
        if eff_files > 0 && (noisy + junk_files) == eff_files && strong_total == 0 && weak == 0 {
            1.0
        } else {
            0.0
        };
    let images_only = if eff_files > 0 && images == eff_files && strong_total == 0 {
        1.0
    } else {
        0.0
    };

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
                || matches!(
                    sn.as_str(),
                    "memcards" | "gamesaves" | "worlds" | "worlds_local" | "playerprofiles"
                ))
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
                            && fs::read_dir(ue.path())
                                .ok()
                                .is_some_and(|mut r| r.next().is_some())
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
                n.rsplit_once('.')
                    .is_some_and(|(_, e)| matches!(e, "bin" | "7z" | "rar" | "msi" | "cab"))
            })
    };
    if child_dirs.contains("drive_c")
        && (child_dirs.contains("dosdevices")
            || child_files.contains("system.reg")
            || child_files.contains("user.reg"))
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
                    || INSTALL_MARKERS
                        .iter()
                        .any(|m| !m.starts_with("unins") && scf.contains(*m))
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

    let top_files_zero = if files == 0 && subdirs >= 1 { 1.0 } else { 0.0 };
    let dev_code_ratio = dev_code_files as f32 / eff_files.max(1) as f32;
    if dev_code_ratio >= 0.5 && eff_files > 0 {
        tags.push("dev-or-code-files".into());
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
        top_files_zero,
        f32::NAN,
        dev_code_ratio,
    ];

    let has_unity_log =
        child_files.contains("player.log") || child_files.contains("output_log.txt");
    let has_code_repo_marker = child_dirs.contains(".git")
        || child_files.contains("package.json")
        || child_files.contains("cargo.toml")
        || child_files.contains("go.mod")
        || child_files.contains("pubspec.yaml")
        || child_files.contains("pyproject.toml")
        || child_files.contains("cmakelists.txt");

    Some(DiskFeatures {
        values,
        top_files: files,
        files: eff_files,
        subdirs,
        total_bytes,
        leaf_is_save_named,
        has_unity_log,
        has_code_repo_marker,
        summary_tags: tags,
        identity: PeekIdentity::default(),
        names,
    })
}

pub fn segment_is_save_named(seg: &str) -> bool {
    let low = seg.to_lowercase();
    let norm = normalize_sep_name(&low);
    SAVE_EXACT_VOCAB.contains(&low.as_str())
        || SAVE_EXACT_VOCAB.contains(&norm.as_str())
        || SAVE_SUB_TOKENS.iter().any(|t| norm.contains(t))
}

// ---- peek helpers

/// Words that suggest save content inside a file. They only ever leave a folder in REVIEW:
/// any app's JSON can say `inventory` or `checkpoint`.
const PEEK_STRONG_WORDS: &[&str] = &[
    "savegame",
    "autosave",
    "quicksave",
    "playtime",
    "checkpoint",
    "inventory",
    "playerdata",
    "saveslot",
    "gamestate",
    "saveversion",
    "questprogress",
    "unlockedachievements",
];
const PEEK_SUPPORT_WORDS: &[&str] = &[
    "player",
    "chapter",
    "quest",
    "character",
    "health",
    "money",
    "gold",
    "xp",
    "position",
    "world",
    "campaign",
    "colony",
    "achievements",
    "mission",
    "faction",
];
/// Save words for file names (an SQLite `save.db`, a zip entry `world_3.dat`).
const PEEK_SAVE_NAME_WORDS: &[&str] = &[
    "save",
    "saves",
    "savegame",
    "savegames",
    "saveslot",
    "slot",
    "slots",
    "autosave",
    "quicksave",
    "savedata",
    "world",
    "worlds",
    "campaign",
    "colony",
];
/// Zip entries that only a save archive carries (Paradox `meta`/`gamestate`, Factorio
/// `level.dat*`, Ren'Py `renpy_version`/`extra_info`). Matched as whole entry names.
const ZIP_SAVE_ENTRIES: &[&str] = &[
    "meta",
    "gamestate",
    "ironman",
    "level.dat",
    "level.dat0",
    "level-init.dat",
    "script.dat",
    "renpy_version",
    "extra_info",
];
const PEEK_TITLE_KEYS: &[&str] = &[
    "name",
    "title",
    "game",
    "gamename",
    "gametitle",
    "displayname",
    "appname",
    "productname",
];
const PEEK_APPID_KEYS: &[&str] = &["appid", "steamappid", "gameappid"];

/// Lowercase words of a text, split on anything but letters, digits and `_`, each also kept
/// without its underscores. Whole words only: `profile_id` is not `profile`, and `export` is
/// not `xp`, which is what loose substring matching used to conclude.
fn word_tokens(text_low: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for w in text_low.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if w.is_empty() || w.len() > 48 {
            continue;
        }
        out.insert(w.to_string());
        if w.contains('_') {
            out.insert(w.replace('_', ""));
        }
    }
    out
}

fn name_has_save_word(name_low: &str) -> bool {
    name_low
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| PEEK_SAVE_NAME_WORDS.contains(&w))
}

/// Base names of the zip entries whose local headers fit in the first bytes read.
fn zip_entry_basenames(slice: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 30 <= slice.len() && out.len() < 8 {
        if &slice[i..i + 4] == b"PK\x03\x04" {
            let nlen = u16::from_le_bytes([slice[i + 26], slice[i + 27]]) as usize;
            let end = (i + 30 + nlen).min(slice.len());
            let name = String::from_utf8_lossy(&slice[i + 30..end]).to_lowercase();
            let base = name.rsplit('/').next().unwrap_or("").to_string();
            if !base.is_empty() {
                out.push(base);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

fn read_quoted(b: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut j = start + 1;
    while j < b.len() && j - start <= 160 {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some((start + 1, j)),
            b'\n' => return None,
            _ => j += 1,
        }
    }
    None
}

/// `"key": "value"` / `"key": 123` anywhere in the text, then `key=value` / `key: value`
/// lines of INI and plain text files.
fn key_value_pairs(text: &str) -> Vec<(String, String)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() && out.len() < 96 {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let Some((ks, ke)) = read_quoted(b, i) else {
            i += 1;
            continue;
        };
        let mut j = ke + 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < b.len() && b[j] == b':' {
            j += 1;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < b.len() && b[j] == b'"' {
                if let Some((vs, ve)) = read_quoted(b, j) {
                    out.push((text[ks..ke].to_string(), text[vs..ve].to_string()));
                    i = ve + 1;
                    continue;
                }
            } else {
                let vs = j;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                if j > vs {
                    out.push((text[ks..ke].to_string(), text[vs..j].to_string()));
                    i = j;
                    continue;
                }
            }
        }
        i = ke + 1;
    }
    for line in text.lines() {
        if out.len() >= 160 {
            break;
        }
        let l = line.trim();
        if l.is_empty() || l.starts_with(['#', ';', '{', '[', '"', '<']) || l.starts_with("//") {
            continue;
        }
        let Some(pos) = l.find(['=', ':']) else {
            continue;
        };
        let k = l[..pos].trim().trim_matches('"');
        let v = l[pos + 1..]
            .trim()
            .trim_matches(|c| c == '"' || c == ',' || c == ';');
        if !k.is_empty() && !v.is_empty() && k.len() <= 64 && v.len() <= 96 && !v.starts_with("//")
        {
            out.push((k.to_string(), v.to_string()));
        }
    }
    out
}

/// A folder name that says nothing by itself: a long number or a hash-like token.
fn is_opaque_id_segment(seg: &str) -> bool {
    let n = seg.len();
    ((4..=24).contains(&n) && seg.bytes().all(|c| c.is_ascii_digit()))
        || ((8..=64).contains(&n)
            && seg.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
            && seg.bytes().any(|c| c.is_ascii_digit()))
}

fn harvest_identity(text: &str, opaque_segs: &[String], out: &mut PeekIdentity) {
    for (key, value) in key_value_pairs(text) {
        let v = value.trim();
        if v.len() < 2 || v.len() > 96 {
            continue;
        }
        let k_low = key.trim().to_lowercase();
        let k_norm: String = k_low
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if opaque_segs.contains(&k_low) {
            if out.mapped.len() < 16 && !out.mapped.iter().any(|m| m == v) {
                out.mapped.push(v.to_string());
            }
        } else if PEEK_TITLE_KEYS.contains(&k_norm.as_str()) {
            if out.fields.len() < 16 && !out.fields.iter().any(|m| m == v) {
                out.fields.push(v.to_string());
            }
        } else if PEEK_APPID_KEYS.contains(&k_norm.as_str()) {
            if let Ok(aid) = v.parse::<u64>() {
                if (10..=99_999_999).contains(&aid)
                    && out.appids.len() < 16
                    && !out.appids.contains(&aid)
                {
                    out.appids.push(aid);
                }
            }
        }
    }
}

fn peek_file_priority(ext: &str) -> Option<u8> {
    // Skip heavy assets, media, fonts, installers, and lock/temp files without opening them.
    if matches!(
        ext,
        "png"
            | "jpg"
            | "jpeg"
            | "bmp"
            | "gif"
            | "webp"
            | "ico"
            | "icns"
            | "dds"
            | "tga"
            | "mp4"
            | "mkv"
            | "avi"
            | "mov"
            | "webm"
            | "mp3"
            | "wav"
            | "ogg"
            | "flac"
            | "ttf"
            | "otf"
            | "woff"
            | "woff2"
            | "eot"
            | "pak"
            | "pak2"
            | "ucas"
            | "utoc"
            | "rpa"
            | "vpk"
            | "bsa"
            | "ba2"
            | "pck"
            | "msi"
            | "cab"
            | "pdb"
            | "dll"
            | "so"
            | "dylib"
            | "exe"
            | "appimage"
            | "dmg"
            | "pkg"
            | "tmp"
            | "temp"
            | "lock"
            | "lck"
            | "dxil"
            | "dxbc"
            | "pso"
            | "spv"
            | "dmp"
            | "mdmp"
            | "vdf"
            | "lnk"
            | "url"
            | "cache"
    ) {
        return None;
    }
    // Tier 0: save-format, database, archive, or extensionless files (saves OR ELF/Mach-O binaries).
    if ext.is_empty()
        || STRONG_EXTS.contains(&ext)
        || WEAK_EXTS.contains(&ext)
        || matches!(ext, "zip" | "gz" | "storage")
    {
        return Some(0);
    }
    // Tier 1: structured text, metadata, settings, logs.
    if matches!(
        ext,
        "json"
            | "xml"
            | "cfg"
            | "ini"
            | "txt"
            | "yaml"
            | "yml"
            | "toml"
            | "plist"
            | "log"
            | "rep"
            | "csv"
    ) {
        return Some(1);
    }
    // Tier 2: scripts, source code, shaders, web markup.
    if matches!(
        ext,
        "rs" | "py"
            | "js"
            | "ts"
            | "jsx"
            | "tsx"
            | "go"
            | "c"
            | "cc"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "java"
            | "swift"
            | "kt"
            | "rb"
            | "php"
            | "sh"
            | "bat"
            | "ps1"
            | "md"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "hlsl"
            | "glsl"
            | "lua"
    ) {
        return Some(2);
    }
    // Unknown small custom extensions (e.g. `.mygame`, `.slot`, `.worlddata`) get inspected at tier 1.
    Some(1)
}

/// A OneDrive file that is not on this disk. Opening it downloads it.
fn is_only_in_the_cloud(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_OFFLINE, RECALL_ON_OPEN and RECALL_ON_DATA_ACCESS.
        meta.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// Selective multi-file 4 KB header peek choosing diverse diagnostic file types (up to 24 files,
/// capped per extension so logs do not drown out saves). Writes the majority content signal into
/// `disk.values[18]` (`1.0` a save-only format, `-1.0` config/code/license/log/exec, `0.0`
/// opaque binary or save vocabulary only, `NaN` when no suitable file was inspected) and
/// collects names and ids into `disk.identity` for the explorer to resolve.
pub fn enrich_disk_with_peek(dir: &Path, disk: &mut DiskFeatures) -> usize {
    const MAX_PEEK_FILES: usize = 24;
    const MAX_PER_EXT: usize = 4;

    let mut candidates: Vec<(u8, String, String, std::path::PathBuf)> = Vec::new();
    fn collect_from(
        folder: &Path,
        limit: usize,
        out: &mut Vec<(u8, String, String, std::path::PathBuf)>,
    ) {
        let Ok(rd) = fs::read_dir(folder) else {
            return;
        };
        for e in rd.flatten().take(limit) {
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            let len = meta.len();
            if len == 0 || len > 32 * 1024 * 1024 || is_only_in_the_cloud(&meta) {
                continue;
            }
            let name_low = e.file_name().to_string_lossy().to_lowercase();
            let ext = name_low
                .rsplit_once('.')
                .map(|(_, x)| x.to_string())
                .unwrap_or_default();
            if let Some(tier) = peek_file_priority(&ext) {
                out.push((tier, ext, name_low, e.path()));
            }
        }
    }

    collect_from(dir, 128, &mut candidates);
    // If top-level has few or no diagnostic files (e.g. nested slot folders), sample up to 4 subdirs.
    if candidates.len() < 4 && disk.subdirs > 0 {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten().take(16) {
                if candidates.len() >= 48 {
                    break;
                }
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    let sname = e.file_name().to_string_lossy().to_lowercase();
                    if !is_cache_or_neg_dir(&sname) {
                        collect_from(&e.path(), 24, &mut candidates);
                    }
                }
            }
        }
    }

    if candidates.is_empty() {
        return 0;
    }

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut chosen: Vec<(String, String, std::path::PathBuf)> = Vec::with_capacity(MAX_PEEK_FILES);
    let mut per_ext: HashMap<String, usize> = HashMap::new();
    for (_tier, ext, name_low, p) in candidates {
        if chosen.len() >= MAX_PEEK_FILES {
            break;
        }
        let cnt = per_ext.entry(ext.clone()).or_insert(0);
        if *cnt >= MAX_PER_EXT {
            continue;
        }
        *cnt += 1;
        chosen.push((ext, name_low, p));
    }

    let mut peeked = 0usize;
    // Hard: a format only a save has (GVAS, TESV, Paradox `meta`). Words: save-ish vocabulary,
    // which may keep a folder in REVIEW but never proves it.
    let mut n_hard_save = 0usize;
    let mut n_word_save = 0usize;
    let mut n_lib_or_doc = 0usize;
    let mut n_neg = 0usize;
    let mut n_bin = 0usize;
    let mut n_exec = 0usize;

    for (ext, name_low, path) in chosen {
        let opaque_segs: Vec<String> = path
            .parent()
            .map(|p| {
                p.components()
                    .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                    .filter(|s| is_opaque_id_segment(s))
                    .collect()
            })
            .unwrap_or_default();
        let Ok(mut f) = File::open(&path) else {
            continue;
        };
        let mut buf = [0u8; 4096];
        let Ok(n) = f.read(&mut buf) else { continue };
        if n == 0 {
            continue;
        }
        peeked += 1;
        let slice = &buf[..n];

        // 1. Compiled executable headers (ELF / Mach-O / PE).
        let is_elf = slice.starts_with(b"\x7fELF");
        let is_macho = slice.len() >= 4
            && matches!(
                &slice[..4],
                b"\xfe\xed\xfa\xce"
                    | b"\xfe\xed\xfa\xcf"
                    | b"\xce\xfa\xed\xfe"
                    | b"\xcf\xfa\xed\xfe"
                    | b"\xca\xfe\xba\xbe"
            );
        let is_pe = slice.len() >= 64 && slice.starts_with(b"MZ") && {
            let off = u32::from_le_bytes([slice[60], slice[61], slice[62], slice[63]]) as usize;
            off + 4 <= slice.len() && &slice[off..off + 4] == b"PE\0\0"
        };
        if is_elf || is_macho || is_pe {
            n_exec += 1;
            continue;
        }

        // 2. Unmistakable binary save magics (Unreal GVAS, Bethesda TESV/FO4/FO3, OpenTTD, Ren'Py persistent).
        let is_save_magic = slice.starts_with(b"GVAS")
            || slice.starts_with(b"TESV_SAVEGAME")
            || slice.starts_with(b"FO4_SAVEGAME")
            || slice.starts_with(b"FO3_SAVEGAME")
            || slice.starts_with(b"OTTX")
            || (name_low == "persistent"
                && slice.len() >= 2
                && slice[0] == 0x80
                && (2..=5).contains(&slice[1]))
            || (slice.starts_with(b"\x1f\x8b\x08")
                && (STRONG_EXTS.contains(&ext.as_str())
                    || matches!(ext.as_str(), "dat" | "es3" | "save")));
        if is_save_magic {
            n_hard_save += 1;
            continue;
        }

        // 3. ZIP container (Factorio/Paradox/Ren'Py saves vs Office/JAR documents).
        if slice.starts_with(b"PK\x03\x04") {
            let text_low = String::from_utf8_lossy(slice).to_lowercase();
            let is_office_or_jar = [
                "[content_types].xml",
                "word/document.xml",
                "xl/workbook.xml",
                "ppt/presentation.xml",
                "meta-inf/manifest.mf",
            ]
            .iter()
            .any(|k| text_low.contains(k));
            if is_office_or_jar {
                n_lib_or_doc += 1;
            } else {
                // Whole entry names: `meta` is the Paradox entry, not `metadata.json` inside
                // some plugin archive.
                let entries = zip_entry_basenames(slice);
                if entries
                    .iter()
                    .any(|e| ZIP_SAVE_ENTRIES.contains(&e.as_str()))
                {
                    n_hard_save += 1;
                } else if entries.iter().any(|e| name_has_save_word(e)) {
                    n_word_save += 1;
                } else {
                    n_bin += 1;
                }
            }
            continue;
        }

        // 4. SQLite database (browser/OS DB vs game save DB).
        if slice.starts_with(b"SQLite format 3\0") {
            let is_browser_or_os_db = [
                "hsts",
                "cookie",
                "history",
                "favicon",
                "cache",
                "index",
                "places",
                "cert",
                "key4",
                "logins",
                "telemetry",
                "webappstore",
                "storage",
                "callhistory",
                "addressbook",
                "knowledge",
                "biome",
                "quarantine",
            ]
            .iter()
            .any(|k| name_low.contains(k));
            if is_browser_or_os_db {
                n_neg += 1;
            } else if name_has_save_word(&name_low) {
                n_word_save += 1;
            } else {
                // The schema text is never read for words: Chromium's `ukm_db` has a
                // `profile_id` column and passed for a player profile on a real Mac.
                n_bin += 1;
            }
            continue;
        }

        // 5. Opaque binary vs text/XML/JSON/INI/log/code.
        let non_text = slice
            .iter()
            .filter(|&&b| b < 9 || (b > 13 && b < 32))
            .count();
        if non_text * 8 > n {
            n_bin += 1;
            continue;
        }

        let text = String::from_utf8_lossy(slice);
        let text_low = text.to_lowercase();

        // Open-source library licenses, XML schemas, web pages, and Apple system plists are never saves.
        let is_license_or_lib = [
            "apache license",
            "mit license",
            "gnu general public",
            "mozilla public license",
            "bsd license",
            "copyright (c)",
            "copyright \u{00a9}",
            "spdx-license-identifier",
            "phonemetadata",
            "libphonenumber",
            "w3.org/2001/xmlschema",
            "<!doctype html",
            "<html",
        ]
        .iter()
        .any(|k| text_low.contains(k));
        if is_license_or_lib {
            n_lib_or_doc += 1;
            continue;
        }

        let is_code_file = matches!(
            ext.as_str(),
            "rs" | "py"
                | "js"
                | "ts"
                | "jsx"
                | "tsx"
                | "go"
                | "c"
                | "cc"
                | "cpp"
                | "h"
                | "hpp"
                | "cs"
                | "java"
                | "swift"
                | "kt"
                | "rb"
                | "php"
                | "sh"
                | "bat"
                | "ps1"
                | "md"
                | "html"
                | "htm"
                | "css"
                | "scss"
                | "hlsl"
                | "glsl"
                | "lua"
        );
        if is_code_file {
            n_neg += 1;
            continue;
        }

        // Skip Unity engine diagnostic logs (`Player.log`, `Player-prev.log`) from negative
        // log voting: Unity games place these right next to opaque binary save files.
        if matches!(
            name_low.as_str(),
            "player.log" | "player-prev.log" | "output_log.txt"
        ) {
            continue;
        }

        let is_log_file = ext == "log"
            || ext == "conf"
            || name_low.ends_with("rc")
            || name_low.contains("report-context")
            || [
                "[info]",
                "[warn]",
                "[error]",
                "loginit:",
                "traceback (most recent",
                "stacktrace",
                "crashreport",
                "\"found_paths\"",
                "\"cloud_version_num\"",
            ]
            .iter()
            .any(|k| text_low.contains(k));
        if is_log_file {
            n_neg += 1;
            continue;
        }

        harvest_identity(&text, &opaque_segs, &mut disk.identity);

        // XML roots of known save formats (Stardew `SaveGameInfo`, `<SaveGame>` documents).
        if text_low.contains("<savegame") || text_low.contains("<farmer>") {
            n_hard_save += 1;
            continue;
        }

        let words = word_tokens(&text_low);
        let strong_save_hits = PEEK_STRONG_WORDS
            .iter()
            .filter(|k| words.contains(**k))
            .count();
        let support_save_hits = PEEK_SUPPORT_WORDS
            .iter()
            .filter(|k| words.contains(**k))
            .count();

        let neg_hits = [
            "resolution",
            "vsync",
            "fullscreen",
            "telemetry",
            "stacktrace",
            "exception",
            "graphics",
            "windowwidth",
            "adapter",
            "crash",
            "user-agent",
            "#include",
            "package ",
            "import ",
            "function ",
            "export default",
            "def ",
            "fn main",
            "struct ",
        ]
        .iter()
        .filter(|&&k| text_low.contains(k))
        .count();

        // At least one save-specific word, never generic ones alone (`player` + `chapter` inside a
        // media-player config). Even then it is vocabulary, not proof.
        let is_ini_cfg = matches!(ext.as_str(), "ini" | "cfg");
        if disk.values[19] < 0.5
            && !is_ini_cfg
            && strong_save_hits >= 1
            && (strong_save_hits >= 2 || support_save_hits >= 1)
            && strong_save_hits + support_save_hits > neg_hits
        {
            n_word_save += 1;
        } else if (is_ini_cfg && neg_hits >= 1 && strong_save_hits == 0)
            || (neg_hits >= 2 && strong_save_hits == 0)
        {
            n_neg += 1;
        }
    }

    if peeked > 0 {
        let n_bad = n_neg + n_lib_or_doc;
        let n_save = n_hard_save + n_word_save;
        // Strip previous peek tags before appending the fresh verdict.
        disk.summary_tags.retain(|t| !t.starts_with("peek:"));
        if n_exec > 0 && n_hard_save == 0 {
            disk.values[11] = 1.0;
            disk.values[18] = -1.0;
            disk.summary_tags.push("peek:executable".into());
        } else if n_lib_or_doc > 0 && n_save == 0 {
            disk.values[18] = -1.0;
            disk.summary_tags.push("peek:library_or_doc".into());
        } else if (n_bad > 0 && n_save == 0 && (n_bin == 0 || n_bad >= 2 * n_bin))
            || (n_bad > 0 && n_save > 0 && n_bad >= 3 * n_save)
        {
            disk.values[18] = -1.0;
            disk.summary_tags.push("peek:config_or_code".into());
        } else if n_hard_save > 0 {
            disk.values[18] = 1.0;
            disk.summary_tags.push("peek:save_format".into());
        } else if n_word_save > 0 {
            // Looked, found vocabulary only: inconclusive for the model, REVIEW at most for
            // the explorer.
            disk.values[18] = 0.0;
            disk.summary_tags.push("peek:save_words".into());
        } else if n_bin > 0 {
            disk.values[18] = 0.0;
            disk.summary_tags.push("peek:binary".into());
        }
    }
    peeked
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
