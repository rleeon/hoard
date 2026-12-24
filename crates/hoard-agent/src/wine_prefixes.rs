//! Unified enumerator for Wine and Proton-style prefixes: Steam (Proton),
//! Lutris and Bottles on Linux, CrossOver and Whisky on macOS.
//!
//! `steam::list_proton_prefixes` keeps its existing shape and remains the
//! sole detector of Steam-managed compatdata prefixes (it is `pub` API
//! consumed by `detection.rs` and the integration tests). This module
//! wraps it and adds the launchers' own:
//!
//! - **Lutris**: the prefix each game's config names (`games/*.yml`), and the
//!   per-runner prefixes under
//!   `~/.local/share/lutris/runners/wine/<runner>/prefixes/<game>/drive_c/`.
//! - **Faugus Launcher**: the prefix of every game in its `games.json`.
//! - **Bottles**: each bottle is itself a prefix root with `drive_c/`
//!   directly inside, both for the native install
//!   (`~/.local/share/bottles/bottles/<bottle>/`) and the Flatpak install
//!   (`~/.var/app/com.usebottles.bottles/data/bottles/bottles/<bottle>/`).
//! - **CrossOver and Whisky** (macOS): bottles too, `drive_c/` straight inside.
//!   See [`discover_mac_bottles`].
//!
//! Plain Wine prefixes (`~/.wine`, `$WINEPREFIX`) count on both, which on a Mac
//! is where a Homebrew Wine or Apple's porting toolkit leaves them.
//!
//! Failures (missing `HOME`, unreadable directories, missing `drive_c/`)
//! collapse to an empty vector for that source, never a panic. On Windows
//! only the Proton wrapper is asked, and it finds nothing there.
//!
//! Identifiers: the Proton wrapper passes the Steam appid as a string;
//! Lutris and Bottles use the directory name as the identifier, which is
//! the user-visible bottle / game slug.

use std::path::{Path, PathBuf};

use crate::manifest::Os;
use crate::steam;

/// Which launcher owns the prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixKind {
    Proton,
    Lutris,
    /// A bottle the user named: Bottles on Linux, CrossOver and Whisky on macOS.
    Bottles,
    Faugus,
    /// A plain Wine prefix not managed by any of the launchers above:
    /// `$WINEPREFIX`, the default `~/.wine*`, PlayOnLinux, or any prefix a
    /// `.desktop` launcher references. Not tied to a single game: the whole
    /// `drive_c/` may hold saves for any number of catalog titles.
    Generic,
}

/// One Wine/Proton prefix on disk.
///
/// `prefix_root` is the directory that contains `drive_c/` directly. For
/// Proton that is the `pfx/` directory Steam creates; for Lutris it is the
/// `prefixes/<game>/` directory; for Bottles it is the bottle's own root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinePrefix {
    pub kind: PrefixKind,
    /// Stable id within the launcher: Steam appid stringified for Proton,
    /// directory name for Lutris / Bottles. Used by the aggressive walker
    /// to slugify and cross-reference against the Ludusavi catalog.
    pub identifier: String,
    pub prefix_root: PathBuf,
    /// The one game in the prefix, as the launcher that made it describes it.
    /// `None` when nothing but the folder is known.
    pub game: Option<LauncherGame>,
}

/// What a launcher's own config says about the game in a prefix. Any of the
/// three can name it in the catalogue; detection tries them in this order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LauncherGame {
    /// Lutris' slug for the game, which the catalogue indexes (`id.lutris`).
    pub lutris_slug: Option<String>,
    pub title: Option<String>,
    pub exe: Option<PathBuf>,
}

/// Where Windows games run in Wine prefixes, so detection looks inside them.
pub fn hosts_wine(os: Os) -> bool {
    matches!(os, Os::Linux | Os::Mac)
}

/// Enumerate every Wine-style prefix this host has.
///
/// Returns an empty vector when nothing matches; never panics. On Windows
/// only the Proton wrapper is asked.
pub fn list_wine_prefixes(os: Os) -> Vec<WinePrefix> {
    list_wine_prefixes_mode(os, false)
}

/// Like [`list_wine_prefixes`] but also runs the expensive parent-directory
/// sweep that finds prefixes in arbitrary locations (Heroic, CrossOver,
/// Flatpak'd Wine, mounted media). For the user-triggered deep scan only.
pub fn list_wine_prefixes_deep(os: Os) -> Vec<WinePrefix> {
    list_wine_prefixes_mode(os, true)
}

