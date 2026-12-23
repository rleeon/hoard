//! Who installed a game, and how that launcher starts it.
//!
//! Hoard finds games by their saves, so a game from any shop (or none) is in
//! the library without an account anywhere. What the saves do not say is who
//! installed it, and that decides what Play does: the shop's own launcher
//! signs the user in, runs its overlay and its own cloud. Read here from what
//! each launcher keeps on disk:
//!
//! - Windows: Epic's manifests, GOG Galaxy's database and the Xbox app's
//!   packages ([`crate::launchers`]).
//! - Every system: Heroic (Epic, GOG, Amazon and the games added to it by
//!   hand), native and Flatpak.
//! - Linux: Lutris' game files.
//!
//! A game matches by its install folder against the catalogue's `installDir`
//! names, else by name.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::pick;
use crate::launchers::{self, LauncherApp, LauncherKind};
use crate::manifest::Os;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    /// `epic`, `gog`, `amazon`, `xbox`, `ea`, `ubisoft`, `battlenet`, `itch`,
    /// or `other` for a game added to a launcher by hand.
    pub store: String,
    /// The launcher that starts it: `epic`, `galaxy`, `heroic`, `lutris`,
    /// `faugus`, `bottles`, `unifideck`, `ea`, `ubisoft`, `battlenet`, `itch`
    /// or `xbox`.
    pub via: String,
    pub id: String,
    pub name: String,
    pub install_dir: String,
    pub exe: Option<String>,
    pub uri: Option<String>,
    /// Wine/Proton prefix known by the launcher, when it keeps one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
}

/// Every game an installed launcher knows about on this machine.
pub fn installed(os: Os) -> Vec<Installed> {
    let mut out: Vec<Installed> = Vec::new();
    if os == Os::Windows {
        out.extend(
            launchers::list_installed_epic_games(os)
                .into_iter()
                .chain(launchers::list_installed_gog_games(os))
                .chain(launchers::list_installed_msstore_games(os))
                .map(from_launcher),
        );
        out.extend(ea_installed());
        out.extend(ubisoft_installed());
        out.extend(battlenet_installed());
    }
    for root in heroic_roots(os) {
        out.extend(heroic(&root));
    }
    out.extend(itch_installed(os));
    if os == Os::Linux {
        for dir in lutris_dirs() {
            out.extend(lutris(&dir));
        }
        out.extend(faugus_installed());
        out.extend(bottles_installed());
        out.extend(unifideck_installed());
    }
    // The same game seen twice (Heroic native and Flatpak, both configured)
    // starts the same way: keep the first.
    let mut seen = HashSet::new();
    out.retain(|g| seen.insert((g.via.clone(), g.store.clone(), g.id.clone())));
    out
}

/// The launcher entry for one game: Lutris slug from the catalogue, install
/// folder name, unique executable basename, then normalised title.
pub fn find<'a>(
    all: &'a [Installed],
    slug: &str,
    name: &str,
    install_dirs: &[String],
    lutris_slug: Option<&str>,
    launch_exes: &[String],
) -> Option<&'a Installed> {
    if let Some(ls) = lutris_slug.filter(|s| !s.is_empty()) {
        if let Some(hit) = all
            .iter()
            .find(|g| g.via == "lutris" && g.id.eq_ignore_ascii_case(ls))
        {
            return Some(hit);
        }
    }
    let by_folder = all.iter().find(|g| {
        let leaf = Path::new(&g.install_dir)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        !leaf.is_empty() && install_dirs.iter().any(|d| d.eq_ignore_ascii_case(&leaf))
    });
    if by_folder.is_some() {
        return by_folder;
    }
    let unique_exes: Vec<&str> = launch_exes
        .iter()
        .map(String::as_str)
        .filter(|e| !hoard_manifest::ludusavi::is_shared_exe(e))
        .collect();
    if !unique_exes.is_empty() {
        if let Some(hit) = all.iter().find(|g| {
            g.exe
                .as_deref()
                .and_then(|e| Path::new(e).file_name())
                .and_then(|f| f.to_str())
                .is_some_and(|leaf| unique_exes.iter().any(|u| u.eq_ignore_ascii_case(leaf)))
        }) {
            return Some(hit);
        }
    }
    let wanted = [super::norm(slug), super::norm(name)];
    all.iter().find(|g| {
        let have = super::norm(&g.name);
        !have.is_empty() && wanted.contains(&have)
    })
}

