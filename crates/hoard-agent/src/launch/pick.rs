//! The program that starts a game, picked from its install folder.
//!
//! The catalogue already says, for most games, which executable means "playing"
//! (its `launch:` names, kept for the running detector). That is the strongest
//! hint by far. The rest is what a person would look at: a name like the game's,
//! near the top of the folder, big enough to be a game, and not an installer,
//! a crash reporter or a redistributable.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::manifest::Os;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub path: String,
    pub score: i32,
    /// Runs on this system without Wine.
    pub native: bool,
}

const MAX_DEPTH: usize = 5;
/// A game with a mod folder of 40,000 files still answers in milliseconds.
const MAX_ENTRIES: usize = 6000;
const KEEP: usize = 8;

/// Folders that never hold the game itself.
const SKIP_DIRS: &[&str] = &[
    "_commonredist",
    "commonredist",
    "redist",
    "redistributables",
    "directx",
    "dxsetup",
    "vcredist",
    "dotnet",
    "physx",
    "easyanticheat",
    "battleye",
    "__installer",
    "installer",
    "installers",
    "prereqs",
    "prerequisites",
    "support",
    "engine",
    "crashreporter",
    "crashreportclient",
    "_cache",
    ".git",
];

/// `true` when an executable basename is clearly an uninstaller, redist, crash
/// helper or browser subprocess, regardless of the game title.
pub fn is_never_game_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    NEVER_THE_GAME.iter().any(|(word, _)| lower.contains(word))
        || crate::correlation::is_installer_like(&lower)
}

/// Substrings that always point at an installer, crash helper or browser
/// subprocess, even if a word inside them overlaps with a game title.
const NEVER_THE_GAME: &[(&str, i32)] = &[
    ("unins", -90),
    ("redist", -80),
    ("vcredist", -80),
    ("dxwebsetup", -80),
    ("dotnet", -80),
    ("crashhandler", -70),
    ("crashreport", -70),
    ("crashpad", -70),
    ("crashdump", -70),
    ("prereq", -70),
    ("cefprocess", -70),
    ("webhelper", -70),
    ("subprocess", -60),
    ("touchup", -60),
    ("cleanup", -60),
];

/// Parts of a file name that usually mean "not the game", skipped when the
/// game's own title contains that word (`Crash Bandicoot`, `Patch Quest`).
const NOT_THE_GAME: &[(&str, i32)] = &[
    ("setup", -80),
    ("install", -80),
    ("crash", -70),
    ("report", -60),
    ("update", -40),
    ("patch", -25),
    ("config", -35),
    ("settings", -35),
    ("editor", -35),
    ("server", -35),
    ("dedicated", -40),
    ("benchmark", -30),
    ("tool", -25),
    ("debug", -25),
    ("helper", -30),
    ("launcher", -10),
];

/// Generic script, engine or tool names that must never be picked from `PATH`.
const NON_GAME_ON_PATH: &[&str] = &[
    "run.sh",
    "start.sh",
    "launch.sh",
    "launcher.sh",
    "play.sh",
    "start",
    "game",
    "runner",
    "rungame",
    "dosbox",
    "scummvm",
    "love",
    "nwjs",
    "flatpak",
    "umu-run",
    "gamemoderun",
    "mangohud",
    "gamescope",
];

/// Where to look and what Hoard knows of the game.
pub struct Hints<'a> {
    pub name: &'a str,
    /// Lowercased executable names from the catalogue.
    pub launch_exes: &'a [String],
    /// Lowercased install-relative paths from the catalogue (`binaries/win64/game.exe`).
    pub launch_paths: &'a [String],
    pub os: Os,
}