fn list_wine_prefixes_mode(os: Os, deep: bool) -> Vec<WinePrefix> {
    let mut out: Vec<WinePrefix> = Vec::new();

    // Proton (Steam): a wrapper over the existing, well-tested API.
    for p in steam::list_proton_prefixes(os) {
        out.push(WinePrefix {
            kind: PrefixKind::Proton,
            identifier: p.app_id.to_string(),
            prefix_root: p.prefix_root,
            game: None,
        });
    }

    // Each launcher only on the OS it ships for: we do not pretend to scan its
    // data dirs from a foreign one.
    match os {
        Os::Linux => {
            out.extend(discover_lutris_prefixes());
            out.extend(discover_faugus_prefixes());
            out.extend(discover_bottles_prefixes());
        }
        Os::Mac => out.extend(discover_mac_bottles()),
        Os::Windows => return out,
    }
    // Generic prefixes come last and are deduplicated against everything
    // already found, so a prefix a launcher already owns isn't re-reported
    // as Generic.
    let mut known: std::collections::HashSet<PathBuf> =
        out.iter().map(|p| canonical(&p.prefix_root)).collect();
    for p in discover_generic_prefixes() {
        if known.insert(canonical(&p.prefix_root)) {
            out.push(p);
        }
    }
    if deep {
        for p in discover_deep_prefixes() {
            if known.insert(canonical(&p.prefix_root)) {
                out.push(p);
            }
        }
    }

    out
}

/// Canonicalize a path for dedup, falling back to the path itself when the
/// target can't be resolved (e.g. a symlink to a missing dir).
fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Discover plain Wine prefixes from every general source we know, regardless
/// of which launcher (if any) created them:
///
/// - `$WINEPREFIX`: the prefix the user's shell currently points at.
/// - Default locations: `~/.wine`, `~/.wine32`, `~/.wine64`.
/// - PlayOnLinux: `~/.PlayOnLinux/wineprefix/<name>/`.
/// - Any prefix referenced by a `WINEPREFIX=…` assignment inside a desktop
///   entry the user can launch (`~/.local/share/applications`, the XDG
///   desktop dir, `/usr/share/applications`). This covers prefixes in fully
///   arbitrary locations.
///
/// A candidate only qualifies when [`prefix_root_at`] recognises it, mirroring
/// the other discoverers. Results are deduplicated by canonical path; the
/// identifier is the prefix directory name (best-effort, not a game slug).
fn discover_generic_prefixes() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(wp) = std::env::var_os("WINEPREFIX") {
        candidates.push(PathBuf::from(wp));
    }
    for name in [".wine", ".wine32", ".wine64"] {
        candidates.push(home.join(name));
    }
    if let Ok(entries) = std::fs::read_dir(home.join(".PlayOnLinux/wineprefix")) {
        for e in entries.flatten() {
            candidates.push(e.path());
        }
    }
    candidates.extend(prefixes_from_desktop_files(&home));

    let mut out: Vec<WinePrefix> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for dir in candidates {
        let Some(root) = prefix_root_at(&dir) else {
            continue;
        };
        if !seen.insert(canonical(&root)) {
            continue;
        }
        let identifier = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("wine")
            .to_string();
        out.push(WinePrefix {
            kind: PrefixKind::Generic,
            identifier,
            prefix_root: root,
            game: None,
        });
    }
    out
}

/// Where a launcher keeps its prefixes, relative to a base that is either
/// `$HOME` or the root of a mounted drive.
///
/// Heroic appears at three depths because its install path is configurable and
/// each level is the real parent depending on where the user pointed it: the
/// stock layout is `<games path>/Prefixes/default/<game>`, and somebody who set
/// the games path to `<drive>/Heroic` ends up with the prefix one level under
/// that instead.
const PREFIX_PARENTS: &[&str] = &[
    "Games/Heroic/Prefixes/default",
    "Games/Heroic/Prefixes",
    "Heroic/Prefixes/default",
    "Heroic/Prefixes",
    "Heroic",
    "Games",
    // The base can already be the games directory itself: a drive listing hands
    // back the folders inside a volume, so `<disk>/Heroic` arrives as a base of
    // its own and its prefixes hang straight off it.
    "Prefixes/default",
    "Prefixes",
];

