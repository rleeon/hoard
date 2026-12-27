//! Starting a game: how each one opens, what goes around it, and what Hoard
//! knows about where it lives (install folder, Wine prefixes, Steam's side).
//!
//! The service answers for it (`Request::GameLaunch` and friends) and the CLI
//! falls back to these same functions without one, so `hoard play` and the
//! app's Play button never disagree. A client only starts the process: the
//! game has to come up in the user's graphical session, which the service may
//! not be part of.
//!
//! Options are kept per game in `launch.json` next to `state.json`. For a game
//! Steam opens, they reach it through Hoard sitting in front of `%command%`
//! (`steam::wrap`), so they hold however the game is started.

pub mod binkv;
pub mod compat;
pub mod compat_tools;
pub mod diagnose;
mod elevate;
pub mod history;
mod host;
pub mod kv;
pub mod opened;
pub mod pick;
pub mod picked;
pub mod run;
pub mod steam;
pub mod steam_setup;
pub mod stop;
pub mod stores;

pub use stop::{stop, StopResult};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::CliConfig;
use crate::manifest::Os;
use steam::SteamKey;

// ---- what the user chose

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchConfig {
    /// A program picked by hand, which wins over anything found.
    pub program: Option<String>,
    /// Arguments for the game, as typed (see [`split_args`]).
    pub args: String,
    pub env: BTreeMap<String, String>,
    pub gamemode: bool,
    pub mangohud: bool,
    pub fps_limit: Option<u32>,
    pub gamescope: bool,
    pub gamescope_width: Option<u32>,
    pub gamescope_height: Option<u32>,
    pub gamescope_fullscreen: bool,
    pub proton: ProtonFlags,
    /// Run and waited for before the game starts.
    pub before: Option<String>,
    /// Run once the game has closed.
    pub after: Option<String>,
    /// Bring a newer cloud version down before the game opens.
    pub cloud_first: bool,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        LaunchConfig {
            program: None,
            args: String::new(),
            env: BTreeMap::new(),
            gamemode: false,
            mangohud: false,
            fps_limit: None,
            gamescope: false,
            gamescope_width: None,
            gamescope_height: None,
            gamescope_fullscreen: false,
            proton: ProtonFlags::default(),
            before: None,
            after: None,
            cloud_first: true,
        }
    }
}

/// Proton's own switches, each an environment variable it reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProtonFlags {
    pub wayland: bool,
    pub wined3d: bool,
    pub nvapi: bool,
    pub no_esync: bool,
    pub no_fsync: bool,
    pub log: bool,
}

impl LaunchConfig {
    /// One `key=value` from the command line (`hoard launch set`). An empty
    /// value clears the key; `env.NAME=` removes that variable.
    pub fn apply(&mut self, key: &str, value: &str) -> Result<()> {
        fn on(v: &str) -> Result<bool> {
            match v.to_ascii_lowercase().as_str() {
                "on" | "true" | "1" | "yes" => Ok(true),
                "off" | "false" | "0" | "no" | "" => Ok(false),
                other => bail!("`{other}` is not on or off"),
            }
        }
        fn num(v: &str) -> Result<Option<u32>> {
            if v.is_empty() || v.eq_ignore_ascii_case("off") {
                return Ok(None);
            }
            Ok(Some(
                v.parse()
                    .with_context(|| format!("`{v}` is not a number"))?,
            ))
        }
        fn text(v: &str) -> Option<String> {
            (!v.trim().is_empty()).then(|| v.trim().to_string())
        }
        if let Some(name) = key.strip_prefix("env.") {
            if name.is_empty() || name.contains(['=', ' ']) {
                bail!("`{name}` is not a variable name");
            }
            match text(value) {
                Some(v) => self.env.insert(name.to_string(), v),
                None => self.env.remove(name),
            };
            return Ok(());
        }
        match key {
            "program" => self.program = text(value),
            "args" => self.args = value.trim().to_string(),
            "gamemode" => self.gamemode = on(value)?,
            "mangohud" => self.mangohud = on(value)?,
            "fps_limit" => self.fps_limit = num(value)?,
            "gamescope" => self.gamescope = on(value)?,
            "gamescope_width" => self.gamescope_width = num(value)?,
            "gamescope_height" => self.gamescope_height = num(value)?,
            "gamescope_fullscreen" => self.gamescope_fullscreen = on(value)?,
            "proton.wayland" => self.proton.wayland = on(value)?,
            "proton.wined3d" => self.proton.wined3d = on(value)?,
            "proton.nvapi" => self.proton.nvapi = on(value)?,
            "proton.no_esync" => self.proton.no_esync = on(value)?,
            "proton.no_fsync" => self.proton.no_fsync = on(value)?,
            "proton.log" => self.proton.log = on(value)?,
            "before" => self.before = text(value),
            "after" => self.after = text(value),
            "cloud_first" => self.cloud_first = on(value)?,
            other => bail!("unknown setting `{other}`"),
        }
        Ok(())
    }

    /// Anything that only reaches a Steam game with Hoard in front of it.
    pub fn needs_runner(&self) -> bool {
        let plain = LaunchConfig {
            program: self.program.clone(),
            cloud_first: self.cloud_first,
            ..LaunchConfig::default()
        };
        *self != plain
    }
}

fn config_file() -> Result<PathBuf> {
    Ok(CliConfig::state_dir()?.join("launch.json"))
}

pub fn load_all() -> BTreeMap<String, LaunchConfig> {
    config_file()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn config_for(slug: &str) -> LaunchConfig {
    load_all().remove(slug).unwrap_or_default()
}

/// Keeps `config` for `slug`; the defaults drop the entry.
pub fn set_config(slug: &str, config: &LaunchConfig) -> Result<()> {
    let mut all = load_all();
    if *config == LaunchConfig::default() {
        all.remove(slug);
    } else {
        all.insert(slug.to_string(), config.clone());
    }
    let path = config_file()?;
    crate::atomic_write::write_atomic(&path, &serde_json::to_vec_pretty(&all)?)
}

// ---- where the game lives

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrefixKind {
    Proton,
    Wine,
}

/// A Wine prefix: the folder that stands in for a Windows drive. Proton's sit
/// in Steam's `compatdata/<appid>/pfx`; Lutris, Bottles, Heroic and a bare
/// `wine` keep theirs anywhere, always with a `drive_c` inside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefix {
    pub kind: PrefixKind,
    pub root: String,
    /// The `compatdata` folder's number, for a Proton prefix.
    #[serde(default)]
    pub steam_id: Option<u64>,
}