/// The likeliest programs first. Walks at most [`MAX_DEPTH`] folders down and
/// [`MAX_ENTRIES`] entries; kept for a minute, since the game page asks again
/// on every visit.
pub fn candidates(dir: &Path, hints: &Hints) -> Vec<Candidate> {
    type Key = (PathBuf, String, Vec<String>, Vec<String>, Os);
    type Cache = Mutex<Vec<(Key, Instant, Vec<Candidate>)>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let key: Key = (
        dir.to_path_buf(),
        hints.name.to_string(),
        hints.launch_exes.to_vec(),
        hints.launch_paths.to_vec(),
        hints.os,
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(c) = cache.lock() {
        if let Some((_, _, hit)) = c
            .iter()
            .find(|(k, at, _)| *k == key && at.elapsed() < Duration::from_secs(60))
        {
            return hit.clone();
        }
    }
    let found = walk(dir, hints);
    if let Ok(mut c) = cache.lock() {
        c.retain(|(k, at, _)| *k != key && at.elapsed() < Duration::from_secs(60));
        c.push((key, Instant::now(), found.clone()));
    }
    found
}

fn walk(dir: &Path, hints: &Hints) -> Vec<Candidate> {
    let folder = dir
        .file_name()
        .map(|f| super::norm(&f.to_string_lossy()))
        .unwrap_or_default();
    let game = super::norm(hints.name);
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = 0usize;
    let mut visited: HashSet<PathBuf> = HashSet::new();
    if let Ok(real) = std::fs::canonicalize(dir) {
        visited.insert(real);
    }
    // Breadth-first so a large asset or mod folder does not consume MAX_ENTRIES
    // before the install root and shallow binary directories are checked.
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(dir.to_path_buf(), 0)]);
    'outer: while let Some((at, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                break 'outer;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let (is_dir, is_file) = if kind.is_symlink() {
                match std::fs::metadata(&path) {
                    Ok(meta) => (meta.is_dir(), meta.is_file()),
                    Err(_) => continue,
                }
            } else {
                (kind.is_dir(), kind.is_file())
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let rel = path
                .strip_prefix(dir)
                .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase())
                .unwrap_or_else(|_| name.clone());
            if is_dir {
                if hints.os == Os::Mac && name.ends_with(".app") {
                    let size = mac_bundle_size(&path);
                    let score = score(&name, &rel, depth, size, true, &game, &folder, hints);
                    if score > -60 {
                        out.push(Candidate {
                            path: path.to_string_lossy().into_owned(),
                            score,
                            native: true,
                        });
                    }
                    continue;
                }
                if depth < MAX_DEPTH && !SKIP_DIRS.contains(&name.as_str()) {
                    let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                    if visited.insert(key) {
                        queue.push_back((path, depth + 1));
                    }
                }
                continue;
            }
            if !is_file {
                continue;
            }
            let Some(native) = runnable(&path, &name, hints.os) else {
                continue;
            };
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let score = score(&name, &rel, depth, size, native, &game, &folder, hints);
            if score > -60 {
                out.push(Candidate {
                    path: path.to_string_lossy().into_owned(),
                    score,
                    native,
                });
            }
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.path.cmp(&b.path)));
    out.truncate(KEEP);
    out
}

fn mac_bundle_size(bundle: &Path) -> u64 {
    std::fs::read_dir(bundle.join("Contents").join("MacOS"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()))
        .max()
        .unwrap_or(0)
}

/// A game the system installed (`/usr/games/openttd`, a Flatpak's exported
/// command) has no install folder to search: it is on `PATH` under its own
/// name or one of the catalogue's executable names.
pub fn on_path(slug: &str, launch_exes: &[String]) -> Option<Candidate> {
    let path = std::env::var_os("PATH")?;
    on_path_in(slug, launch_exes, &path)
}

fn on_path_in(slug: &str, launch_exes: &[String], path: &std::ffi::OsStr) -> Option<Candidate> {
    let mut names: Vec<String> = vec![slug.to_string(), slug.replace('-', "")];
    names.extend(
        launch_exes
            .iter()
            .filter(|e| !e.contains('.') || e.ends_with(".x86_64") || e.ends_with(".sh"))
            .cloned(),
    );
    // Short names are commands first (`go`, `ed`), games second. Runtimes and
    // names claimed by several games (`java`, `steam`, `dosbox`, `run.sh`)
    // would launch an empty runtime instead of the game.
    names.retain(|n| {
        let lower = n.to_ascii_lowercase();
        lower.len() >= 4
            && !NON_GAME_ON_PATH.contains(&lower.as_str())
            && !hoard_manifest::ludusavi::is_shared_exe(&lower)
            && crate::correlation::is_named_like_game(&lower, None)
    });
    names.dedup();
    for dir in std::env::split_paths(path) {
        for name in &names {
            let file = dir.join(name);
            if runnable(&file, name, Os::current()) == Some(true) || is_script(&file) {
                return Some(Candidate {
                    path: file.to_string_lossy().into_owned(),
                    score: 60,
                    native: true,
                });
            }
        }
    }
    None
}