fn from_launcher(app: LauncherApp) -> Installed {
    let (store, via) = match app.launcher {
        LauncherKind::Epic => ("epic", "epic"),
        LauncherKind::Gog => ("gog", "galaxy"),
        LauncherKind::MicrosoftStore => ("xbox", "xbox"),
    };
    Installed {
        store: store.into(),
        via: via.into(),
        id: app.app_id,
        name: app.name,
        install_dir: app.install_dir.to_string_lossy().into_owned(),
        exe: app.exe.map(|p| p.to_string_lossy().into_owned()),
        uri: app.uri,
        prefix: None,
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

// ---- GOG

/// What a GOG install says it starts: `goggame-<id>.info` lists its tasks and
/// marks one primary. Galaxy, Heroic and the offline installers all leave it.
pub fn gog_primary_exe(dir: &Path, id: &str) -> Option<PathBuf> {
    let info = gog_info(dir, id)?;
    let task = info
        .play_tasks
        .iter()
        .find(|t| t.is_primary && t.path.is_some())
        .or_else(|| info.play_tasks.iter().find(|t| t.path.is_some()))?;
    let rel = task.path.as_deref()?.replace('\\', "/");
    Some(dir.join(rel))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogInfo {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    play_tasks: Vec<GogTask>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogTask {
    #[serde(default)]
    is_primary: bool,
    #[serde(default)]
    path: Option<String>,
}

fn gog_info(dir: &Path, id: &str) -> Option<GogInfo> {
    let text = std::fs::read_to_string(dir.join(format!("goggame-{id}.info"))).ok()?;
    serde_json::from_str(&text).ok()
}

// ---- Heroic

fn heroic_roots(os: Os) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match os {
        Os::Linux => {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home().map(|h| h.join(".config")));
            out.extend(config.map(|c| c.join("heroic")));
            out.extend(
                home().map(|h| h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic")),
            );
        }
        Os::Windows => {
            out.extend(std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("heroic")))
        }
        Os::Mac => out.extend(home().map(|h| h.join("Library/Application Support/heroic"))),
    }
    out.retain(|p| p.is_dir());
    out
}

/// Heroic starts its games from a link, the same one its desktop shortcuts use.
fn heroic_uri(runner: &str, app: &str) -> String {
    format!("heroic://launch?appName={app}&runner={runner}")
}

fn heroic(root: &Path) -> Vec<Installed> {
    let mut out = Vec::new();
    let read = |rel: &str| -> Option<serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(root.join(rel)).ok()?).ok()
    };
    let dir_ok = |p: &str| !p.is_empty() && Path::new(p).is_dir();

    // Epic, through legendary: `{ "<app>": { "title", "install_path", "executable" } }`.
    if let Some(serde_json::Value::Object(map)) = read("legendaryConfig/legendary/installed.json") {
        for (app, g) in map {
            let dir = g["install_path"].as_str().unwrap_or_default();
            if !dir_ok(dir) {
                continue;
            }
            let exe = g["executable"].as_str().filter(|e| !e.is_empty()).map(|e| {
                Path::new(dir)
                    .join(e.replace('\\', "/"))
                    .to_string_lossy()
                    .into_owned()
            });
            out.push(Installed {
                store: "epic".into(),
                via: "heroic".into(),
                uri: Some(heroic_uri("legendary", &app)),
                name: g["title"].as_str().unwrap_or(&app).to_string(),
                id: app,
                install_dir: dir.to_string(),
                exe,
                prefix: None,
            });
        }
    }

    // GOG: `{ "installed": [ { "appName", "install_path" } ] }`, the title in
    // the install's own info file.
    if let Some(list) = read("gog_store/installed.json") {
        for g in list["installed"].as_array().into_iter().flatten() {
            let (Some(app), Some(dir)) = (g["appName"].as_str(), g["install_path"].as_str()) else {
                continue;
            };
            if !dir_ok(dir) || g["is_dlc"].as_bool() == Some(true) {
                continue;
            }
            let path = Path::new(dir);
            let name = gog_info(path, app)
                .and_then(|i| i.name)
                .or_else(|| path.file_name().map(|f| f.to_string_lossy().into_owned()))
                .unwrap_or_else(|| app.to_string());
            out.push(Installed {
                store: "gog".into(),
                via: "heroic".into(),
                id: app.to_string(),
                name,
                install_dir: dir.to_string(),
                exe: gog_primary_exe(path, app).map(|p| p.to_string_lossy().into_owned()),
                uri: Some(heroic_uri("gog", app)),
                prefix: None,
            });
        }
    }

    // Amazon, through nile: `[ { "id", "path" } ]`. No title is kept; the
    // folder is named after the game.
    if let Some(list) = read("nile_config/nile/installed.json") {
        for g in list.as_array().into_iter().flatten() {
            let (Some(app), Some(dir)) = (g["id"].as_str(), g["path"].as_str()) else {
                continue;
            };
            if !dir_ok(dir) {
                continue;
            }
            out.push(Installed {
                store: "amazon".into(),
                via: "heroic".into(),
                id: app.to_string(),
                name: Path::new(dir)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                install_dir: dir.to_string(),
                exe: None,
                uri: Some(heroic_uri("nile", app)),
                prefix: None,
            });
        }
    }

    // Games added to Heroic by hand: `{ "games": [ { "app_name", "title",
    // "install": { "executable" }, "folder_name" } ] }`.
    if let Some(lib) = read("sideload_apps/library.json") {
        for g in lib["games"].as_array().into_iter().flatten() {
            let Some(app) = g["app_name"].as_str() else {
                continue;
            };
            let exe = g["install"]["executable"]
                .as_str()
                .filter(|e| !e.is_empty());
            let dir = g["folder_name"]
                .as_str()
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    exe.and_then(|e| Path::new(e).parent())
                        .map(|p| p.to_string_lossy().into_owned())
                })
                .unwrap_or_default();
            if !dir_ok(&dir) {
                continue;
            }
            out.push(Installed {
                store: "other".into(),
                via: "heroic".into(),
                id: app.to_string(),
                name: g["title"].as_str().unwrap_or(app).to_string(),
                install_dir: dir,
                exe: exe.map(str::to_string),
                uri: Some(heroic_uri("sideload", app)),
                prefix: None,
            });
        }
    }
    out
}

// ---- Lutris

fn lutris_dirs() -> Vec<PathBuf> {
    let Some(home) = home() else {
        return Vec::new();
    };
    [
        ".local/share/lutris/games",
        ".config/lutris/games",
        ".var/app/net.lutris.Lutris/data/lutris/games",
        ".var/app/net.lutris.Lutris/config/lutris/games",
    ]
    .iter()
    .map(|rel| home.join(rel))
    .filter(|p| p.is_dir())
    .collect()
}

fn expand_tilde(raw: &str, home: Option<&Path>) -> String {
    match (raw.strip_prefix("~/"), home) {
        (Some(rest), Some(h)) => h.join(rest).to_string_lossy().into_owned(),
        _ => raw.to_string(),
    }
}