/// Deep sweep: find Wine prefixes in arbitrary locations by scanning the
/// directories under a set of likely parents for a child that is a prefix.
///
/// Parents (each scanned one level down, so `<parent>/<name>` is the prefix):
/// - [`PREFIX_PARENTS`] under `$HOME` and under every mounted drive.
/// - CrossOver: `~/.cxoffice`.
/// - Flatpak'd Wine front-ends keep prefixes under their app data dir.
/// - Anything the user dropped under `~/.local/share`, `/opt`, or the root of a
///   mounted drive.
///
/// The drives come from [`crate::roots::internal_drive_roots`], which is the
/// only list of mount points in the agent: a sweep that knows `/run/media` and
/// nothing else sees nothing at all on an rpm-ostree distro, where the second
/// games disk is at `/var/mnt/<label>` (issue #39).
///
/// Bounded: each parent is read once and only its immediate children are
/// stat'd; no recursion. Identifier is the prefix dir name.
fn discover_deep_prefixes() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };

    let mut parents: Vec<PathBuf> = Vec::new();
    for rel in PREFIX_PARENTS {
        parents.push(home.join(rel));
    }
    parents.push(home.join(".cxoffice"));
    parents.push(home.join(".local/share"));
    parents.push(PathBuf::from("/opt"));
    // Flatpak Lutris/Heroic prefixes live under their app data dir.
    for app in [
        "net.lutris.Lutris/data/lutris/runners/wine",
        "com.heroicgameslauncher.hgl/config/heroic/Prefixes/default",
    ] {
        parents.push(home.join(".var/app").join(app));
    }
    // Moving the games to another disk moves the launcher's layout with them,
    // so the same relative parents apply there. The drive root itself stays in
    // the list for a prefix dropped by hand at the top of the disk.
    //
    // Guarded on the running host, not on `os`: the drive enumeration reads real
    // mount points, and a cross-OS unit test asking for Linux from a Windows
    // runner has no business walking that machine's disks.
    if Os::current() == Os::Linux {
        for drive in crate::roots::internal_drive_roots(Os::Linux) {
            for rel in PREFIX_PARENTS {
                parents.push(drive.join(rel));
            }
            parents.push(drive);
        }
    }

    let mut out: Vec<WinePrefix> = Vec::new();
    for parent in parents {
        let entries = match std::fs::read_dir(&parent) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let Some(root) = prefix_root_at(&dir) else {
                continue;
            };
            // The name comes from `dir`, not from `root`: when the prefix is
            // nested the tail is a literal `pfx`, which names nothing.
            let identifier = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("wine")
                .to_string();
            out.push(WinePrefix {
                kind: PrefixKind::Generic,
                identifier,
                prefix_root: root,
                game: None,
            });
        }
    }
    out
}

/// The prefix root at `dir`, if `dir` is one.
///
/// Wine puts `drive_c/` straight inside the prefix. The Proton runners nest it
/// one deeper, under `pfx/`, the way Steam's compatdata does, and Heroic runs on
/// those by default, so a plain `drive_c` test answers `false` for a game
/// installed through it.
fn prefix_root_at(dir: &Path) -> Option<PathBuf> {
    if dir.join("drive_c").is_dir() {
        return Some(dir.to_path_buf());
    }
    let pfx = dir.join("pfx");
    pfx.join("drive_c").is_dir().then_some(pfx)
}

/// Scan desktop-entry directories for `WINEPREFIX=` assignments and return the
/// referenced prefix roots. This is how a manually installed game (the
/// `.desktop` Wine generates, PlayOnLinux/Lutris shortcuts, etc.) advertises
/// the prefix it runs in, so it generalizes to arbitrary prefix locations.
fn prefixes_from_desktop_files(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    // The user's desktop dir, localized: `~/Desktop`, `~/Escritorio` and so on.
    if let Some(d) = std::env::var_os("XDG_DESKTOP_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(home.join("Desktop"));

    let mut out: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(prefix) = parse_wineprefix_assignment(&content) {
                out.push(prefix);
            }
        }
    }
    out
}