/// The prefix a path sits in, or `None` for a path outside any.
pub fn prefix_of(path: &str) -> Option<Prefix> {
    let p = path.replace('\\', "/");
    if let Some(at) = p.find("/compatdata/") {
        let rest = &p[at + "/compatdata/".len()..];
        let (id, tail) = rest.split_once('/').unwrap_or((rest, ""));
        if !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && (tail == "pfx" || tail.starts_with("pfx/"))
        {
            let end = at + "/compatdata/".len() + id.len() + "/pfx".len();
            return Some(Prefix {
                kind: PrefixKind::Proton,
                root: p[..end].to_string(),
                steam_id: id.parse().ok(),
            });
        }
    }
    let (at, _) = p.match_indices("/drive_c").find(|&(at, _)| {
        let after = &p[at + "/drive_c".len()..];
        at > 0 && (after.is_empty() || after.starts_with('/'))
    })?;
    Some(Prefix {
        kind: PrefixKind::Wine,
        root: p[..at].to_string(),
        steam_id: None,
    })
}

fn prefixes_in<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<Prefix> {
    let mut out: Vec<Prefix> = Vec::new();
    for p in paths.into_iter().filter_map(prefix_of) {
        if !out.iter().any(|o| o.root == p.root) {
            out.push(p);
        }
    }
    out
}