/// One `<slug>-<timestamp>.yml` per game, its program under `game.exe`.
/// Lutris starts a game by its slug.
fn lutris(dir: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let home = home();
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(&text) else {
            continue;
        };
        // The timestamp suffix Lutris appends is at least 9 digits; shorter
        // trailing numbers belong to the game (`fallout-4`).
        let slug = yaml["game_slug"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                match stem.rsplit_once('-') {
                    Some((s, ts))
                        if !s.is_empty()
                            && ts.len() >= 9
                            && ts.chars().all(|c| c.is_ascii_digit()) =>
                    {
                        s
                    }
                    _ => stem.as_str(),
                }
                .to_string()
            });
        let game = &yaml["game"];
        let working_dir = game["working_dir"]
            .as_str()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| expand_tilde(d, home.as_deref()));
        let exe = game["exe"]
            .as_str()
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(|e| {
                let expanded = expand_tilde(e, home.as_deref());
                match &working_dir {
                    Some(wd) if Path::new(&expanded).is_relative() => {
                        Path::new(wd).join(&expanded).to_string_lossy().into_owned()
                    }
                    _ => expanded,
                }
            });
        let install_dir = working_dir
            .or_else(|| {
                exe.as_deref()
                    .and_then(|e| Path::new(e).parent())
                    .map(|p| p.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        if slug.is_empty() || install_dir.is_empty() || !Path::new(&install_dir).is_dir() {
            continue;
        }
        let name = yaml["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| slug.replace('-', " "));
        let prefix = game["prefix"]
            .as_str()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| expand_tilde(p, home.as_deref()))
            .filter(|p| Path::new(p).join("drive_c").is_dir());
        out.push(Installed {
            store: "other".into(),
            via: "lutris".into(),
            name,
            uri: Some(format!("lutris:rungame/{slug}")),
            id: slug,
            install_dir,
            exe,
            prefix,
        });
    }
    out
}

// ---- Faugus Launcher, Bottles, Unifideck (Linux)

fn faugus_installed() -> Vec<Installed> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rel in [
        ".config/faugus-launcher/games.json",
        ".local/share/faugus-launcher/games.json",
        ".var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher/games.json",
        ".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher/games.json",
    ] {
        let Ok(text) = std::fs::read_to_string(home.join(rel)) else {
            continue;
        };
        out.extend(faugus_from_json(&text, &home));
    }
    out
}

fn faugus_from_json(text: &str, home: &Path) -> Vec<Installed> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let items: Vec<&serde_json::Value> = match &json {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(m) => m
            .values()
            .filter_map(serde_json::Value::as_array)
            .flatten()
            .collect(),
        _ => return Vec::new(),
    };
    fn text_of<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
        v.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
    let mut out = Vec::new();
    for g in items {
        let Some(raw_exe) = text_of(g, "path") else {
            continue;
        };
        let exe = expand_tilde(raw_exe, Some(home));
        let exe_path = Path::new(&exe);
        if !exe_path.is_file() {
            continue;
        }
        let install_dir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = text_of(g, "title")
            .map(str::to_string)
            .or_else(|| {
                exe_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let id = text_of(g, "gameid")
            .map(str::to_string)
            .unwrap_or_else(|| exe.clone());
        let prefix = text_of(g, "prefix")
            .map(|p| expand_tilde(p, Some(home)))
            .and_then(|p| prefix_with_drive_c(Path::new(&p)));
        out.push(Installed {
            store: "other".into(),
            via: "faugus".into(),
            id,
            name: title,
            install_dir,
            exe: Some(exe),
            uri: None,
            prefix,
        });
    }
    out
}

fn prefix_with_drive_c(dir: &Path) -> Option<String> {
    if dir.join("drive_c").is_dir() {
        return Some(dir.to_string_lossy().into_owned());
    }
    let pfx = dir.join("pfx");
    pfx.join("drive_c")
        .is_dir()
        .then(|| pfx.to_string_lossy().into_owned())
}

fn bottles_installed() -> Vec<Installed> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rel in [
        ".local/share/bottles/bottles",
        ".var/app/com.usebottles.bottles/data/bottles/bottles",
    ] {
        let Ok(entries) = std::fs::read_dir(home.join(rel)) else {
            continue;
        };
        for entry in entries.flatten() {
            let bottle = entry.path();
            if !bottle.join("drive_c").is_dir() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(bottle.join("bottle.yml")) else {
                continue;
            };
            out.extend(bottles_from_yaml(&text, &bottle, &home));
        }
    }
    out
}

fn bottles_from_yaml(text: &str, bottle: &Path, home: &Path) -> Vec<Installed> {
    let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(text) else {
        return Vec::new();
    };
    let Some(progs) = yaml["External_Programs"].as_mapping() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (k, v) in progs {
        let Some(raw_exe) = v["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let exe = expand_tilde(raw_exe, Some(home));
        let exe_path = Path::new(&exe);
        if !exe_path.is_file() {
            continue;
        }
        if exe_path
            .file_name()
            .and_then(|f| f.to_str())
            .is_some_and(pick::is_never_game_name)
        {
            continue;
        }
        let name = v["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                exe_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        let install_dir = v["folder"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|d| expand_tilde(d, Some(home)))
            .filter(|d| Path::new(d).is_dir())
            .or_else(|| exe_path.parent().map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let id = k
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| exe.clone());
        out.push(Installed {
            store: "other".into(),
            via: "bottles".into(),
            id,
            name,
            install_dir,
            exe: Some(exe),
            uri: None,
            prefix: Some(bottle.to_string_lossy().into_owned()),
        });
    }
    out
}

fn unifideck_installed() -> Vec<Installed> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(home.join(".local/share/unifideck/games.map")) else {
        return Vec::new();
    };
    unifideck_from_map(&text)
}

fn unifideck_from_map(text: &str) -> Vec<Installed> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let (store, id) = lhs.split_once(':').unwrap_or(("other", lhs));
        let mut cols = rhs.split('\t');
        let Some(exe) = cols.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let exe_path = Path::new(exe);
        if !exe_path.is_file() {
            continue;
        }
        let work_dir = cols
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty() && Path::new(s).is_dir())
            .map(str::to_string)
            .or_else(|| exe_path.parent().map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let name = Path::new(&work_dir)
            .file_name()
            .or_else(|| exe_path.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| id.to_string());
        out.push(Installed {
            store: store.to_string(),
            via: "unifideck".into(),
            id: id.to_string(),
            name,
            install_dir: work_dir,
            exe: Some(exe.to_string()),
            uri: None,
            prefix: None,
        });
    }
    out
}

// ---- itch.io (all platforms)

fn itch_config_roots(os: Os) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match os {
        Os::Linux => {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home().map(|h| h.join(".config")));
            out.extend(config.map(|c| c.join("itch")));
            out.extend(home().map(|h| h.join(".var/app/io.itch.itch/config/itch")));
        }
        Os::Windows => {
            out.extend(std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("itch")));
        }
        Os::Mac => out.extend(home().map(|h| h.join("Library/Application Support/itch"))),
    }
    out.retain(|p| p.is_dir());
    out
}