/// Extract the value of the first `WINEPREFIX=` assignment in a desktop entry.
///
/// Handles the common forms seen in Wine-generated launchers:
///   `Exec=env WINEPREFIX="/home/u/.wine64" wine-stable "C:\\..."`
///   `Exec=env WINEPREFIX=/home/u/prefix wine ...`
/// The value may be double- or single-quoted, or bare up to the next space.
fn parse_wineprefix_assignment(content: &str) -> Option<PathBuf> {
    let idx = content.find("WINEPREFIX=")?;
    let rest = &content[idx + "WINEPREFIX=".len()..];
    let mut chars = rest.chars();
    let first = chars.next()?;
    let value: String = match first {
        '"' => rest[1..].chars().take_while(|c| *c != '"').collect(),
        '\'' => rest[1..].chars().take_while(|c| *c != '\'').collect(),
        _ => rest.chars().take_while(|c| !c.is_whitespace()).collect(),
    };
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Lutris' prefixes: first the one each game's config names, then the ones under
/// the runners' own `prefixes/` folder.
///
/// The configs are what count. Lutris installs a game into `~/Games/<slug>` by
/// default and the prefix goes wherever the installer put it, so the runners'
/// folder, which is all this used to read, held almost none of them, and a
/// Lutris game Steam did not also know was never looked for (a user's report,
/// 03-11-2026). A prefix is only reported when its `drive_c/` exists.
fn discover_lutris_prefixes() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let mut out: Vec<WinePrefix> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();

    for dir in [
        home.join(".local/share/lutris/games"),
        home.join(".config/lutris/games"),
        home.join(".var/app/net.lutris.Lutris/data/lutris/games"),
        home.join(".var/app/net.lutris.Lutris/config/lutris/games"),
    ] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_yml = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("yml"));
            if !is_yml {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let Some(prefix) = lutris_prefix_from_config(&text, stem, &home) else {
                continue;
            };
            if seen.insert(canonical(&prefix.prefix_root)) {
                out.push(prefix);
            }
        }
    }

    let runners_root = home.join(".local/share/lutris/runners/wine");
    let Ok(runner_entries) = std::fs::read_dir(&runners_root) else {
        return out;
    };
    for runner in runner_entries.flatten() {
        let prefixes_dir = runner.path().join("prefixes");
        let Ok(prefix_entries) = std::fs::read_dir(&prefixes_dir) else {
            continue;
        };
        for prefix in prefix_entries.flatten() {
            let prefix_path = prefix.path();
            if !prefix_path.join("drive_c").is_dir() || !seen.insert(canonical(&prefix_path)) {
                continue;
            }
            let Some(name) = prefix_path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            out.push(WinePrefix {
                kind: PrefixKind::Lutris,
                identifier: name.to_string(),
                prefix_root: prefix_path,
                game: None,
            });
        }
    }
    out
}