// ---- how the game opens

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Opener {
    /// A program to start. `wine` when it is a Windows program on a system
    /// that runs those through Wine; `guessed` when Hoard picked it
    /// automatically (`source`: `played`, `folder`, `path`, or `shortcut`).
    Program {
        program: String,
        wine: bool,
        #[serde(default)]
        guessed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
    },
    /// Steam opens it. `installed` is false for a game Steam knows but this
    /// machine does not have: Steam then offers to install it.
    Steam { app_id: u64, installed: bool },
    /// A non-Steam game added to Steam: Steam opens it with its Proton build
    /// and its options.
    Shortcut {
        app_id: u32,
        name: String,
        exe: String,
    },
    /// The launcher that installed it starts it (see [`stores`]): `uri` when
    /// it has a link for that, else its `exe` is started like a program.
    Store {
        store: String,
        via: String,
        name: String,
        uri: Option<String>,
        exe: Option<String>,
    },
    /// Nothing yet: the Launch tab asks for a program.
    Nothing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tools {
    pub gamemode: bool,
    pub mangohud: bool,
    pub gamescope: bool,
    pub wine: bool,
    pub umu: bool,
}

/// Steam's side of a game it opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteamSide {
    pub key: SteamKey,
    /// The options as Steam has them, Hoard's part included.
    pub launch_options: String,
    /// Hoard sits in front of `%command%`.
    pub wrapped: bool,
    /// The Proton build picked for it; `None` is Steam's default.
    pub compat_tool: Option<String>,
    pub compat_tools: Vec<steam::CompatTool>,
    /// Steam is open now, so a change waits for it to close or closes it first.
    pub running: bool,
    /// Asked for with Steam open, and made when it closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<steam_setup::Change>,
    /// The Steam games open now, which close with it. Only looked for while a
    /// change waits: that is when closing Steam is on offer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_games: Vec<String>,
    /// Hoard can be put in front. Not from a Flatpak with no Hoard outside it:
    /// Steam cannot run what only exists in the sandbox.
    #[serde(default = "yes")]
    pub can_wrap: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameLaunch {
    pub slug: String,
    #[serde(default)]
    pub name: String,
    pub config: LaunchConfig,
    pub opener: Opener,
    /// What would open it with no program picked, so whoever clears the pick knows
    /// first that nothing else will. `None` from a service that does not say.
    #[serde(default)]
    pub automatic: Option<Opener>,
    pub install_dir: Option<String>,
    pub prefixes: Vec<Prefix>,
    pub steam: Option<SteamSide>,
    /// The game's Steam id as the catalogue knows it, installed or not: umu
    /// passes it to Proton, whose fixes for the game key on it.
    #[serde(default)]
    pub steam_app_id: Option<u64>,
    /// The launcher that installed it, when one did.
    #[serde(default)]
    pub store: Option<stores::Installed>,
    /// Programs in the install folder, likeliest first: what the Launch tab
    /// offers instead of a file dialog.
    #[serde(default)]
    pub candidates: Vec<pick::Candidate>,
    pub tools: Tools,
    /// `linux`, `windows` or `macos`: what the options can do depends on it.
    pub os: String,
}

/// Everything Hoard knows about how `slug` starts on this machine. Reads the
/// disk and, the first time, the catalogue: run it off any async loop.
pub fn info(slug: &str) -> Result<GameLaunch> {
    let os = Os::current();
    let config = config_for(slug);
    let (state, _) = crate::state::CliState::load_default()?;
    let saves: Vec<String> = state
        .saves
        .values()
        .filter(|s| s.game_slug == slug)
        .map(|s| s.local_path.to_string_lossy().into_owned())
        .collect();
    let detected = crate::library::load_detection_from_disk()
        .and_then(|c| c.report.games.into_iter().find(|g| g.slug == slug));
    let found: Vec<String> = detected
        .iter()
        .flat_map(|d| {
            d.found_paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .collect();
    let mut prefixes = if os == Os::Windows {
        Vec::new()
    } else {
        prefixes_in(saves.iter().chain(found.iter()).map(String::as_str))
    };

    let entry = hoard_manifest::ludusavi::find_by_slug(slug);
    let title_entry = entry
        .is_none()
        .then(|| hoard_manifest::ludusavi::find_title_by_slug(slug))
        .flatten();
    let display_name = detected
        .as_ref()
        .map(|d| d.display_name.clone())
        .or_else(|| entry.map(|e| e.display_name.to_string()))
        .or_else(|| title_entry.map(|t| t.display_name.to_string()))
        .unwrap_or_else(|| slug.to_string());
    let install_dirs: &[&str] = entry.map_or(&[], |e| e.install_dirs);
    let launch_exes: &[&str] = entry
        .map(|e| e.launch_exes)
        .or_else(|| title_entry.map(|t| t.launch_exes))
        .unwrap_or(&[]);
    let launch_paths: &[&str] = entry.map_or(&[], |e| e.launch_paths);
    let lutris_slug = entry.and_then(|e| e.lutris_slug);

    let catalog_app = detected
        .as_ref()
        .and_then(|d| d.steam_app_id)
        .or_else(|| entry.and_then(|e| e.steam_app_id))
        .or_else(|| title_entry.and_then(|t| t.steam_app_id));
    let mut steam_ids: Vec<u64> = Vec::new();
    if let Some(id) = catalog_app {
        steam_ids.push(id);
    }
    if let Some(e) = entry {
        for &id in e.steam_extra_ids {
            if !steam_ids.contains(&id) {
                steam_ids.push(id);
            }
        }
    }
    let libs = crate::steam::detect_steam_libraries(os);
    let steam_apps = crate::steam::list_installed_steam_games_in(&libs).unwrap_or_default();
    let installed = steam_ids
        .iter()
        .find_map(|id| steam_apps.iter().find(|a| a.app_id == *id))
        .or_else(|| {
            let wanted = [norm(slug), norm(&display_name)];
            steam_apps.iter().find(|a| {
                let n = norm(&a.name);
                n.len() >= 4 && wanted.contains(&n)
            })
        })
        .cloned();
    let shortcut = if installed.is_some() {
        None
    } else {
        let all = steam::shortcuts(&libs);
        // The prefix the saves sit in names the shortcut: Steam gives each one
        // its own `compatdata/<appid>`.
        prefixes
            .iter()
            .filter_map(|p| p.steam_id)
            .find_map(|id| all.iter().find(|s| u64::from(s.app_id) == id).cloned())
            .or_else(|| {
                // Otherwise its name, which is often the exe's (`REPO.exe`).
                let wanted = [
                    Some(norm(slug)),
                    Some(norm(&display_name)),
                    detected.as_ref().map(|d| norm(&d.display_name)),
                ];
                all.iter()
                    .find(|s| {
                        let name = norm(&s.name);
                        let name = name
                            .strip_suffix("exe")
                            .filter(|_| s.name.to_ascii_lowercase().ends_with(".exe"))
                            .unwrap_or(&name);
                        !name.is_empty() && wanted.iter().flatten().any(|w| w == name)
                    })
                    .cloned()
            })
    };

    let store = if installed.is_some() || shortcut.is_some() {
        None
    } else {
        let all = stores::installed(os);
        stores::find(
            &all,
            slug,
            &display_name,
            install_dirs,
            lutris_slug,
            launch_exes,
        )
        .cloned()
    };
    if os != Os::Windows {
        if let Some(root) = store.as_ref().and_then(|s| s.prefix.as_deref()) {
            if !prefixes.iter().any(|p| p.root == root) {
                prefixes.push(Prefix {
                    kind: PrefixKind::Wine,
                    root: root.to_string(),
                    steam_id: None,
                });
            }
        }
    }

    let learned = if installed.is_some() || shortcut.is_some() {
        None
    } else {
        learned_exe(
            slug,
            &display_name,
            install_dirs,
            launch_exes,
            launch_paths,
            &saves,
            &found,
        )
    };
    let shortcut_dir = shortcut.as_ref().and_then(|s| {
        let start = steam::unquote(&s.start_dir);
        if !start.is_empty() && Path::new(start).is_dir() {
            return Some(PathBuf::from(start));
        }
        let exe = steam::unquote(&s.exe);
        Path::new(exe)
            .parent()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
    });
    let learned_dir = learned
        .as_deref()
        .and_then(|exe| install_dir_of_exe(exe, install_dirs));

    let known_dir = detected
        .as_ref()
        .and_then(|d| d.install_dir.clone())
        .or_else(|| installed.as_ref().map(|a| a.install_dir.clone()))
        .or(shortcut_dir)
        .or_else(|| store.as_ref().map(|s| PathBuf::from(&s.install_dir)))
        .or(learned_dir);
    let dir_guessed = known_dir.is_none();
    let install_dir = known_dir
        .or_else(|| stores::guess_install_dir(install_dirs, &display_name, os, &libs))
        .map(|p| as_on_disk(p).to_string_lossy().into_owned());
    // Steam starts its own games; for the rest the folder is searched.
    let mut candidates = match (&install_dir, installed.is_some() || shortcut.is_some()) {
        (Some(dir), false) => pick::candidates(
            Path::new(dir),
            &pick::Hints {
                name: &display_name,
                launch_exes,
                launch_paths,
                os,
            },
        ),
        _ => Vec::new(),
    };
    // A folder found by its name that holds nothing to run is what an
    // uninstall left behind: saves, a settings file.
    let install_dir = install_dir.filter(|_| !dir_guessed || !candidates.is_empty());
    let mut path_candidate: Option<String> = None;
    if os != Os::Windows && installed.is_none() && shortcut.is_none() {
        if let Some(c) = pick::on_path(slug, launch_exes) {
            if !candidates.iter().any(|have| have.path == c.path) {
                path_candidate = Some(c.path.clone());
                candidates.push(c);
                candidates.sort_by_key(|c| std::cmp::Reverse(c.score));
            }
        }
    }
    let learned_str = learned
        .as_ref()
        .map(|p| as_on_disk(p.clone()).to_string_lossy().into_owned());
    if let Some(ref lp) = learned_str {
        if !candidates.iter().any(|c| c.path == *lp) {
            candidates.insert(
                0,
                pick::Candidate {
                    path: lp.clone(),
                    score: 150,
                    native: os == Os::Windows || !is_windows_program(lp),
                },
            );
        }
    }
    let program = |program: &str, guessed: bool, source: Option<&str>| Opener::Program {
        program: program.to_string(),
        wine: os != Os::Windows && is_windows_program(program),
        guessed,
        source: source.map(str::to_string),
    };

    let automatic = if let Some(app) = &installed {
        Opener::Steam {
            app_id: app.app_id,
            installed: true,
        }
    } else if let Some(s) = &shortcut {
        Opener::Shortcut {
            app_id: s.app_id,
            name: s.name.clone(),
            exe: s.exe.clone(),
        }
    } else if let Some(s) = store
        .as_ref()
        .filter(|s| s.uri.is_some() || s.exe.is_some())
    {
        Opener::Store {
            store: s.store.clone(),
            via: s.via.clone(),
            name: s.name.clone(),
            uri: s.uri.clone(),
            exe: s.exe.clone(),
        }
    } else if let Some(ref lp) = learned_str {
        program(lp, true, Some("played"))
    } else if let Some(best) = candidates.first().filter(|c| c.score >= GUESS_FLOOR) {
        let src = if path_candidate.as_deref() == Some(best.path.as_str()) {
            "path"
        } else {
            "folder"
        };
        program(&best.path, true, Some(src))
    } else if let Some(exe) = stores::system_shortcut_exe(slug, &display_name, launch_exes, os) {
        let exe_s = as_on_disk(exe).to_string_lossy().into_owned();
        if !candidates.iter().any(|c| c.path == exe_s) {
            candidates.insert(
                0,
                pick::Candidate {
                    path: exe_s.clone(),
                    score: 80,
                    native: os == Os::Windows || !is_windows_program(&exe_s),
                },
            );
        }
        program(&exe_s, true, Some("shortcut"))
    } else if let Some(id) = catalog_app {
        Opener::Steam {
            app_id: id,
            installed: false,
        }
    } else {
        Opener::Nothing
    };
    let opener = match &config.program {
        Some(p) => program(p, false, None),
        None => automatic.clone(),
    };

    let key = match &opener {
        Opener::Steam {
            app_id,
            installed: true,
        } => Some(SteamKey::App(*app_id)),
        Opener::Shortcut { app_id, .. } => Some(SteamKey::Shortcut(*app_id)),
        _ => None,
    };
    let steam = key.map(|key| {
        let launch_options = steam::launch_options(&libs, key);
        let running = steam::running();
        let waiting = steam_setup::waiting_for(slug);
        SteamSide {
            key,
            wrapped: steam::wrapped_game(&launch_options).is_some(),
            launch_options,
            compat_tool: (os == Os::Linux)
                .then(|| steam::compat_tool(&libs, key))
                .flatten(),
            compat_tools: if os == Os::Linux {
                steam::compat_tools(&libs)
            } else {
                Vec::new()
            },
            open_games: if running && waiting.is_some() {
                stop::open_games(&steam_apps)
            } else {
                Vec::new()
            },
            running,
            waiting,
            can_wrap: !crate::install::running_under_flatpak() || runner_binary().is_ok(),
        }
    });

    Ok(GameLaunch {
        slug: slug.to_string(),
        name: display_name,
        config,
        opener,
        automatic: Some(automatic),
        install_dir,
        prefixes,
        steam,
        steam_app_id: catalog_app,
        store,
        candidates,
        tools: tools(os),
        os: match os {
            Os::Linux => "linux",
            Os::Windows => "windows",
            Os::Mac => "macos",
        }
        .to_string(),
    })
}

/// Scans a user-chosen folder for `slug`'s likeliest executables using its
/// catalogue hints.
pub fn pick_in_folder(slug: &str, dir: &Path) -> Result<Vec<pick::Candidate>> {
    if !dir.is_dir() {
        bail!("{} isn't a folder", dir.display());
    }
    let entry = hoard_manifest::ludusavi::find_by_slug(slug);
    let title_entry = entry
        .is_none()
        .then(|| hoard_manifest::ludusavi::find_title_by_slug(slug))
        .flatten();
    let display_name = entry
        .map(|e| e.display_name)
        .or_else(|| title_entry.map(|t| t.display_name))
        .unwrap_or(slug);
    let launch_exes: &[&str] = entry
        .map(|e| e.launch_exes)
        .or_else(|| title_entry.map(|t| t.launch_exes))
        .unwrap_or(&[]);
    let launch_paths: &[&str] = entry.map_or(&[], |e| e.launch_paths);
    Ok(pick::candidates(
        dir,
        &pick::Hints {
            name: display_name,
            launch_exes,
            launch_paths,
            os: Os::current(),
        },
    ))
}

/// Minimum correlation hits before accepting an observed executable based only
/// on its file stem or folder name rather than a catalogue match.
const LEARNED_NAME_MIN_HITS: u32 = 3;

const BIN_SUBDIRS: &[&str] = &[
    "bin", "binaries", "win64", "win32", "x64", "x86", "x86_64", "shipping", "release", "retail",
];

/// An executable `hoardd` already observed running for this game: first the
/// process attributed to its save folder in `correlation.json` (only when
/// corroborated against this game so stray writes cannot pin unrelated tools),
/// then any unique catalogue executable recorded running.
fn learned_exe(
    slug: &str,
    display_name: &str,
    install_dirs: &[&str],
    launch_exes: &[&str],
    launch_paths: &[&str],
    saves: &[String],
    found: &[String],
) -> Option<PathBuf> {
    let path = crate::correlation::CorrelationStore::default_path().ok()?;
    if !path.is_file() {
        return None;
    }
    let store = crate::correlation::CorrelationStore::load(&path);
    for dir in saves.iter().chain(found.iter()) {
        let Some(obs) = store.signal_for(Path::new(dir)) else {
            continue;
        };
        let Some(exe) = obs.exe.as_deref() else {
            continue;
        };
        if exe.is_file()
            && crate::correlation::is_game_like(&obs.process_name, Some(exe))
            && exe_matches_game(
                exe,
                slug,
                display_name,
                install_dirs,
                launch_exes,
                launch_paths,
                obs.hits,
            )
        {
            return Some(exe.to_path_buf());
        }
    }
    for exe in store.launched_exes() {
        if !exe.is_file() {
            continue;
        }
        let Some(leaf) = exe.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        if pick::is_never_game_name(leaf) {
            continue;
        }
        if hoard_manifest::ludusavi::find_by_exe(&exe.to_string_lossy())
            .is_some_and(|e| e.slug == slug)
        {
            return Some(exe.to_path_buf());
        }
    }
    None
}

fn exe_matches_game(
    exe: &Path,
    slug: &str,
    display_name: &str,
    install_dirs: &[&str],
    launch_exes: &[&str],
    launch_paths: &[&str],
    hits: u32,
) -> bool {
    let Some(leaf) = exe.file_name().and_then(|f| f.to_str()) else {
        return false;
    };
    if pick::is_never_game_name(leaf) || hoard_manifest::ludusavi::is_shared_exe(leaf) {
        return false;
    }
    let exe_str = exe.to_string_lossy();
    let owner = hoard_manifest::ludusavi::find_by_exe(&exe_str).map(|e| e.slug);
    if owner.is_some_and(|other| other != slug) {
        return false;
    }
    let slash_lower = exe_str.replace('\\', "/").to_ascii_lowercase();
    let strong = owner == Some(slug)
        || launch_exes.iter().any(|x| x.eq_ignore_ascii_case(leaf))
        || launch_paths
            .iter()
            .any(|rel| slash_lower.ends_with(&format!("/{}", rel.to_ascii_lowercase())));
    if strong {
        return hits >= 1;
    }
    if hits < LEARNED_NAME_MIN_HITS {
        return false;
    }
    let mut candidates: Vec<&str> = Vec::new();
    if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
        candidates.push(stem);
    }
    for dir in exe_ancestors(exe) {
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            candidates.push(name);
        }
    }
    let refs = [slug, display_name]
        .into_iter()
        .chain(install_dirs.iter().copied());
    for reference in refs {
        if candidates.iter().any(|c| label_matches(c, reference)) {
            return true;
        }
    }
    false
}

fn exe_ancestors(exe: &Path) -> Vec<&Path> {
    exe.ancestors()
        .skip(1)
        .take(6)
        .take_while(|d| {
            d.file_name().is_some()
                && !crate::roots::is_games_collection(d)
                && crate::junkdirs::dangerous_sync_root(d).is_none()
        })
        .collect()
}

fn label_tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

fn label_matches(candidate: &str, reference: &str) -> bool {
    let cn = norm(candidate);
    let rn = norm(reference);
    if rn.len() < 3 || cn.is_empty() {
        return false;
    }
    if cn == rn {
        return true;
    }
    if rn.len() >= 5
        && cn
            .strip_prefix(&rn)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    {
        return true;
    }
    if rn.len() < 4 {
        return false;
    }
    let ref_toks = label_tokens(reference);
    let cand_toks = label_tokens(candidate);
    !ref_toks.is_empty() && ref_toks.iter().all(|t| cand_toks.iter().any(|c| c == t))
}

fn install_dir_of_exe(exe: &Path, install_dirs: &[&str]) -> Option<PathBuf> {
    let climb = exe_ancestors(exe);
    if let Some(named) = climb.iter().find(|d| {
        d.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| install_dirs.iter().any(|want| want.eq_ignore_ascii_case(n)))
    }) {
        return Some(named.to_path_buf());
    }
    climb
        .iter()
        .find(|d| {
            d.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !BIN_SUBDIRS.contains(&n.to_ascii_lowercase().as_str()))
        })
        .or_else(|| climb.first())
        .map(|d| d.to_path_buf())
}