fn itch_installed(os: Os) -> Vec<Installed> {
    let mut locations: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf| {
        if p.is_dir() && seen.insert(p.clone()) {
            locations.push(p);
        }
    };
    for root in itch_config_roots(os) {
        push(root.join("apps"));
        if let Ok(text) = std::fs::read_to_string(root.join("preferences.json")) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(map) = json["installLocations"].as_object() {
                    for loc in map.values() {
                        if let Some(p) = loc["path"].as_str().filter(|s| !s.is_empty()) {
                            push(PathBuf::from(p));
                        }
                    }
                }
            }
        }
    }
    if let Some(h) = home() {
        push(h.join("Games/itch"));
    }
    let mut out = Vec::new();
    for loc in locations {
        let Ok(entries) = std::fs::read_dir(&loc) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if dir.is_dir() {
                if let Some(game) = itch_from_dir(&dir) {
                    out.push(game);
                }
            }
        }
    }
    out
}

fn itch_from_dir(dir: &Path) -> Option<Installed> {
    const RECEIPT_CAP: usize = 4 * 1024 * 1024;
    let gz = std::fs::read(dir.join(".itch").join("receipt.json.gz")).ok()?;
    let raw = hoard_deflate::gunzip(&gz, RECEIPT_CAP)?;
    let json: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let game = &json["game"];
    let id = game["id"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| game["id"].as_str().map(str::to_string))
        .filter(|s| !s.is_empty())?;
    let name = game["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| dir.file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| id.clone());
    let exe = itch_manifest_exe(dir);
    Some(Installed {
        store: "itch".into(),
        via: "itch".into(),
        uri: Some(format!("itch://games/{id}")),
        id,
        name,
        install_dir: dir.to_string_lossy().into_owned(),
        exe,
        prefix: None,
    })
}

fn itch_manifest_exe(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(".itch.toml")).ok()?;
    let doc: toml::Value = toml::from_str(&text).ok()?;
    for action in doc.get("actions")?.as_array()? {
        let rel = action.get("path")?.as_str()?.trim();
        if rel.is_empty() || rel.contains("://") {
            continue;
        }
        let candidate = dir.join(rel.replace('\\', "/"));
        let bad = candidate
            .file_name()
            .and_then(|f| f.to_str())
            .is_some_and(pick::is_never_game_name);
        if candidate.is_file() && !bad {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

// ---- EA App, Ubisoft Connect and Battle.net (Windows)

fn ea_installed() -> Vec<Installed> {
    let mut dirs: Vec<PathBuf> = ea_registry_dirs();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(pf) = std::env::var_os(var) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(PathBuf::from(pf).join("EA Games")) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                dirs.push(entry.path());
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        if !dir.is_dir() || !seen.insert(dir.to_string_lossy().to_ascii_lowercase()) {
            continue;
        }
        if let Some(game) = ea_from_dir(&dir) {
            out.push(game);
        }
    }
    out
}

#[cfg(windows)]
fn ea_registry_dirs() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for sub in ["SOFTWARE\\WOW6432Node\\EA Games", "SOFTWARE\\EA Games"] {
        let Ok(root) = hklm.open_subkey_with_flags(sub, KEY_READ) else {
            continue;
        };
        for key_name in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&key_name, KEY_READ) else {
                continue;
            };
            if let Ok(dir) = k.get_value::<String, _>("Install Dir") {
                if !dir.trim().is_empty() {
                    out.push(PathBuf::from(dir.trim()));
                }
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn ea_registry_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn ea_from_dir(dir: &Path) -> Option<Installed> {
    let xml = std::fs::read_to_string(dir.join("__Installer").join("installerdata.xml")).ok()?;
    parse_ea_installerdata(&xml, dir)
}

fn parse_ea_installerdata(xml: &str, dir: &Path) -> Option<Installed> {
    let id = xml_first_text(xml, "contentID")?;
    let name = xml_attr_text(xml, "gameTitle", "en_US")
        .or_else(|| xml_first_text(xml, "gameTitle"))
        .or_else(|| dir.file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| id.clone());
    let runtime = xml
        .split("<runtime>")
        .nth(1)
        .and_then(|r| r.split("</runtime>").next())
        .unwrap_or(xml);
    let exe = xml_first_text(runtime, "filePath").and_then(|raw| {
        let rel = match raw.find(']') {
            Some(at) if raw.starts_with('[') => &raw[at + 1..],
            _ => raw.as_str(),
        }
        .replace('\\', "/");
        let rel = rel.trim_start_matches('/');
        if rel.is_empty() {
            return None;
        }
        let path = dir.join(rel);
        let bad = path
            .file_name()
            .and_then(|f| f.to_str())
            .is_some_and(pick::is_never_game_name);
        (!bad).then(|| path.to_string_lossy().into_owned())
    });
    Some(Installed {
        store: "ea".into(),
        via: "ea".into(),
        uri: Some(format!("origin2://game/launch?offerIds={id}")),
        id,
        name,
        install_dir: dir.to_string_lossy().into_owned(),
        exe,
        prefix: None,
    })
}

fn xml_first_text(xml: &str, tag: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let mut rest = xml;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        let next = after.as_bytes().first().copied()?;
        if next != b'>' && !next.is_ascii_whitespace() {
            rest = after;
            continue;
        }
        let body_start = after.find('>')? + 1;
        let close = format!("</{tag}>");
        let body = after[body_start..].split(&close).next()?.trim();
        if !body.is_empty() {
            return Some(unescape_xml(body));
        }
        rest = &after[body_start..];
    }
    None
}

fn xml_attr_text(xml: &str, tag: &str, attr_value: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut rest = xml;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        let gt = after.find('>')?;
        let head = &after[..gt];
        let body = after[gt + 1..].split(&close).next()?.trim();
        if (head.contains(&format!("\"{attr_value}\""))
            || head.contains(&format!("'{attr_value}'")))
            && !body.is_empty()
        {
            return Some(unescape_xml(body));
        }
        rest = &after[gt + 1..];
    }
    None
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn ubisoft_entry(id: &str, install_dir: &Path) -> Option<Installed> {
    let id = id.trim();
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || !install_dir.is_dir() {
        return None;
    }
    let trimmed = install_dir
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    let name = Path::new(&trimmed)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| id.to_string());
    Some(Installed {
        store: "ubisoft".into(),
        via: "ubisoft".into(),
        uri: Some(format!("uplay://launch/{id}/0")),
        id: id.to_string(),
        name,
        install_dir: trimmed,
        exe: None,
        prefix: None,
    })
}

#[cfg(windows)]
fn ubisoft_installed() -> Vec<Installed> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for sub in [
        "SOFTWARE\\WOW6432Node\\Ubisoft\\Launcher\\Installs",
        "SOFTWARE\\Ubisoft\\Launcher\\Installs",
    ] {
        let Ok(root) = hklm.open_subkey_with_flags(sub, KEY_READ) else {
            continue;
        };
        for id in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&id, KEY_READ) else {
                continue;
            };
            if let Ok(dir) = k.get_value::<String, _>("InstallDir") {
                if let Some(entry) = ubisoft_entry(&id, Path::new(dir.trim())) {
                    out.push(entry);
                }
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn ubisoft_installed() -> Vec<Installed> {
    Vec::new()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn battlenet_entry(display_name: &str, install_dir: &Path, uninstall: &str) -> Option<Installed> {
    if !uninstall.to_ascii_lowercase().contains("battle.net") || !install_dir.is_dir() {
        return None;
    }
    let after = uninstall.split("--uid=").nth(1)?;
    let uid = after
        .split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
        .next()?
        .trim()
        .to_ascii_lowercase();
    if uid.is_empty() || uid == "battle.net" {
        return None;
    }
    let name = display_name.trim();
    if name.is_empty() {
        return None;
    }
    let uri = battlenet_launch_code(&uid).map(|code| format!("battlenet://{code}"));
    Some(Installed {
        store: "battlenet".into(),
        via: "battlenet".into(),
        id: uid,
        name: name.to_string(),
        install_dir: install_dir.to_string_lossy().into_owned(),
        exe: None,
        uri,
        prefix: None,
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
fn battlenet_launch_code(uid: &str) -> Option<&'static str> {
    Some(match uid {
        "wow" => "WoW",
        "wow_classic" => "WoWC",
        "wow_classic_era" => "WoWCE",
        "pro" => "Pro",
        "fenris" => "Fen",
        "d3" => "D3",
        "osi" => "OSI",
        "anbs" => "ANBS",
        "hs_beta" | "wtcg" => "WTCG",
        "s2" => "S2",
        "s1" => "S1",
        "w3" => "W3",
        "hero" => "Hero",
        "viper" => "VIPR",
        "odin" => "ODIN",
        "lazarus" => "LAZR",
        "fore" => "FORE",
        "auks" => "AUKS",
        "zeus" => "ZEUS",
        "wlby" => "WLBY",
        "rtro" => "RTRO",
        "gryphon" => "GRYPH",
        _ => return None,
    })
}

#[cfg(windows)]
fn battlenet_installed() -> Vec<Installed> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for sub in [
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ] {
        let Ok(root) = hklm.open_subkey_with_flags(sub, KEY_READ) else {
            continue;
        };
        for key_name in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&key_name, KEY_READ) else {
                continue;
            };
            let (Ok(name), Ok(dir), Ok(uninstall)) = (
                k.get_value::<String, _>("DisplayName"),
                k.get_value::<String, _>("InstallLocation"),
                k.get_value::<String, _>("UninstallString"),
            ) else {
                continue;
            };
            if let Some(entry) = battlenet_entry(&name, Path::new(dir.trim()), &uninstall) {
                out.push(entry);
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn battlenet_installed() -> Vec<Installed> {
    Vec::new()
}

// ---- folders where games usually go

/// The game's folder under `roots::game_install_roots` (every fixed drive and
/// localised games folder) and Steam libraries. Matches case-insensitively on
/// `install_dirs`, then by normalised name.
pub fn guess_install_dir(
    install_dirs: &[String],
    display_name: &str,
    os: Os,
    steam_libs: &[PathBuf],
) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut push = |p: PathBuf| {
        if p.is_dir() && seen.insert(p.clone()) {
            roots.push(p);
        }
    };
    for r in crate::roots::game_install_roots(os) {
        push(r);
    }
    if let Some(h) = home() {
        for rel in ["Games/Heroic", "games"] {
            push(h.join(rel));
        }
    }
    if os == Os::Windows {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(var).map(PathBuf::from) {
                push(pf.join("Epic Games"));
                push(pf.join("GOG Galaxy").join("Games"));
            }
        }
    }
    for lib in steam_libs {
        push(lib.join("steamapps").join("common"));
    }
    guess_install_dir_in(&roots, install_dirs, display_name)
}

fn guess_install_dir_in(
    roots: &[PathBuf],
    install_dirs: &[String],
    display_name: &str,
) -> Option<PathBuf> {
    let wanted_exact: Vec<String> = install_dirs
        .iter()
        .filter(|d| !d.is_empty())
        .map(|d| d.to_ascii_lowercase())
        .collect();
    let mut wanted_norm: Vec<String> = install_dirs
        .iter()
        .map(|d| super::norm(d))
        .filter(|n| n.len() >= 4)
        .collect();
    let dn = super::norm(display_name);
    if dn.len() >= 4 && !wanted_norm.contains(&dn) {
        wanted_norm.push(dn);
    }
    if wanted_exact.is_empty() && wanted_norm.is_empty() {
        return None;
    }

    let mut norm_hit: Option<PathBuf> = None;
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if wanted_exact.iter().any(|w| w == &lower) {
                return Some(path);
            }
            if norm_hit.is_none() {
                let n = super::norm(&name);
                if n.len() >= 4 && wanted_norm.iter().any(|w| w == &n) {
                    norm_hit = Some(path);
                }
            }
        }
    }
    norm_hit
}

// ---- system application shortcuts (.desktop / .lnk)

/// Extra fallback: finds a matching executable referenced by an installed
/// application menu entry (`.desktop` on Linux, `.lnk` in Start Menu on
/// Windows, plus Desktop if one exists). Never forces users to keep desktop
/// icons; skips launchers and uninstallers.
pub fn system_shortcut_exe(
    slug: &str,
    display_name: &str,
    launch_exes: &[String],
    os: Os,
) -> Option<PathBuf> {
    let wanted_names: Vec<String> = [super::norm(slug), super::norm(display_name)]
        .into_iter()
        .filter(|n| n.len() >= 4)
        .collect();
    let unique_exes: Vec<&str> = launch_exes
        .iter()
        .map(String::as_str)
        .filter(|e| !hoard_manifest::ludusavi::is_shared_exe(e))
        .collect();
    match os {
        Os::Linux => desktop_shortcut_exe(&wanted_names, &unique_exes),
        Os::Windows => lnk_shortcut_exe(&wanted_names, &unique_exes),
        Os::Mac => None,
    }
}

fn matches_shortcut(
    label: &str,
    exe: &Path,
    wanted_names: &[String],
    unique_exes: &[&str],
) -> bool {
    let Some(leaf) = exe.file_name().and_then(|f| f.to_str()) else {
        return false;
    };
    if pick::is_never_game_name(leaf)
        || pick::is_never_game_name(label)
        || hoard_manifest::ludusavi::is_shared_exe(leaf)
        || !exe.is_file()
    {
        return false;
    }
    if unique_exes.iter().any(|u| u.eq_ignore_ascii_case(leaf)) {
        return true;
    }
    let norm_label = super::norm(label);
    norm_label.len() >= 4 && wanted_names.iter().any(|w| w == &norm_label)
}

fn desktop_shortcut_exe(wanted_names: &[String], unique_exes: &[&str]) -> Option<PathBuf> {
    let home = home()?;
    let mut dirs = vec![
        home.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    if let Some(d) = std::env::var_os("XDG_DESKTOP_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(home.join("Desktop"));
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some((name, exe)) = parse_desktop_entry(&text) {
                if matches_shortcut(&name, &exe, wanted_names, unique_exes) {
                    return Some(exe);
                }
            }
        }
    }
    None
}

fn parse_desktop_entry(text: &str) -> Option<(String, PathBuf)> {
    const SKIP_WRAPPERS: &[&str] = &[
        "steam",
        "heroic",
        "lutris",
        "flatpak",
        "xdg-open",
        "bottles-cli",
        "snap",
    ];
    let mut in_main = false;
    let mut name = None;
    let mut exec = None;
    let mut is_app = false;
    let mut no_display = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            if in_main {
                break;
            }
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        if let Some(v) = line.strip_prefix("Type=") {
            is_app = v.trim() == "Application";
        } else if let Some(v) = line.strip_prefix("NoDisplay=") {
            no_display = v.trim().eq_ignore_ascii_case("true");
        } else if let Some(v) = line.strip_prefix("Name=") {
            if name.is_none() {
                name = Some(v.trim().to_string());
            }
        } else if let Some(v) = line.strip_prefix("Exec=") {
            exec = Some(v.trim().to_string());
        }
    }
    if !is_app || no_display {
        return None;
    }
    let name = name.filter(|n| !n.is_empty())?;
    let tokens = super::split_args(&exec?);
    let mut iter = tokens.into_iter().filter(|t| !t.starts_with('%'));
    let mut cmd = iter.next()?;
    if cmd == "env" || cmd.ends_with("/env") {
        for tok in iter.by_ref() {
            if tok.contains('=') && !tok.starts_with('/') {
                continue;
            }
            cmd = tok;
            break;
        }
    }
    let base = Path::new(&cmd)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if SKIP_WRAPPERS.contains(&base.as_str()) {
        return None;
    }
    let exe = if matches!(base.as_str(), "wine" | "wine64" | "wine-stable") {
        iter.find(|t| t.starts_with('/') && t.to_ascii_lowercase().ends_with(".exe"))?
    } else {
        cmd
    };
    let path = PathBuf::from(exe);
    path.is_absolute().then_some((name, path))
}

fn lnk_shortcut_exe(wanted_names: &[String], unique_exes: &[&str]) -> Option<PathBuf> {
    let mut roots = Vec::new();
    for var in ["APPDATA", "PROGRAMDATA"] {
        if let Some(base) = std::env::var_os(var) {
            roots.push(
                PathBuf::from(base)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs"),
            );
        }
    }
    if let Some(h) = home() {
        roots.push(h.join("Desktop"));
    }
    let mut queue: VecDeque<(PathBuf, usize)> = roots
        .into_iter()
        .filter(|r| r.is_dir())
        .map(|r| (r, 0))
        .collect();
    let mut seen = 0usize;
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 1500 {
                return None;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if depth < 3 {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            if !path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            {
                continue;
            }
            let label = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if pick::is_never_game_name(label) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Some(target) = parse_lnk_target(&bytes) else {
                continue;
            };
            if !target.to_ascii_lowercase().ends_with(".exe") {
                continue;
            }
            let exe = PathBuf::from(target);
            if matches_shortcut(label, &exe, wanted_names, unique_exes) {
                return Some(exe);
            }
        }
    }
    None
}

/// Extracts the local target path from a Windows Shell Link (`.lnk`) file's
/// `LinkInfo` block (MS-SHLLINK).
fn parse_lnk_target(bytes: &[u8]) -> Option<String> {
    const CLSID: [u8; 16] = [
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ];
    let u32_at = |off: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(off..off + 4)?.try_into().ok()?,
        ))
    };
    let u16_at = |off: usize| -> Option<u16> {
        Some(u16::from_le_bytes(
            bytes.get(off..off + 2)?.try_into().ok()?,
        ))
    };
    if bytes.len() < 0x4C || u32_at(0)? != 0x4C || bytes.get(4..20)? != CLSID {
        return None;
    }
    let flags = u32_at(0x14)?;
    let mut pos = 0x4Cusize;
    if flags & 0x01 != 0 {
        let id_size = usize::from(u16_at(pos)?);
        pos = pos.checked_add(2 + id_size)?;
    }
    if flags & 0x02 == 0 {
        return None;
    }
    let info_size = usize::try_from(u32_at(pos)?).ok()?;
    let header_size = usize::try_from(u32_at(pos + 4)?).ok()?;
    let info_flags = u32_at(pos + 8)?;
    if info_flags & 0x01 == 0 {
        return None;
    }
    let block = bytes.get(pos..pos.checked_add(info_size)?)?;
    if header_size >= 0x24 {
        let base_off = usize::try_from(u32_at(pos + 0x1C)?).ok()?;
        if base_off > 0 {
            let mut out = read_utf16z(block.get(base_off..)?)?;
            let suf_off = usize::try_from(u32_at(pos + 0x20)?).ok()?;
            if suf_off > 0 {
                if let Some(suf) = block.get(suf_off..).and_then(read_utf16z) {
                    if !suf.is_empty() {
                        out.push_str(&suf);
                    }
                }
            }
            return (!out.is_empty()).then_some(out);
        }
    }
    let base_off = usize::try_from(u32_at(pos + 0x10)?).ok()?;
    let mut out = read_cstr(block.get(base_off..)?)?;
    let suf_off = usize::try_from(u32_at(pos + 0x18)?).ok()?;
    if let Some(suf) = block.get(suf_off..).and_then(read_cstr) {
        if !suf.is_empty() {
            out.push_str(&suf);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn read_cstr(buf: &[u8]) -> Option<String> {
    let end = buf.iter().position(|b| *b == 0)?;
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

fn read_utf16z(buf: &[u8]) -> Option<String> {
    let mut units = Vec::new();
    for pair in buf.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            return Some(String::from_utf16_lossy(&units));
        }
        units.push(u);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn heroic_reads_every_runner() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("heroic");
        let epic = tmp.path().join("Games/Heroic/Hades");
        let gog = tmp.path().join("Games/Heroic/Stardew Valley");
        let amazon = tmp.path().join("Games/Heroic/Quake");
        let added = tmp.path().join("Games/Doki");
        for d in [&epic, &gog, &amazon, &added] {
            std::fs::create_dir_all(d).unwrap();
        }
        write(
            &root.join("legendaryConfig/legendary/installed.json"),
            &serde_json::json!({ "Min": { "title": "Hades", "install_path": epic,
                "executable": r"x64\Hades.exe" } })
            .to_string(),
        );
        write(
            &root.join("gog_store/installed.json"),
            &serde_json::json!({ "installed": [
                { "appName": "1453375253", "install_path": gog },
                { "appName": "9", "install_path": gog, "is_dlc": true },
                { "appName": "7", "install_path": tmp.path().join("gone") } ] })
            .to_string(),
        );
        write(
            &gog.join("goggame-1453375253.info"),
            r#"{"name":"Stardew Valley","playTasks":[
                {"isPrimary":false,"path":"Docs.exe"},
                {"isPrimary":true,"path":"Stardew Valley.exe"}]}"#,
        );
        write(
            &root.join("nile_config/nile/installed.json"),
            &serde_json::json!([{ "id": "amzn1.q", "path": amazon }]).to_string(),
        );
        write(
            &root.join("sideload_apps/library.json"),
            &serde_json::json!({ "games": [{ "app_name": "abc", "title": "Doki Doki",
                "install": { "executable": added.join("DDLC.exe") } }] })
            .to_string(),
        );

        let games = heroic(&root);
        let by = |store: &str| games.iter().find(|g| g.store == store).unwrap();
        assert_eq!(games.len(), 4, "{games:?}");
        assert_eq!(by("epic").name, "Hades");
        assert_eq!(
            by("epic").uri.as_deref(),
            Some("heroic://launch?appName=Min&runner=legendary")
        );
        assert!(by("epic")
            .exe
            .as_deref()
            .unwrap()
            .ends_with("x64/Hades.exe"));
        assert_eq!(by("gog").name, "Stardew Valley");
        assert!(by("gog")
            .exe
            .as_deref()
            .unwrap()
            .ends_with("Stardew Valley.exe"));
        assert_eq!(by("amazon").name, "Quake");
        assert_eq!(by("other").install_dir, added.to_string_lossy());
    }

    #[test]
    fn lutris_reads_its_game_files() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Games/celeste");
        std::fs::create_dir_all(&game).unwrap();
        write(
            &tmp.path().join("games/celeste-1700000000.yml"),
            &format!("game:\n  exe: Celeste\n  working_dir: {}\n", game.display()),
        );
        let f4 = tmp.path().join("Games/fallout-4");
        std::fs::create_dir_all(&f4).unwrap();
        write(
            &tmp.path().join("games/fallout-4.yml"),
            &format!(
                "name: Fallout 4\ngame:\n  exe: Fallout4.exe\n  working_dir: {}\n",
                f4.display()
            ),
        );
        // Uninstalled folder must be dropped.
        write(
            &tmp.path().join("games/gone-1700000000.yml"),
            &format!(
                "game:\n  exe: x.exe\n  working_dir: {}\n",
                tmp.path().join("missing").display()
            ),
        );
        write(&tmp.path().join("games/broken-1.yml"), "game: [");
        let games = lutris(&tmp.path().join("games"));
        assert_eq!(games.len(), 2, "{games:?}");
        let celeste = games.iter().find(|g| g.id == "celeste").unwrap();
        assert_eq!(celeste.uri.as_deref(), Some("lutris:rungame/celeste"));
        assert_eq!(
            celeste.exe.as_deref(),
            Some(game.join("Celeste").to_string_lossy().as_ref())
        );
        let fallout = games.iter().find(|g| g.id == "fallout-4").unwrap();
        assert_eq!(fallout.name, "Fallout 4");
    }

    #[test]
    fn find_prefers_the_catalogued_folder() {
        let entry = |name: &str, dir: &str| Installed {
            store: "epic".into(),
            via: "epic".into(),
            id: name.into(),
            name: name.into(),
            install_dir: dir.into(),
            exe: None,
            uri: None,
            prefix: None,
        };
        let all = vec![
            entry("Hades II", "/g/Hades2"),
            entry("Something", "/g/HadesGame"),
        ];
        let dirs = vec!["HadesGame".to_string()];
        assert_eq!(
            find(&all, "hades", "Hades", &dirs, None, &[]).unwrap().name,
            "Something"
        );
        assert_eq!(
            find(&all, "hades-ii", "Hades II", &[], None, &[])
                .unwrap()
                .name,
            "Hades II"
        );
        assert!(find(&all, "hades", "Hades", &[], None, &[]).is_none());
    }

    // Its paths are absolute only where these files exist.
    #[cfg(not(windows))]
    #[test]
    fn parses_desktop_targets() {
        let desktop = "[Desktop Entry]\nType=Application\nName=Celeste\nExec=env FOO=1 \"/games/Celeste/Celeste\" %f\n";
        let (name, exe) = parse_desktop_entry(desktop).unwrap();
        assert_eq!(name, "Celeste");
        assert_eq!(exe, PathBuf::from("/games/Celeste/Celeste"));
        assert!(parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=Hades\nExec=steam steam://rungameid/1145360\n"
        )
        .is_none());
    }

    #[test]
    fn parses_lnk_targets() {
        let mut lnk = vec![0u8; 0x4C];
        lnk[0..4].copy_from_slice(&0x4Cu32.to_le_bytes());
        lnk[4..20].copy_from_slice(&[
            0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x46,
        ]);
        lnk[0x14..0x18].copy_from_slice(&0x02u32.to_le_bytes()); // HasLinkInfo
        let path_bytes = b"D:\\Games\\Hades\\Hades.exe\0";
        let mut info = vec![0u8; 0x1C];
        let base_off = info.len() as u32;
        info.extend_from_slice(path_bytes);
        let suf_off = info.len() as u32;
        info.push(0);
        let info_size = info.len() as u32;
        info[0..4].copy_from_slice(&info_size.to_le_bytes());
        info[4..8].copy_from_slice(&0x1Cu32.to_le_bytes());
        info[8..12].copy_from_slice(&0x01u32.to_le_bytes());
        info[0x10..0x14].copy_from_slice(&base_off.to_le_bytes());
        info[0x18..0x1C].copy_from_slice(&suf_off.to_le_bytes());
        lnk.extend_from_slice(&info);
        assert_eq!(
            parse_lnk_target(&lnk).as_deref(),
            Some(r"D:\Games\Hades\Hades.exe")
        );
    }

    #[test]
    fn faugus_and_bottles_and_unifideck_read_exes() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("Game/Game.exe");
        write(&exe, "");
        let pfx = tmp.path().join("pfx");
        std::fs::create_dir_all(pfx.join("drive_c")).unwrap();
        let fg = serde_json::json!([
            {"title": "My Game", "path": exe, "prefix": pfx, "gameid": "g1"}
        ])
        .to_string();
        let got_fg = faugus_from_json(&fg, tmp.path());
        assert_eq!(got_fg.len(), 1);
        assert_eq!(got_fg[0].via, "faugus");
        assert_eq!(
            got_fg[0].prefix.as_deref(),
            Some(pfx.to_string_lossy().as_ref())
        );

        let byml = format!(
            "External_Programs:\n  abc:\n    name: My Game\n    path: {}\n",
            exe.display()
        );
        let got_b = bottles_from_yaml(&byml, &pfx, tmp.path());
        assert_eq!(got_b.len(), 1);
        assert_eq!(got_b[0].via, "bottles");

        let umap = format!(
            "gog:42={}\t{}\t12345\n",
            exe.display(),
            tmp.path().join("Game").display()
        );
        let got_u = unifideck_from_map(&umap);
        assert_eq!(got_u.len(), 1);
        assert_eq!(got_u[0].via, "unifideck");
    }

    #[test]
    fn guess_install_dir_matches_case_insensitively() {
        let tmp = tempfile::tempdir().unwrap();
        let game_dir = tmp.path().join("stardewvalley");
        std::fs::create_dir_all(&game_dir).unwrap();
        let got = guess_install_dir_in(
            &[tmp.path().to_path_buf()],
            &["Stardew Valley".into()],
            "Stardew Valley",
        );
        assert_eq!(got, Some(game_dir));
    }

    #[test]
    fn parses_ea_ubisoft_and_battlenet_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let ea_dir = tmp.path().join("Mass Effect");
        std::fs::create_dir_all(&ea_dir).unwrap();
        let xml = r#"<DiPManifest>
            <contentIDs><contentID>Origin.OFR.50.0001</contentID></contentIDs>
            <gameTitles><gameTitle locale="en_US">Mass Effect &amp; Andromeda</gameTitle></gameTitles>
            <runtime><launcher><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA\Install Dir]\Game.exe</filePath></launcher></runtime>
        </DiPManifest>"#;
        let ea = parse_ea_installerdata(xml, &ea_dir).unwrap();
        assert_eq!(ea.via, "ea");
        assert_eq!(ea.name, "Mass Effect & Andromeda");
        assert_eq!(
            ea.uri.as_deref(),
            Some("origin2://game/launch?offerIds=Origin.OFR.50.0001")
        );
        assert!(ea.exe.as_deref().unwrap().ends_with("Game.exe"));

        let ubi_dir = tmp.path().join("Assassin's Creed Valhalla");
        std::fs::create_dir_all(&ubi_dir).unwrap();
        let ubi = ubisoft_entry("5269", &ubi_dir).unwrap();
        assert_eq!(ubi.uri.as_deref(), Some("uplay://launch/5269/0"));
        assert_eq!(ubi.name, "Assassin's Creed Valhalla");

        let bnet_dir = tmp.path().join("Diablo IV");
        std::fs::create_dir_all(&bnet_dir).unwrap();
        let bnet = battlenet_entry(
            "Diablo IV",
            &bnet_dir,
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=fenris"#,
        )
        .unwrap();
        assert_eq!(bnet.uri.as_deref(), Some("battlenet://Fen"));
        assert!(battlenet_entry("Battle.net", &bnet_dir, "Battle.net --uid=battle.net").is_none());
    }

    #[tokio::test]
    async fn reads_itch_receipt_and_toml_action() {
        use async_compression::tokio::write::GzipEncoder;
        use tokio::io::AsyncWriteExt;

        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("celeste");
        let itch = game.join(".itch");
        std::fs::create_dir_all(&itch).unwrap();
        write(&game.join("Celeste"), "");
        write(
            &game.join(".itch.toml"),
            "[[actions]]\nname = \"play\"\npath = \"Celeste\"\n",
        );
        let receipt = br#"{"game":{"id":42817,"title":"Celeste"}}"#;
        let mut enc = GzipEncoder::new(Vec::new());
        enc.write_all(receipt).await.unwrap();
        enc.shutdown().await.unwrap();
        std::fs::write(itch.join("receipt.json.gz"), enc.into_inner()).unwrap();

        let got = itch_from_dir(&game).unwrap();
        assert_eq!(got.via, "itch");
        assert_eq!(got.id, "42817");
        assert_eq!(got.name, "Celeste");
        assert_eq!(got.uri.as_deref(), Some("itch://games/42817"));
        assert_eq!(
            got.exe.as_deref(),
            Some(game.join("Celeste").to_string_lossy().as_ref())
        );
    }
}