/// One Lutris game config (`games/<slug>-<timestamp>.yml`): `game.prefix` is the
/// prefix, `game.exe` the executable. The slug is `game_slug` when the file
/// carries it and otherwise the file's name without the timestamp Lutris
/// appends.
fn lutris_prefix_from_config(text: &str, file_stem: &str, home: &Path) -> Option<WinePrefix> {
    let config: serde_yaml::Value = serde_yaml::from_str(text).ok()?;
    let game = config.get("game")?;
    let prefix = expand_home(game.get("prefix")?.as_str()?, home)?;
    let prefix_root = prefix_root_at(&prefix)?;
    let text_of = |v: Option<&serde_yaml::Value>| {
        v.and_then(serde_yaml::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    // The timestamp is ten digits; a short number is the game's own
    // (`fallout-4`).
    let slug = text_of(config.get("game_slug")).or_else(|| {
        let trimmed = file_stem.trim_end_matches(|c: char| c.is_ascii_digit());
        trimmed
            .strip_suffix('-')
            .filter(|s| !s.is_empty() && file_stem.len() - trimmed.len() >= 9)
            .map(str::to_string)
    });
    let identifier = slug.clone().unwrap_or_else(|| file_stem.to_string());
    Some(WinePrefix {
        kind: PrefixKind::Lutris,
        identifier,
        prefix_root,
        game: Some(LauncherGame {
            lutris_slug: slug,
            title: text_of(config.get("name")),
            exe: text_of(game.get("exe")).and_then(|e| expand_home(&e, home)),
        }),
    })
}

/// Faugus Launcher's games: `games.json` holds one entry per game with its
/// `prefix`, `title` and the executable's `path`. Every game has a prefix of its
/// own (`~/Faugus/<game>` by default), and nothing else on the system points at
/// them, so before this a Faugus game was only ever found by luck (a user's
/// report, 03-11-2026).
fn discover_faugus_prefixes() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let mut out: Vec<WinePrefix> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for file in [
        home.join(".config/faugus-launcher/games.json"),
        home.join(".local/share/faugus-launcher/games.json"),
        home.join(".var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher/games.json"),
        home.join(".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher/games.json"),
    ] {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for prefix in faugus_prefixes_from_json(&text, &home) {
            if seen.insert(canonical(&prefix.prefix_root)) {
                out.push(prefix);
            }
        }
    }
    out
}

fn faugus_prefixes_from_json(text: &str, home: &Path) -> Vec<WinePrefix> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    // A list of games; tolerate one wrapped in an object too.
    let games: Vec<&serde_json::Value> = match &json {
        serde_json::Value::Array(items) => items.iter().collect(),
        serde_json::Value::Object(map) => map
            .values()
            .filter_map(serde_json::Value::as_array)
            .flatten()
            .collect(),
        _ => Vec::new(),
    };
    let text_of = |g: &serde_json::Value, key: &str| {
        g.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let mut out = Vec::new();
    for g in games {
        let Some(prefix) = text_of(g, "prefix").and_then(|p| expand_home(&p, home)) else {
            continue;
        };
        let Some(prefix_root) = prefix_root_at(&prefix) else {
            continue;
        };
        let identifier = text_of(g, "gameid")
            .or_else(|| {
                prefix
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "faugus".to_string());
        out.push(WinePrefix {
            kind: PrefixKind::Faugus,
            identifier,
            prefix_root,
            game: Some(LauncherGame {
                lutris_slug: None,
                title: text_of(g, "title"),
                exe: text_of(g, "path").and_then(|e| expand_home(&e, home)),
            }),
        });
    }
    out
}

/// An absolute path from a launcher's config, with a leading `~` resolved.
/// Anything else (`$GAMEDIR`, a relative path) names no folder we can find.
fn expand_home(raw: &str, home: &Path) -> Option<PathBuf> {
    let raw = raw.trim();
    let path = match raw.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(raw),
    };
    path.is_absolute().then_some(path)
}

/// Walk Bottles' native and Flatpak data dirs.
///
/// Bottles uses the bottle root itself as a prefix (its `drive_c/` lives
/// directly inside), so the entry's directory name doubles as both the
/// identifier and the prefix root.
fn discover_bottles_prefixes() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let candidates = [
        home.join(".local/share/bottles/bottles"),
        home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
    ];

    let mut out: Vec<WinePrefix> = Vec::new();
    for root in &candidates {
        let entries = match std::fs::read_dir(root) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let bottle_path = entry.path();
            if !bottle_path.join("drive_c").is_dir() {
                continue;
            }
            let Some(name) = bottle_path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            out.push(WinePrefix {
                kind: PrefixKind::Bottles,
                identifier: name.to_string(),
                prefix_root: bottle_path,
                game: None,
            });
        }
    }
    out
}

/// CrossOver's and Whisky's bottles. CrossOver keeps them all in one folder, and
/// by default makes one per program, named after it. Whisky makes new ones in its
/// own container, named by a UUID, but can put one anywhere, and lists every
/// bottle's folder in `BottleVM.plist`: an XML property list whose `paths` are
/// `file://` URLs.
fn discover_mac_bottles() -> Vec<WinePrefix> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let whisky = home.join("Library/Containers/com.isaacmarovitz.Whisky");
    let mut dirs: Vec<PathBuf> = Vec::new();
    for parent in [
        home.join("Library/Application Support/CrossOver/Bottles"),
        whisky.join("Bottles"),
    ] {
        if let Ok(entries) = std::fs::read_dir(&parent) {
            dirs.extend(entries.flatten().map(|e| e.path()));
        }
    }
    if let Ok(list) = std::fs::read_to_string(whisky.join("BottleVM.plist")) {
        dirs.extend(file_urls_in_plist(&list));
    }

    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut out: Vec<WinePrefix> = Vec::new();
    for dir in dirs {
        if !dir.join("drive_c").is_dir() || !seen.insert(canonical(&dir)) {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        out.push(WinePrefix {
            kind: PrefixKind::Bottles,
            identifier: name.to_string(),
            prefix_root: dir.clone(),
            game: None,
        });
    }
    out
}