/// An executable text file: the launch scripts distributions put in `/usr/games`.
fn is_script(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::io::Read;
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
        let mut head = [0u8; 2];
        std::fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok()
            && head == *b"#!"
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

#[cfg(unix)]
fn has_exec_bit(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(unix)]
fn is_native_binary(magic: [u8; 4], os: Os) -> bool {
    match os {
        Os::Linux => magic == *b"\x7fELF",
        Os::Mac => matches!(
            magic,
            [0xfe, 0xed, 0xfa, 0xce]
                | [0xce, 0xfa, 0xed, 0xfe]
                | [0xfe, 0xed, 0xfa, 0xcf]
                | [0xcf, 0xfa, 0xed, 0xfe]
                | [0xca, 0xfe, 0xba, 0xbe]
                | [0xbe, 0xba, 0xfe, 0xca]
        ),
        Os::Windows => false,
    }
}

/// `Some(native)` for a file that starts something on `os`.
fn runnable(path: &Path, name: &str, os: Os) -> Option<bool> {
    if name.ends_with(".exe") {
        return Some(os == Os::Windows);
    }
    if os == Os::Windows {
        return None;
    }
    if name.ends_with(".sh") || name.ends_with(".x86_64") || name.ends_with(".appimage") {
        #[cfg(unix)]
        return has_exec_bit(path).then_some(true);
        #[cfg(not(unix))]
        return Some(true);
    }
    if name.contains('.') && !name.ends_with(".x86") {
        return None;
    }
    // A bare name: a native executable with the execute bit.
    #[cfg(unix)]
    {
        use std::io::Read;
        if !has_exec_bit(path) {
            return None;
        }
        let mut magic = [0u8; 4];
        std::fs::File::open(path)
            .ok()?
            .read_exact(&mut magic)
            .ok()?;
        is_native_binary(magic, os).then_some(true)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn score(
    name: &str,
    rel: &str,
    depth: usize,
    size: u64,
    native: bool,
    game: &str,
    folder: &str,
    hints: &Hints,
) -> i32 {
    let mut s = 0i32;
    if hints.launch_paths.iter().any(|p| p == rel) {
        s += 130;
    } else if hints.launch_exes.iter().any(|e| e == name) {
        s += 100;
    }
    let stem =
        super::norm(
            name.rsplit_once('.')
                .map_or(name, |(stem, ext)| if ext.len() <= 7 { stem } else { name }),
        );
    let stem = stem
        .trim_end_matches("win64shipping")
        .trim_end_matches("shipping")
        .trim_end_matches("x64")
        .trim_end_matches("64");
    for target in [game, folder] {
        if target.is_empty() || stem.len() < 3 {
            continue;
        }
        if stem == target {
            s += 40;
            break;
        }
        if target.contains(stem) || stem.contains(target) {
            s += 20;
            break;
        }
    }
    if let Some((_, cost)) = NEVER_THE_GAME.iter().find(|(word, _)| name.contains(word)) {
        s += cost;
    } else if let Some((_, cost)) = NOT_THE_GAME
        .iter()
        .find(|(word, _)| name.contains(word) && !game.contains(word))
    {
        s += cost;
    }
    if name.contains("shipping") {
        s += 8;
    }
    if matches!(name, "start.sh" | "run.sh" | "launch.sh" | "play.sh") {
        s += 25;
    }
    s -= 5 * depth as i32;
    s += match size {
        0..=99_999 if !name.ends_with(".sh") && !name.ends_with(".app") => -10,
        1_000_000..=9_999_999 => 5,
        10_000_000..=49_999_999 => 10,
        50_000_000.. => 15,
        _ => 0,
    };
    // A Linux build next to a Windows one runs without Proton.
    if native && hints.os != Os::Windows {
        s += 12;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn the_game_beats_its_helpers() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Hollow Knight");
        file(&root.join("hollow_knight.exe"), 650_000);
        file(&root.join("UnityCrashHandler64.exe"), 1_500_000);
        file(&root.join("unins000.exe"), 1_200_000);
        file(&root.join("_CommonRedist/vcredist_x64.exe"), 7_000_000);
        file(&root.join("Tools/Editor.exe"), 30_000_000);
        let hints = Hints {
            name: "Hollow Knight",
            launch_exes: &[],
            launch_paths: &[],
            os: Os::Windows,
        };
        let got = walk(&root, &hints);
        assert!(got[0].path.ends_with("hollow_knight.exe"), "{got:?}");
        assert!(got.iter().all(|c| !c.path.contains("vcredist")));
        assert!(got.iter().all(|c| !c.path.contains("unins")));
    }

    #[test]
    fn the_catalogue_name_wins() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("EYE");
        file(&root.join("EYE.exe"), 300_000);
        file(&root.join("Binaries/Win64/eye_divine.exe"), 20_000_000);
        let names = vec!["eye_divine.exe".to_string()];
        let hints = Hints {
            name: "E.Y.E: Divine Cybermancy",
            launch_exes: &names,
            launch_paths: &[],
            os: Os::Windows,
        };
        assert!(walk(&root, &hints)[0].path.ends_with("eye_divine.exe"));
    }

    #[test]
    fn relative_catalogue_path_beats_same_basename_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Sample");
        file(&root.join("alpha/game.exe"), 60_000_000);
        file(&root.join("Binaries/Win64/game.exe"), 5_000_000);
        let exes = vec!["game.exe".to_string()];
        let paths = vec!["binaries/win64/game.exe".to_string()];
        let hints = Hints {
            name: "Sample",
            launch_exes: &exes,
            launch_paths: &paths,
            os: Os::Windows,
        };
        let got = walk(&root, &hints);
        assert!(
            got[0]
                .path
                .replace('\\', "/")
                .ends_with("Binaries/Win64/game.exe"),
            "{got:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linux_build_runs_without_wine() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Celeste");
        file(&root.join("Celeste.exe"), 2_000_000);
        let elf = root.join("Celeste.bin.x86_64");
        std::fs::write(&elf, b"\x7fELF0000").unwrap();
        let bare = root.join("Celeste");
        let mut body = b"\x7fELF".to_vec();
        body.resize(2_000_000, 0);
        std::fs::write(&bare, body).unwrap();
        std::fs::set_permissions(&bare, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Same name, but not executable: a data file.
        file(&root.join("Content/Celeste"), 10);
        let hints = Hints {
            name: "Celeste",
            launch_exes: &[],
            launch_paths: &[],
            os: Os::Linux,
        };
        let got = walk(&root, &hints);
        assert_eq!(got[0].path, bare.to_string_lossy(), "{got:?}");
        assert!(got[0].native);
        assert!(got
            .iter()
            .any(|c| c.path.ends_with("Celeste.exe") && !c.native));
        assert!(got.iter().all(|c| !c.path.contains("Content")));
        // `.x86_64` without execute bit is skipped so spawn cannot fail with EACCES.
        assert!(got.iter().all(|c| !c.path.ends_with("Celeste.bin.x86_64")));
    }

    #[test]
    fn title_words_are_not_penalised_but_crash_handlers_still_are() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Crash Bandicoot");
        file(&root.join("CrashBandicoot.exe"), 12_000_000);
        file(&root.join("UnityCrashHandler64.exe"), 2_000_000);
        let hints = Hints {
            name: "Crash Bandicoot",
            launch_exes: &[],
            launch_paths: &[],
            os: Os::Windows,
        };
        let got = walk(&root, &hints);
        assert!(got[0].path.ends_with("CrashBandicoot.exe"), "{got:?}");
        assert!(got[0].score >= super::super::GUESS_FLOOR, "{got:?}");
        assert!(got.iter().all(|c| !c.path.contains("UnityCrashHandler")));
    }

    #[test]
    fn bfs_finds_root_exe_despite_huge_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("BigGame");
        let mods = root.join("000_Mods");
        std::fs::create_dir_all(&mods).unwrap();
        for i in 0..=MAX_ENTRIES {
            std::fs::write(mods.join(format!("f{i}.pak")), b"").unwrap();
        }
        file(&root.join("BigGame.exe"), 2_000_000);
        let hints = Hints {
            name: "BigGame",
            launch_exes: &[],
            launch_paths: &[],
            os: Os::Windows,
        };
        let got = walk(&root, &hints);
        assert!(got[0].path.ends_with("BigGame.exe"), "{got:?}");
    }

    #[test]
    fn mac_app_bundle_is_picked_without_walking_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Hades");
        file(&root.join("Hades.app/Contents/MacOS/Hades"), 20_000_000);
        file(&root.join("Hades.app/Contents/Resources/helper.sh"), 100);
        let hints = Hints {
            name: "Hades",
            launch_exes: &[],
            launch_paths: &[],
            os: Os::Mac,
        };
        let got = walk(&root, &hints);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].path.ends_with("Hades.app"), "{got:?}");
        assert!(got[0].native);
    }

    #[cfg(unix)]
    #[test]
    fn on_path_ignores_runtimes_and_generic_scripts() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        for name in ["java", "steam", "dosbox", "run.sh"] {
            let p = tmp.path().join(name);
            std::fs::write(&p, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let exes: Vec<String> = ["java", "steam", "dosbox", "run.sh"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(on_path_in("necesse", &exes, tmp.path().as_os_str()), None);
    }
}