/// A guess this sure starts the game on its own: a name like the game's or
/// the catalogue's executable. Below it, the Launch tab asks.
const GUESS_FLOOR: i32 = 20;

fn norm(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_windows_program(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    [".exe", ".bat", ".cmd", ".msi", ".lnk"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Arguments appended after `wine` or `umu-run` so batch scripts, installers
/// and shortcuts actually execute and wait for completion.
fn windows_runner_args(program: &str) -> Vec<String> {
    let lower = program.to_ascii_lowercase();
    if lower.ends_with(".bat") || lower.ends_with(".cmd") {
        vec!["cmd".into(), "/c".into(), program.to_string()]
    } else if lower.ends_with(".msi") {
        vec!["msiexec".into(), "/i".into(), program.to_string()]
    } else if lower.ends_with(".lnk") {
        vec![
            "start".into(),
            "/wait".into(),
            "/unix".into(),
            program.to_string(),
        ]
    } else {
        vec![program.to_string()]
    }
}

/// Checks a manually picked launch program (shared by desktop and CLI).
pub fn validate_program(program: &str) -> Result<()> {
    let p = Path::new(program);
    let mac_bundle = Os::current() == Os::Mac && is_mac_app_bundle(p);
    if !p.is_absolute() || (!p.is_file() && !mac_bundle) {
        bail!("{program} isn't a program");
    }
    Ok(())
}

/// The folder as the disk spells it. Steam on Windows keeps its own path in
/// lower case with forward slashes (`c:/program files (x86)/steam`), and the
/// games under it inherit that.
#[cfg(windows)]
fn as_on_disk(p: PathBuf) -> PathBuf {
    match std::fs::canonicalize(&p) {
        Ok(real) => {
            let s = real.to_string_lossy();
            match s.strip_prefix(r"\\?\") {
                Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
                _ => p,
            }
        }
        Err(_) => p,
    }
}

#[cfg(not(windows))]
fn as_on_disk(p: PathBuf) -> PathBuf {
    p
}

fn tools(os: Os) -> Tools {
    if os != Os::Linux {
        return Tools::default();
    }
    Tools {
        gamemode: on_path("gamemoderun"),
        mangohud: on_path("mangohud"),
        gamescope: on_path("gamescope"),
        wine: on_path("wine"),
        umu: compat_tools::umu_command().is_some(),
    }
}

pub fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
        .unwrap_or(false)
}

// ---- what goes around the game

/// The game's command with Hoard's options around it: variables to add, what
/// goes in front, what goes after.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrapping {
    pub env: BTreeMap<String, String>,
    /// gamescope and its arguments, through `--`. Outermost: it draws the game.
    #[serde(default)]
    pub gamescope: Vec<String>,
    /// MangoHud, for a game without gamescope (gamescope draws it itself,
    /// `--mangoapp`).
    #[serde(default)]
    pub overlay: Vec<String>,
    /// Right in front of the game: GameMode, so it is the game it registers.
    pub front: Vec<String>,
    pub back: Vec<String>,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl Wrapping {
    /// `argv` with everything around it. Steam's Game Mode is gamescope with
    /// its own overlay already, and one inside another breaks the picture:
    /// there both stay out. Only the process that starts the game can tell,
    /// so this asks its own environment.
    pub fn around(&self, argv: &[String]) -> Vec<String> {
        let game_mode = std::env::var("SteamDeck").as_deref() == Ok("1");
        self.around_with(argv, game_mode, |bin| {
            let ok =
                Path::new(bin).components().count() > 1 && Path::new(bin).is_file() || on_path(bin);
            if !ok {
                tracing::warn!(tool = bin, "run: wrapper is not installed; skipping");
            }
            ok
        })
    }

    #[cfg(test)]
    fn around_in(&self, argv: &[String], game_mode: bool) -> Vec<String> {
        self.around_with(argv, game_mode, |_| true)
    }

    fn around_with(
        &self,
        argv: &[String],
        game_mode: bool,
        mut has: impl FnMut(&str) -> bool,
    ) -> Vec<String> {
        let mut out = Vec::new();
        if !game_mode {
            let use_gamescope = self.gamescope.first().is_some_and(|b| has(b));
            if use_gamescope {
                out.extend(self.gamescope.iter().cloned());
            } else if self.overlay.first().is_some_and(|b| has(b)) {
                out.extend(self.overlay.iter().cloned());
            }
        }
        if self.front.first().is_some_and(|b| has(b)) {
            out.extend(self.front.iter().cloned());
        }
        out.extend(argv.iter().chain(&self.back).cloned());
        out
    }
}

pub fn wrapping(config: &LaunchConfig, os: Os) -> Wrapping {
    let mut env = BTreeMap::new();
    let (mut gamescope, mut overlay, mut front) = (Vec::new(), Vec::new(), Vec::new());
    if os == Os::Linux {
        let set = |env: &mut BTreeMap<String, String>, k: &str, v: String| {
            env.insert(k.to_string(), v);
        };
        let p = &config.proton;
        for (on, key) in [
            (p.wayland, "PROTON_ENABLE_WAYLAND"),
            (p.wined3d, "PROTON_USE_WINED3D"),
            (p.nvapi, "PROTON_ENABLE_NVAPI"),
            (p.nvapi, "DXVK_ENABLE_NVAPI"),
            (p.no_esync, "PROTON_NO_ESYNC"),
            (p.no_fsync, "PROTON_NO_FSYNC"),
            (p.log, "PROTON_LOG"),
        ] {
            if on {
                set(&mut env, key, "1".into());
            }
        }
        if let Some(fps) = config.fps_limit {
            // DXVK caps a Windows game under Proton on its own; MangoHud and
            // gamescope cap anything they draw over.
            set(&mut env, "DXVK_FRAME_RATE", fps.to_string());
            if config.mangohud {
                set(&mut env, "MANGOHUD_CONFIG", format!("fps_limit={fps}"));
            }
        }
        if config.gamescope {
            gamescope.push("gamescope".to_string());
            if let (Some(w), Some(h)) = (config.gamescope_width, config.gamescope_height) {
                gamescope.extend(["-W".into(), w.to_string(), "-H".into(), h.to_string()]);
            }
            if config.gamescope_fullscreen {
                gamescope.push("-f".into());
            }
            if let Some(fps) = config.fps_limit {
                gamescope.extend(["-r".into(), fps.to_string()]);
            }
            if config.mangohud {
                gamescope.push("--mangoapp".into());
            }
            gamescope.push("--".into());
        }
        if config.mangohud {
            // `--dlsym` reaches OpenGL games that look their functions up.
            overlay.extend(["mangohud".to_string(), "--dlsym".to_string()]);
        }
        if config.gamemode {
            front.push("gamemoderun".to_string());
        }
    }
    // The user's own variables win over the switches.
    env.extend(config.env.iter().map(|(k, v)| (k.clone(), v.clone())));
    Wrapping {
        env,
        gamescope,
        overlay,
        front,
        back: split_args(&config.args),
        before: config.before.clone(),
        after: config.after.clone(),
    }
}

/// How the Play button starts the game: a Steam address, or a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Start {
    Uri {
        uri: String,
    },
    /// The game's own command, without Hoard's options: the client hands it
    /// to `hoard run`, which adds them.
    Command {
        argv: Vec<String>,
        cwd: Option<String>,
        env: BTreeMap<String, String>,
    },
}

/// What the Play button does for a game, from [`info`].
pub fn start(info: &GameLaunch) -> Result<Start> {
    Ok(match &info.opener {
        // Steam would offer to sell a game bought elsewhere all over again.
        Opener::Steam {
            installed: false, ..
        } => bail!("Steam has no copy of it installed here"),
        Opener::Steam { app_id, .. } => Start::Uri {
            uri: format!("steam://rungameid/{app_id}"),
        },
        Opener::Shortcut { app_id, .. } => Start::Uri {
            uri: format!(
                "steam://rungameid/{}",
                SteamKey::Shortcut(*app_id).rungameid()
            ),
        },
        Opener::Store { uri: Some(uri), .. } => Start::Uri { uri: uri.clone() },
        Opener::Store { exe: Some(exe), .. } => program_start(
            info,
            exe,
            Os::current() != Os::Windows && is_windows_program(exe),
        )?,
        Opener::Store { name, .. } => bail!("{name}: its launcher has no way to start it"),
        Opener::Program { program, wine, .. } => program_start(info, program, *wine)?,
        Opener::Nothing => bail!("no way to open this game yet"),
    })
}

pub fn is_mac_app_bundle(path: &Path) -> bool {
    path.is_dir()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

fn program_start(info: &GameLaunch, program: &str, wine: bool) -> Result<Start> {
    let path = Path::new(program);
    let mac_bundle = Os::current() == Os::Mac && is_mac_app_bundle(path);
    if !mac_bundle && !path.is_file() {
        bail!("{program} is gone");
    }
    if mac_bundle {
        let mut argv = vec!["open".into(), "-W".into(), "-a".into(), program.to_string()];
        if !info.config.args.trim().is_empty() {
            argv.push("--args".into());
        }
        return Ok(Start::Command {
            argv,
            cwd: path.parent().map(|p| p.to_string_lossy().into_owned()),
            env: BTreeMap::new(),
        });
    }
    let mut env = BTreeMap::new();
    let mut argv = Vec::new();
    if wine {
        // A Windows program on Linux: umu runs it under Proton with the
        // game fixes, plain Wine otherwise, in the game's own prefix
        // when Hoard knows one.
        let prefix = info.prefixes.first().map(|p| p.root.clone());
        if let Some(umu) = info.tools.umu.then(compat_tools::umu_command).flatten() {
            argv.push(umu);
            // A GE-Proton Hoard or the user put in place, unless a variable of
            // the game's says otherwise; with none, umu downloads its own.
            if !info.config.env.contains_key("PROTONPATH") {
                if let Some(p) = compat_tools::newest_proton() {
                    env.insert("PROTONPATH".into(), p.to_string_lossy().into_owned());
                }
            }
            // `umu-<Steam id>` turns on the game's fixes (protonfixes,
            // Proton's own per-game settings); `umu-0` is no game.
            let id = info
                .steam_app_id
                .map_or("umu-0".to_string(), |id| format!("umu-{id}"));
            env.insert("GAMEID".into(), id);
        } else if info.tools.wine {
            argv.push("wine".to_string());
        } else {
            bail!("{program} is a Windows program and neither Wine nor umu is installed");
        }
        if let Some(p) = prefix {
            env.insert("WINEPREFIX".into(), p);
        }
        argv.extend(windows_runner_args(program));
    } else {
        argv.push(program.to_string());
    }
    Ok(Start::Command {
        argv,
        cwd: path.parent().map(|p| p.to_string_lossy().into_owned()),
        env,
    })
}

/// The binary Steam is told to put in front of a game: the one next to the
/// running service or CLI when there is one, the installed one otherwise.
///
/// On Windows that is the service, `hoardd`, which hands `run` on to `hoard`
/// with no window (`hoardd::runner`): `hoard` is a console program, and in
/// front of a game it kept a terminal open behind it all through the game.
/// Elsewhere there is no such terminal and it is `hoard` itself.
///
/// Steam keeps the path for good and opens it from outside, so a copy that only
/// this process can see is no answer: `/app/bin` in a Flatpak, or the folder an
/// AppImage is mounted on while it is open. The game would stop starting.
pub fn runner_binary() -> Result<PathBuf> {
    let bare = runner_name(cfg!(windows));
    if crate::install::running_under_flatpak() {
        let installed = crate::install::layout::core_binary(bare)?;
        if !installed.is_file() {
            bail!("Steam runs outside the Flatpak and cannot open the Hoard inside it");
        }
        return Ok(installed);
    }
    let name = format!("{bare}{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .filter(|dir| !in_appimage_mount(dir))
    {
        let here = dir.join(&name);
        if here.is_file() {
            return Ok(here);
        }
    }
    crate::install::layout::core_binary(bare)
}

fn in_appimage_mount(dir: &Path) -> bool {
    dir.components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with(".mount_"))
}

/// See [`runner_binary`].
fn runner_name(windows: bool) -> &'static str {
    if windows {
        "hoardd"
    } else {
        "hoard"
    }
}

/// Hoard in front of the game in Steam, or out of it. The runner is asked
/// first whether it knows `run`: an older `hoard` in front would stop the game
/// from starting at all.
pub fn set_steam_runner(info: &GameLaunch, on: bool) -> Result<()> {
    let side = info
        .steam
        .as_ref()
        .context("Steam does not open this game")?;
    let libs = crate::steam::detect_steam_libraries(Os::current());
    let line = steam_runner_line(info, side, on)?;
    steam::set_launch_options(&libs, side.key, &line)
}

/// The launch options the game would have with Hoard in front, or out of it.
fn steam_runner_line(info: &GameLaunch, side: &SteamSide, on: bool) -> Result<String> {
    if on {
        let runner = runner_binary()?;
        let mut probe = host::command(&runner);
        probe
            .args(["run", "--probe"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        // `CREATE_NO_WINDOW`: `hoard` was the runner once, a console program, and
        // the service has no console to lend it, so Windows opened a terminal each
        // time the switch was pressed (Dec 2026). Harmless for `hoardd`.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            probe.creation_flags(0x0800_0000);
        }
        let ok = probe.status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            bail!(
                "{} cannot start games yet: update Hoard first",
                runner.display()
            );
        }
        Ok(steam::wrap(&side.launch_options, &runner, &info.slug))
    } else {
        Ok(steam::unwrap(&side.launch_options))
    }
}

pub fn set_proton(info: &GameLaunch, tool: Option<&str>) -> Result<()> {
    let side = info
        .steam
        .as_ref()
        .context("Steam does not open this game")?;
    let libs = crate::steam::detect_steam_libraries(Os::current());
    steam::set_compat_tool(&libs, side.key, tool)
}

// ---- size

/// Bytes in the game's install folder, `None` when Hoard does not know it.
/// Links are not followed, so a library pointing back at itself counts once.
pub fn install_size(slug: &str) -> Result<Option<u64>> {
    let Some(dir) = info(slug)?.install_dir else {
        return Ok(None);
    };
    Ok(Some(dir_size(Path::new(&dir))))
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(meta) = e.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(e.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

/// Arguments as typed: split on spaces, and single or double quotes keep a
/// space in one, the way a terminal reads them (`sh -c 'echo "a b"'`).
pub fn split_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in raw.chars() {
        match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (Some(q), c) if c == q => quote = None,
            (None, c) if c.is_whitespace() => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (_, c) => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_starts_the_service_on_windows_and_hoard_elsewhere() {
        assert!(in_appimage_mount(Path::new(
            "/tmp/.mount_HoardAb12/usr/bin"
        )));
        assert!(!in_appimage_mount(Path::new("/home/u/.local/bin")));
        assert_eq!(runner_name(true), "hoardd");
        assert_eq!(runner_name(false), "hoard");
    }

    #[test]
    fn finds_protons_prefix_and_its_number() {
        let p = prefix_of(
            "/h/.steam/steam/steamapps/compatdata/977400/pfx/drive_c/users/steamuser/Saves",
        )
        .unwrap();
        assert_eq!(p.kind, PrefixKind::Proton);
        assert_eq!(p.root, "/h/.steam/steam/steamapps/compatdata/977400/pfx");
        assert_eq!(p.steam_id, Some(977_400));
    }

    #[test]
    fn finds_a_wine_prefix_kept_anywhere() {
        let p = prefix_of("/h/.wine64/drive_c/users/u/AppData/Roaming/Factorio").unwrap();
        assert_eq!((p.kind, p.root.as_str()), (PrefixKind::Wine, "/h/.wine64"));
        assert_eq!(
            prefix_of("/g/bottles/X/drive_c").unwrap().root,
            "/g/bottles/X"
        );
    }

    #[test]
    fn a_native_folder_has_no_prefix() {
        assert!(prefix_of("/h/.local/share/openttd/save").is_none());
        assert!(prefix_of("/h/my_drive_c_backup/saves").is_none());
        assert!(prefix_of("/drive_c/saves").is_none());
        assert_eq!(
            prefix_of("/g/drive_c_old/w/drive_c/x").unwrap().root,
            "/g/drive_c_old/w"
        );
        assert!(prefix_of("/s/compatdata/abc/pfx/x").map(|p| p.kind) != Some(PrefixKind::Proton));
    }

    #[test]
    fn each_prefix_once() {
        let pfx = "/s/compatdata/1/pfx";
        let one = format!("{pfx}/drive_c/a");
        let two = format!("{pfx}/drive_c/b");
        let got = prefixes_in([one.as_str(), two.as_str(), "/w/drive_c/c"]);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn options_wrap_the_command_in_order() {
        let mut c = LaunchConfig::default();
        for (k, v) in [
            ("gamemode", "on"),
            ("mangohud", "on"),
            ("fps_limit", "60"),
            ("gamescope", "on"),
            ("gamescope_width", "1920"),
            ("gamescope_height", "1080"),
            ("proton.wayland", "on"),
            ("env.DXVK_HUD", "fps"),
            ("args", "-skipintro \"a b\""),
        ] {
            c.apply(k, v).unwrap();
        }
        let w = wrapping(&c, Os::Linux);
        let game = ["%game%".to_string()];
        assert_eq!(
            w.around_in(&game, false),
            [
                "gamescope",
                "-W",
                "1920",
                "-H",
                "1080",
                "-r",
                "60",
                "--mangoapp",
                "--",
                "gamemoderun",
                "%game%",
                "-skipintro",
                "a b"
            ]
        );
        // Steam's Game Mode draws through gamescope already.
        assert_eq!(
            w.around_in(&game, true),
            ["gamemoderun", "%game%", "-skipintro", "a b"]
        );
        c.apply("gamescope", "off").unwrap();
        assert_eq!(
            wrapping(&c, Os::Linux).around_in(&game, false)[..4],
            ["mangohud", "--dlsym", "gamemoderun", "%game%"]
        );
        c.apply("gamescope", "on").unwrap();
        assert_eq!(w.env["PROTON_ENABLE_WAYLAND"], "1");
        assert_eq!(w.env["MANGOHUD_CONFIG"], "fps_limit=60");
        assert_eq!(w.env["DXVK_HUD"], "fps");
        assert_eq!(
            w.around_with(&game, false, |b| b != "gamescope" && b != "gamemoderun"),
            ["mangohud", "--dlsym", "%game%", "-skipintro", "a b"]
        );
        // Windows has none of these tools: only the arguments and variables go.
        let w = wrapping(&c, Os::Windows);
        assert!(w.around(&[]).len() == 2 && !w.env.contains_key("PROTON_ENABLE_WAYLAND"));
        assert_eq!(w.back.len(), 2);
    }

    #[test]
    fn settings_from_the_command_line() {
        let mut c = LaunchConfig::default();
        assert!(!c.needs_runner());
        c.apply("env.FOO", "1").unwrap();
        assert!(c.needs_runner());
        c.apply("env.FOO", "").unwrap();
        assert!(c.env.is_empty());
        c.apply("cloud_first", "off").unwrap();
        assert!(!c.cloud_first && !c.needs_runner());
        assert!(c.apply("gamemode", "maybe").is_err());
        assert!(c.apply("nope", "1").is_err());
    }

    #[test]
    fn an_old_launch_file_still_reads() {
        let old: BTreeMap<String, LaunchConfig> =
            serde_json::from_str(r#"{"factorio":{"program":"/g/factorio","args":"--fullscreen"}}"#)
                .unwrap();
        let c = &old["factorio"];
        assert_eq!(c.program.as_deref(), Some("/g/factorio"));
        assert!(c.cloud_first);
    }

    #[test]
    fn windows_scripts_installers_and_shortcuts_get_wine_helpers() {
        assert_eq!(
            windows_runner_args("/g/run.bat"),
            ["cmd", "/c", "/g/run.bat"]
        );
        assert_eq!(
            windows_runner_args("/g/run.CMD"),
            ["cmd", "/c", "/g/run.CMD"]
        );
        assert_eq!(
            windows_runner_args("/g/setup.msi"),
            ["msiexec", "/i", "/g/setup.msi"]
        );
        assert_eq!(
            windows_runner_args("/g/game.lnk"),
            ["start", "/wait", "/unix", "/g/game.lnk"]
        );
        assert_eq!(windows_runner_args("/g/game.exe"), ["/g/game.exe"]);
    }

    #[test]
    fn validate_program_rejects_relative_or_missing_paths() {
        assert!(validate_program("relative/game").is_err());
        assert!(validate_program("/definitely/missing/game").is_err());
        let tmp = tempfile::NamedTempFile::new().unwrap();
        assert!(validate_program(tmp.path().to_str().unwrap()).is_ok());
    }

    #[test]
    fn exe_matches_game_rejects_other_games_and_unrelated_tools() {
        assert!(!exe_matches_game(
            Path::new("/Games/Factorio/bin/x64/factorio.exe"),
            "offworld-trading-company",
            "Offworld Trading Company",
            &["Offworld Trading Company"],
            &["offworld.exe"],
            &[],
            100,
        ));
        assert!(!exe_matches_game(
            Path::new("/Program Files/MiniTool Partition Wizard 13/partitionwizard.exe"),
            "kerbal-space-program",
            "Kerbal Space Program",
            &["Kerbal Space Program"],
            &["ksp_x64.exe"],
            &[],
            100,
        ));
        assert!(exe_matches_game(
            Path::new("/Games/Fallout 3 Game of the Year Edition/Fallout3.exe"),
            "fallout-3",
            "Fallout 3",
            &["Fallout 3 goty"],
            &["fallout3.exe"],
            &[],
            1,
        ));
        let ue_path = Path::new(
            "/repacks/Age.of.Darkness.Final.Stand.v1.0.2.5/game/Achilles/Binaries/Win64/Achilles-Win64-Shipping.exe",
        );
        assert!(!exe_matches_game(
            ue_path,
            "age-of-darkness-final-stand",
            "Age of Darkness: Final Stand",
            &[],
            &[],
            &[],
            2,
        ));
        assert!(exe_matches_game(
            ue_path,
            "age-of-darkness-final-stand",
            "Age of Darkness: Final Stand",
            &[],
            &[],
            &[],
            3,
        ));
        assert!(!exe_matches_game(
            Path::new("/Games/Fallout 4/unknown_bin.exe"),
            "fallout-3",
            "Fallout 3",
            &[],
            &[],
            &[],
            10,
        ));
    }

    #[test]
    fn install_dir_of_exe_skips_binary_subfolders() {
        let dir = install_dir_of_exe(
            Path::new("/Ubisoft/Anno 1800 End of an Era/Bin/Win64/Anno1800.exe"),
            &["Anno 1800"],
        );
        assert_eq!(
            dir.as_deref(),
            Some(Path::new("/Ubisoft/Anno 1800 End of an Era"))
        );
    }

    #[test]
    fn arguments_split_on_spaces_and_keep_quoted_ones_whole() {
        assert_eq!(split_args(r#"-a  "b c" d"#), ["-a", "b c", "d"]);
        assert_eq!(split_args(r#"--name="" -y"#), ["--name=", "-y"]);
        assert_eq!(split_args(r#""""#), [""]);
        assert!(split_args("   ").is_empty());
        assert_eq!(
            split_args(r#"sh -c 'echo "a b"'"#),
            ["sh", "-c", r#"echo "a b""#]
        );
    }
}