/// The local paths among the `file://` strings of an XML property list. Only the
/// strings matter, so the shape around them can change without breaking this.
fn file_urls_in_plist(xml: &str) -> Vec<PathBuf> {
    xml.split("<string>")
        .skip(1)
        .filter_map(|s| s.split_once("</string>").map(|(value, _)| value.trim()))
        .filter_map(|value| value.strip_prefix("file://"))
        .filter(|path| path.starts_with('/'))
        .map(|path| {
            let path = path
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&");
            PathBuf::from(percent_decode(path.trim_end_matches('/')))
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Run `f` with `HOME` pointed at `home`, holding the crate's
    /// process-wide env lock so parallel tests don't race.
    fn with_home<F: FnOnce()>(home: &Path, f: F) {
        let _guard = crate::test_lock::ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("HOME");
        std::env::set_var("HOME", home);
        f();
        match prev {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
    }

    #[test]
    fn list_wine_prefixes_empty_on_windows() {
        let tmp = tempfile::tempdir().unwrap();
        with_home(tmp.path(), || {
            // Windows: Proton wrapper inspects Windows Steam roots (none
            // exist under the isolated HOME), Lutris/Bottles are skipped
            // because the OS branch only runs on Linux.
            let prefixes = list_wine_prefixes(Os::Windows);
            assert!(
                prefixes.is_empty(),
                "expected no prefixes on Windows with empty HOME, got {prefixes:?}"
            );
        });
    }

    #[test]
    fn list_wine_prefixes_includes_lutris() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let prefix_root = home
            .join(".local/share/lutris/runners/wine")
            .join("lutris-fshack-7.2-x86_64")
            .join("prefixes")
            .join("some-game");
        std::fs::create_dir_all(prefix_root.join("drive_c")).unwrap();

        // A second runner dir without a `drive_c/` must be ignored so we
        // do not surface half-created Lutris installs.
        std::fs::create_dir_all(
            home.join(".local/share/lutris/runners/wine/wine-ge-8-26-x86_64/prefixes/half-baked"),
        )
        .unwrap();

        with_home(home, || {
            let prefixes = list_wine_prefixes(Os::Linux);
            let lutris: Vec<&WinePrefix> = prefixes
                .iter()
                .filter(|p| p.kind == PrefixKind::Lutris)
                .collect();
            assert_eq!(
                lutris.len(),
                1,
                "expected exactly one Lutris prefix, got {prefixes:?}"
            );
            assert_eq!(lutris[0].identifier, "some-game");
            assert_eq!(lutris[0].prefix_root, prefix_root);
        });
    }

    /// Lutris installs into `~/Games/<slug>` by default; only its config says
    /// where the prefix is. The file has no `game_slug`: the name carries it,
    /// with the timestamp Lutris appends.
    #[test]
    fn a_lutris_config_names_its_prefix_wherever_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let prefix = home.join("Games/cities-skylines");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let games = home.join(".local/share/lutris/games");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(
            games.join("cities-skylines-1730000000.yml"),
            format!(
                "game:\n  exe: {}/drive_c/Games/Cities.exe\n  prefix: {}\nsystem: {{}}\nwine:\n  version: lutris-GE\n",
                prefix.display(),
                prefix.display()
            ),
        )
        .unwrap();
        // A config whose prefix is still a variable names no folder.
        std::fs::write(
            games.join("other-1730000001.yml"),
            "game:\n  prefix: $GAMEDIR\n",
        )
        .unwrap();

        with_home(home, || {
            let lutris: Vec<WinePrefix> = list_wine_prefixes(Os::Linux)
                .into_iter()
                .filter(|p| p.kind == PrefixKind::Lutris)
                .collect();
            assert_eq!(lutris.len(), 1, "{lutris:?}");
            assert_eq!(lutris[0].prefix_root, prefix);
            assert_eq!(lutris[0].identifier, "cities-skylines");
            let game = lutris[0].game.clone().unwrap();
            assert_eq!(game.lutris_slug.as_deref(), Some("cities-skylines"));
            assert_eq!(game.exe, Some(prefix.join("drive_c/Games/Cities.exe")));
        });
    }

    #[test]
    fn a_lutris_file_name_without_a_timestamp_is_not_cut() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("p/drive_c")).unwrap();
        let yml = format!("game:\n  prefix: {}\n", tmp.path().join("p").display());
        let p = lutris_prefix_from_config(&yml, "fallout-4", tmp.path()).unwrap();
        assert_eq!(p.game.unwrap().lutris_slug, None);
        assert_eq!(p.identifier, "fallout-4");
    }

    #[test]
    fn faugus_games_come_with_their_prefix_title_and_exe() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let prefix = home.join("Faugus/dawnwalker");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let dir = home.join(".config/faugus-launcher");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("games.json"),
            serde_json::json!([
                {
                    "gameid": "dawnwalker",
                    "title": "The Blood of Dawnwalker",
                    "path": "~/Games/Dawnwalker/Dawnwalker.exe",
                    "prefix": "~/Faugus/dawnwalker",
                    "runner": "GE-Proton"
                },
                { "gameid": "gone", "title": "Gone", "prefix": "~/Faugus/gone" }
            ])
            .to_string(),
        )
        .unwrap();

        with_home(home, || {
            let faugus: Vec<WinePrefix> = list_wine_prefixes(Os::Linux)
                .into_iter()
                .filter(|p| p.kind == PrefixKind::Faugus)
                .collect();
            assert_eq!(
                faugus.len(),
                1,
                "a prefix with no drive_c is skipped: {faugus:?}"
            );
            assert_eq!(faugus[0].prefix_root, prefix);
            assert_eq!(faugus[0].identifier, "dawnwalker");
            let game = faugus[0].game.clone().unwrap();
            assert_eq!(game.title.as_deref(), Some("The Blood of Dawnwalker"));
            assert_eq!(game.exe, Some(home.join("Games/Dawnwalker/Dawnwalker.exe")));
        });
    }

    #[test]
    fn list_wine_prefixes_includes_bottles_native() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let bottle_root = home.join(".local/share/bottles/bottles/MyBottle");
        std::fs::create_dir_all(bottle_root.join("drive_c")).unwrap();

        with_home(home, || {
            let prefixes = list_wine_prefixes(Os::Linux);
            let bottles: Vec<&WinePrefix> = prefixes
                .iter()
                .filter(|p| p.kind == PrefixKind::Bottles)
                .collect();
            assert_eq!(bottles.len(), 1, "got {prefixes:?}");
            assert_eq!(bottles[0].identifier, "MyBottle");
            assert_eq!(bottles[0].prefix_root, bottle_root);
        });
    }

    /// A CrossOver bottle, a Whisky one in its own folder (also on its list) and a
    /// Whisky one made elsewhere, found only through the list; a folder without
    /// `drive_c` is not a bottle, and Linux's launchers are not asked on a Mac.
    /// Unix only: Whisky's list holds `file:///` URLs, and a Windows temp folder
    /// has no path that fits in one.
    #[cfg(unix)]
    #[test]
    fn mac_bottles_come_from_crossover_and_whisky() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let crossover = home.join("Library/Application Support/CrossOver/Bottles/Steam");
        let whisky_dir = home.join("Library/Containers/com.isaacmarovitz.Whisky");
        let whisky = whisky_dir.join("Bottles/3F2A9C1E-0B7D-4E43-9C55-2D1E6B0A7F10");
        let elsewhere = home.join("Games/Elden Ring & DLC");
        for bottle in [&crossover, &whisky, &elsewhere] {
            std::fs::create_dir_all(bottle.join("drive_c/users/crossover")).unwrap();
        }
        std::fs::create_dir_all(
            home.join("Library/Application Support/CrossOver/Bottles/half-made"),
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".local/share/bottles/bottles/Linux/drive_c")).unwrap();
        // As Whisky writes it: each URL a dictionary with its string, escaped for
        // the URL and then for the XML.
        let url = |p: &Path| {
            let s = p.display().to_string();
            format!("file://{}/", s.replace(' ', "%20").replace('&', "&amp;"))
        };
        std::fs::write(
            whisky_dir.join("BottleVM.plist"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\
                 \t<key>paths</key>\n\t<array>\n\
                 \t\t<dict><key>relative</key><string>{}</string></dict>\n\
                 \t\t<dict><key>relative</key><string>{}</string></dict>\n\
                 \t</array>\n</dict>\n</plist>\n",
                url(&whisky),
                url(&elsewhere)
            ),
        )
        .unwrap();

        with_home(home, || {
            let prefixes = list_wine_prefixes(Os::Mac);
            let mut bottles: Vec<(&str, &Path)> = prefixes
                .iter()
                .filter(|p| p.kind == PrefixKind::Bottles)
                .map(|p| (p.identifier.as_str(), p.prefix_root.as_path()))
                .collect();
            bottles.sort();
            let mut want = vec![
                ("3F2A9C1E-0B7D-4E43-9C55-2D1E6B0A7F10", whisky.as_path()),
                ("Elden Ring & DLC", elsewhere.as_path()),
                ("Steam", crossover.as_path()),
            ];
            want.sort();
            assert_eq!(bottles, want, "got {prefixes:?}");
        });
    }

    /// Issue #39: the games live on another disk, so Heroic's layout is rooted
    /// there rather than under `$HOME`, and its runner nests `drive_c` under
    /// `pfx/`. Both halves have to hold for the prefix to be found.
    #[test]
    fn deep_scan_finds_a_heroic_prefix_with_a_nested_drive_c() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let game = home.join("Heroic/Alone In The Dark (2023)");
        std::fs::create_dir_all(game.join("pfx/drive_c/users/steamuser")).unwrap();

        with_home(home, || {
            let shallow = list_wine_prefixes(Os::Linux);
            assert!(
                !shallow.iter().any(|p| p.prefix_root.starts_with(&game)),
                "the periodic tick must not pay for the deep sweep, got {shallow:?}"
            );

            let deep = list_wine_prefixes_deep(Os::Linux);
            let found: Vec<&WinePrefix> = deep
                .iter()
                .filter(|p| p.prefix_root.starts_with(&game))
                .collect();
            assert_eq!(found.len(), 1, "got {deep:?}");
            assert_eq!(found[0].prefix_root, game.join("pfx"));
            assert_eq!(found[0].identifier, "Alone In The Dark (2023)");
        });
    }

    #[test]
    fn parse_wineprefix_handles_quotes_and_bare() {
        let double = "Exec=env WINEPREFIX=\"/home/u/.wine64\" wine-stable \"C:\\\\x\"";
        assert_eq!(
            parse_wineprefix_assignment(double),
            Some(PathBuf::from("/home/u/.wine64"))
        );
        let bare = "Exec=env WINEPREFIX=/home/u/prefix wine foo.exe";
        assert_eq!(
            parse_wineprefix_assignment(bare),
            Some(PathBuf::from("/home/u/prefix"))
        );
        assert_eq!(parse_wineprefix_assignment("Exec=wine foo.exe"), None);
    }

    #[test]
    fn list_wine_prefixes_includes_default_wine_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        // A default `~/.wine64` prefix with a real (non-steamuser) user home.
        let prefix = home.join(".wine64");
        std::fs::create_dir_all(prefix.join("drive_c/users/insider")).unwrap();

        with_home(home, || {
            // Isolate from any ambient WINEPREFIX the test host exports.
            let prev = std::env::var_os("WINEPREFIX");
            std::env::remove_var("WINEPREFIX");
            let prefixes = list_wine_prefixes(Os::Linux);
            if let Some(v) = prev {
                std::env::set_var("WINEPREFIX", v);
            }
            let generic: Vec<&WinePrefix> = prefixes
                .iter()
                .filter(|p| p.kind == PrefixKind::Generic)
                .collect();
            assert_eq!(generic.len(), 1, "got {prefixes:?}");
            assert_eq!(generic[0].identifier, ".wine64");
            assert_eq!(canonical(&generic[0].prefix_root), canonical(&prefix));
        });
    }

    #[test]
    fn list_wine_prefixes_finds_prefix_via_desktop_file() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        // Prefix in an arbitrary location only discoverable through a launcher.
        let prefix = home.join("games/custom-prefix");
        std::fs::create_dir_all(prefix.join("drive_c/users/insider")).unwrap();
        let apps = home.join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            apps.join("Game.desktop"),
            format!(
                "[Desktop Entry]\nExec=env WINEPREFIX=\"{}\" wine-stable game.exe\n",
                prefix.display()
            ),
        )
        .unwrap();

        with_home(home, || {
            let prev = std::env::var_os("WINEPREFIX");
            std::env::remove_var("WINEPREFIX");
            let prefixes = list_wine_prefixes(Os::Linux);
            if let Some(v) = prev {
                std::env::set_var("WINEPREFIX", v);
            }
            let found = prefixes.iter().any(|p| {
                p.kind == PrefixKind::Generic && canonical(&p.prefix_root) == canonical(&prefix)
            });
            assert!(found, "desktop-referenced prefix not found: {prefixes:?}");
        });
    }

    #[test]
    fn list_wine_prefixes_includes_bottles_flatpak() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let bottle_root = home
            .join(".var/app/com.usebottles.bottles/data/bottles/bottles")
            .join("Flatpacked");
        std::fs::create_dir_all(bottle_root.join("drive_c")).unwrap();

        with_home(home, || {
            let prefixes = list_wine_prefixes(Os::Linux);
            let bottles: Vec<&WinePrefix> = prefixes
                .iter()
                .filter(|p| p.kind == PrefixKind::Bottles)
                .collect();
            assert_eq!(bottles.len(), 1, "got {prefixes:?}");
            assert_eq!(bottles[0].identifier, "Flatpacked");
            assert_eq!(bottles[0].prefix_root, bottle_root);
        });
    }
}
