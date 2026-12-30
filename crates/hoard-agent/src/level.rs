//! Which folder of this machine a save's copies belong in.
//!
//! The server files a save by game and label, never by folder, so the folder found
//! here can sit above or below the one another machine tracked. Anno 1800's copies
//! were taken at `Documents/Anno 1800`; the next install found `Anno 1800/accounts`.
//! Linked as found nothing is damaged, because
//! [`crate::restore::misrooted_snapshot`] refuses to write, but nothing syncs again
//! either: 29 saves of 21 accounts in the last two weeks of Dec 2026.
//!
//! So once a save has copies, they say where it lives. Whoever finds the folder,
//! the heuristic or the model, says which game it is and roughly where; the level
//! is settled here, by comparing file names. Asked on 30-12-2026, the model would
//! have picked `accounts` as well, and in 242 of the 2,999 tracked folders it had
//! walked it preferred one further in.

use crate::detection::path_is_inside;
use crate::junkdirs::{blocked_roots, dangerous_sync_root, ends_with_backup_suffix};
use crate::manifest::Os;
use crate::pathexpand::looks_like_account_id;
use hoard_core::kernel::fileclass::{classify, is_shared_mark, FileClass};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// How far above the folder found the copies are looked for. A model that walks
/// down to `Saved/SaveGames/<account>` starts from a game folder three up.
const MAX_UP: usize = 5;

/// How far inside it.
const MAX_DOWN: usize = 3;

/// Entries read of a folder. Past it the comparison goes by what was seen.
const BUDGET: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Level {
    /// The same folder, or nothing to tell by.
    Here,
    Above {
        up: usize,
        /// Files in common say so, and not just the name of the folder.
        by_files: bool,
        sure: bool,
    },
    Below {
        dir: String,
        sure: bool,
    },
}

/// Where a save's copies go, against the folder that was found for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Home {
    Here,
    There(PathBuf),
    /// The copies were taken from there, and going there on our own could take in
    /// somebody else's saves or leave some of these out.
    Unclear(PathBuf),
}

/// A version and a folder that do not go together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrongLevel {
    why: String,
    pub(crate) home: Home,
}

impl std::fmt::Display for WrongLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

impl std::error::Error for WrongLevel {}

impl WrongLevel {
    /// The refusal to link `asked` to a save whose copies are from `home`.
    pub(crate) fn to_link(asked: &Path, home: PathBuf) -> Self {
        Self {
            why: format!(
                "The copies of this save were taken from {}, not from {}. Link that folder instead.",
                home.display(),
                asked.display()
            ),
            home: Home::Unclear(home),
        }
    }
}

/// Where the copies with these file names go. Reads `dir`: blocking.
pub(crate) fn home_for(dir: &Path, version: &[String]) -> Home {
    let version = version
        .iter()
        .filter(|f| !is_shared_mark(f))
        .map(|f| key(f))
        .collect();
    let local = files_under(dir);
    home_at(dir, &level_of(dir, &local, &version), &version)
}

/// Why a downloaded version must not be written into `target`, when it was taken
/// from another level. `None` when it fits, or when `target` has nothing to tell by.
pub(crate) fn mismatch(target: &Path, version: &HashSet<String>) -> Option<WrongLevel> {
    let local = files_under(target);
    if local.is_empty() {
        return None;
    }
    let level = level_of(target, &local, version);
    let shown = target.display();
    let why = match &level {
        Level::Here => return None,
        Level::Above { up, .. } => format!(
            "this version was taken from {}, which holds {shown}; restoring it here would put a \
             second copy of the save inside the save. Nothing was written. To sync with it, \
             choose that folder for this save",
            above(target, *up).display()
        ),
        Level::Below { dir, .. } => format!(
            "this version was taken from {}, a folder inside {shown}; restoring it here would put \
             that folder's files one level too high. Nothing was written. To sync with it, choose \
             that folder for this save",
            subfolder(target, dir).display()
        ),
    };
    Some(WrongLevel {
        why,
        home: home_at(target, &level, version),
    })
}

/// Told apart by path, not by bytes: the same files of the same game are named the
/// same on both machines even when their contents differ.
fn level_of(target: &Path, local: &HashSet<String>, version: &HashSet<String>) -> Level {
    let aligned = version.iter().filter(|p| local.contains(*p)).count();

    // Taken above: the version holds a folder named like `target`.
    let mut prefix = String::new();
    let mut by_files: Option<(usize, usize, usize)> = None;
    let mut by_name: Option<(usize, usize)> = None;
    let names = target.components().rev().filter_map(|c| match c {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    for (i, name) in names.take(MAX_UP).enumerate() {
        prefix = format!("{name}/{prefix}");
        let mut held = 0;
        let mut found = 0;
        for rest in version.iter().filter_map(|p| p.strip_prefix(&prefix)) {
            held += 1;
            found += usize::from(local.contains(rest));
        }
        if found > 2 * aligned && by_files.is_none_or(|(n, ..)| found > n) {
            by_files = Some((found, held, i + 1));
        }
        if held > 0
            && aligned == 0
            && by_name.is_none_or(|(n, _)| held > n)
            && !local.iter().any(|p| p.starts_with(&prefix))
        {
            by_name = Some((held, i + 1));
        }
    }
    // The version is little else than that folder.
    let mostly = |held: usize| held * 10 >= version.len() * 8;
    if let Some((found, held, up)) = by_files {
        return Level::Above {
            up,
            by_files: true,
            sure: mostly(held) || 2 * found >= held.min(local.len()),
        };
    }
    if let Some((held, up)) = by_name {
        // No file in common: a new game started here, or an empty folder.
        return Level::Above {
            up,
            by_files: false,
            sure: mostly(held),
        };
    }

    // Taken below: its files are what one subfolder of `target` holds.
    let mut by_subdir: HashMap<&str, usize> = HashMap::new();
    for path in local {
        for (cut, _) in path.match_indices('/').take(MAX_DOWN) {
            if version.contains(&path[cut + 1..]) {
                *by_subdir.entry(&path[..cut]).or_default() += 1;
            }
        }
    }
    match by_subdir.into_iter().map(|(d, n)| (n, d)).max() {
        Some((n, dir)) if n > 2 * aligned => Level::Below {
            dir: dir.to_string(),
            sure: 2 * n >= version.len() && !leaves_saves_out(local, dir),
        },
        _ => Level::Here,
    }
}

/// Whether narrowing the save to `dir` would stop covering saves that sit beside
/// it: another player's, or the ones `dir` is a backup of.
fn leaves_saves_out(local: &HashSet<String>, dir: &str) -> bool {
    let inside = format!("{dir}/");
    dir.split('/').any(ends_with_backup_suffix)
        || local
            .iter()
            .any(|p| !p.starts_with(&inside) && classify(p, &[]) == FileClass::SaveData)
}

fn home_at(dir: &Path, level: &Level, version: &HashSet<String>) -> Home {
    let (to, sure) = match level {
        Level::Here => return Home::Here,
        Level::Above { up, by_files, sure } => {
            let to = above(dir, *up);
            let wide = holds_every_game(&to);
            // Nothing is backed up from there, so the name is a coincidence: a game
            // that keeps a folder called like itself.
            if wide && !by_files {
                return Home::Here;
            }
            let sure = *sure && !wide && !takes_somebody_in(dir, *up, version);
            (to, sure)
        }
        Level::Below { dir: name, sure } => (subfolder(dir, name), *sure),
    };
    if sure {
        Home::There(to)
    } else {
        Home::Unclear(to)
    }
}

/// `Documents`, `My Games`, `RenPy`: never one game's save.
fn holds_every_game(dir: &Path) -> bool {
    dangerous_sync_root(dir).is_some()
        || blocked_roots(Os::current())
            .iter()
            .any(|root| path_is_inside(root, dir) && path_is_inside(dir, root))
}

/// Whether widening the save by `up` folders would take in another account's: the
/// games that keep one folder per account (`SaveGames/<steam id>`), on a machine
/// where more than one plays, when the copies know nothing of the others.
fn takes_somebody_in(dir: &Path, up: usize, version: &HashSet<String>) -> bool {
    let home = above(dir, up);
    dir.ancestors().take(up).any(|own| {
        let (Some(name), Some(parent)) = (own.file_name(), own.parent()) else {
            return false;
        };
        if !looks_like_account_id(&name.to_string_lossy()) {
            return false;
        }
        let beside = parent
            .strip_prefix(&home)
            .map(|rel| key(&rel.to_string_lossy()))
            .unwrap_or_default();
        let Ok(read) = std::fs::read_dir(parent) else {
            return false;
        };
        read.flatten().any(|entry| {
            let other = entry.file_name().to_string_lossy().into_owned();
            if entry.file_name() == name || !looks_like_account_id(&other) || !entry.path().is_dir()
            {
                return false;
            }
            let inside = match beside.as_str() {
                "" => format!("{}/", other.to_lowercase()),
                beside => format!("{beside}/{}/", other.to_lowercase()),
            };
            !version.iter().any(|p| p.starts_with(&inside))
        })
    })
}

fn above(dir: &Path, up: usize) -> PathBuf {
    dir.ancestors().nth(up).unwrap_or(dir).to_path_buf()
}

/// `dir` inside `root`, spelled as it is on disk: the comparison is in lowercase.
fn subfolder(root: &Path, dir: &str) -> PathBuf {
    dir.split('/').fold(root.to_path_buf(), |at, name| {
        std::fs::read_dir(&at)
            .into_iter()
            .flatten()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().to_lowercase() == name)
            .map_or_else(|| at.join(name), |e| e.path())
    })
}

/// A relative path as the comparison reads it.
pub(crate) fn key(rel: &str) -> String {
    rel.replace('\\', "/").to_lowercase()
}

/// Every file under `root`, as [`key`]s, up to [`BUDGET`] entries.
pub(crate) fn files_under(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut seen = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            seen += 1;
            if seen > BUDGET {
                return out;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() && !ft.is_symlink() {
                stack.push(path);
            } else if ft.is_file() {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.insert(key(&rel.to_string_lossy()));
                }
            }
        }
    }
    out
}

// ---- left to the user

/// Links automatic mode found [`Home::Unclear`], with the version it looked at.
/// It passes every ten minutes, and asking the server for the same list to reach
/// the same answer helps nobody.
static LEFT_TO_USER: Mutex<Vec<(String, Option<i64>, PathBuf)>> = Mutex::new(Vec::new());

pub(crate) fn leave_to_user(save_id: &str, version: Option<i64>, found: &Path) {
    if let Ok(mut left) = LEFT_TO_USER.lock() {
        left.retain(|(id, ..)| id != save_id);
        left.push((save_id.to_string(), version, found.to_path_buf()));
    }
}

pub(crate) fn is_left_to_user(save_id: &str, version: Option<i64>, found: &Path) -> bool {
    LEFT_TO_USER.lock().is_ok_and(|left| {
        left.iter()
            .any(|(id, v, p)| id == save_id && *v == version && p == found)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(root: &Path, files: &[&str]) {
        for f in files {
            let path = root.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, f).unwrap();
        }
    }

    fn version(files: &[&str]) -> Vec<String> {
        files.iter().map(|f| f.to_string()).collect()
    }

    /// Anno 1800 on the 30-12-2026 Windows: found at `accounts`, copies taken from
    /// the folder that holds it.
    #[test]
    fn copies_from_the_folder_above_are_followed_up() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Anno 1800");
        tree(
            &game,
            &[
                "accounts/7f/Autosave 1.a7s",
                "accounts/7f/Autosave 2.a7s",
                "accounts/7f/profile.a7p",
                "config/engine.ini",
            ],
        );
        // As a Windows machine names them.
        let copies = version(&[
            "accounts\\7f\\Autosave 1.a7s",
            "accounts\\7f\\Autosave 2.a7s",
            "accounts\\7f\\Autosave 3.a7s",
            "photography\\shot.jpg",
            "config\\engine.ini",
        ]);
        assert_eq!(
            home_for(&game.join("accounts"), &copies),
            Home::There(game.clone())
        );
        assert_eq!(home_for(&game, &copies), Home::Here);
    }

    #[test]
    fn copies_from_a_folder_inside_are_followed_down() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("userdata/1/268910");
        // What Steam keeps beside `remote` is not the player's.
        tree(
            &app,
            &["Remote/slot_0.sav", "Remote/slot_1.sav", "remotecache.vdf"],
        );
        let copies = version(&["slot_0.sav", "slot_1.sav"]);
        assert_eq!(home_for(&app, &copies), Home::There(app.join("Remote")));

        let deep = tmp.path().join("Deep");
        tree(&deep, &["Saved/SaveGames/a.sav", "Saved/SaveGames/b.sav"]);
        assert_eq!(
            home_for(&deep, &version(&["a.sav", "b.sav"])),
            Home::There(deep.join("Saved").join("SaveGames"))
        );
    }

    /// The model goes as far in as the saves themselves, so the copies can be
    /// several folders up.
    #[test]
    fn several_levels_up_are_one_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Phoenix");
        let found = game.join("Saved/SaveGames/76561198000000001");
        tree(&found, &["HL-00-00.sav", "HL-01-00.sav"]);
        let copies = version(&[
            "Saved/SaveGames/76561198000000001/HL-00-00.sav",
            "Saved/SaveGames/76561198000000001/HL-01-00.sav",
            "Saved/Config/Game.ini",
        ]);
        assert_eq!(home_for(&found, &copies), Home::There(game));
    }

    /// Another account on this machine is somebody else's save, unless the copies
    /// already hold it.
    #[test]
    fn another_accounts_saves_are_not_taken_in() {
        let tmp = tempfile::tempdir().unwrap();
        let all = tmp.path().join("SaveGames");
        let (mine, other) = ("76561198000000001", "76561198000000002");
        tree(
            &all,
            &[
                &format!("{mine}/a.sav"),
                &format!("{mine}/b.sav"),
                &format!("{other}/a.sav"),
            ],
        );
        let one = version(&[&format!("{mine}/a.sav"), &format!("{mine}/b.sav")]);
        assert_eq!(home_for(&all.join(mine), &one), Home::Unclear(all.clone()));

        let both = version(&[
            &format!("{mine}/a.sav"),
            &format!("{mine}/b.sav"),
            &format!("{other}/a.sav"),
        ]);
        assert_eq!(home_for(&all.join(mine), &both), Home::There(all));
    }

    /// A new machine, where the game has saved nothing yet: writing the copies in
    /// the folder found would nest them.
    #[test]
    fn an_empty_folder_goes_by_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let found = tmp.path().join("Game/saves");
        let mostly = version(&["saves/1.sav", "saves/2.sav", "saves/3.sav", "saves/4.sav"]);
        assert_eq!(
            home_for(&found, &mostly),
            Home::There(tmp.path().join("Game"))
        );
        // Half of it is elsewhere: the folder may well be a `saves` of its own.
        let half = version(&["saves/1.sav", "profile.dat"]);
        assert_eq!(
            home_for(&found, &half),
            Home::Unclear(tmp.path().join("Game"))
        );
        assert_eq!(home_for(&found, &version(&["1.sav"])), Home::Here);
        assert_eq!(home_for(&found, &[]), Home::Here);
    }

    /// A game that keeps a folder called like its own. Nothing is backed up from the
    /// folder that holds every game's.
    #[test]
    fn a_name_alone_never_reaches_a_folder_too_wide() {
        let mut wide: Vec<PathBuf> = blocked_roots(Os::current()).into_iter().collect();
        assert!(!wide.is_empty());
        wide.push("/home/someone".into());
        wide.push("C:/Users/someone/Documents".into());
        for root in wide {
            let found = root.join("no-such-game-3012");
            let copies = version(&["no-such-game-3012/1.sav", "no-such-game-3012/2.sav"]);
            assert_eq!(home_for(&found, &copies), Home::Here, "{}", root.display());
        }
    }

    /// Going down leaves out whatever is beside: a backup's original, another
    /// profile, or saves the game keeps loose.
    #[test]
    fn a_folder_inside_is_not_taken_when_saves_would_stay_out() {
        let tmp = tempfile::tempdir().unwrap();
        let unclear = |name: &str, files: &[&str], dir: &str| {
            let root = tmp.path().join(name);
            tree(&root, files);
            assert_eq!(
                home_for(&root, &version(&["a.sav", "b.sav"])),
                Home::Unclear(root.join(dir)),
                "{name}"
            );
        };
        unclear(
            "bak",
            &["Saves_backup/a.sav", "Saves_backup/b.sav"],
            "Saves_backup",
        );
        unclear("loose", &["one/a.sav", "one/b.sav", "global.sav"], "one");
        unclear(
            "profiles",
            &["p1/a.sav", "p1/b.sav", "p2/a.sav", "p2/b.sav"],
            "p2",
        );
    }

    #[test]
    fn the_same_folder_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let saves = tmp.path().join("Saves");
        tree(
            &saves,
            &["slot1.sav", "backup/slot1.sav", "Saves/slot1.sav"],
        );
        let copies = version(&["slot1.sav", "slot2.sav", "Saves/slot1.sav"]);
        assert_eq!(home_for(&saves, &copies), Home::Here);
        // The marks of a shared type are Hoard's, not files of the game.
        let marks = version(&[&hoard_core::kernel::fileclass::shared_mark("saves")]);
        assert_eq!(home_for(&saves, &marks), Home::Here);
    }

    /// The refusal to write carries where the version does belong, which is what
    /// gets a save linked one level off going again.
    #[test]
    fn a_refused_version_says_where_it_goes() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Game");
        tree(&game, &["accounts/1.sav", "accounts/2.sav"]);
        let copies: HashSet<String> = ["accounts/1.sav", "accounts/2.sav", "opt.ini"]
            .map(String::from)
            .into();
        let wrong = mismatch(&game.join("accounts"), &copies).unwrap();
        assert_eq!(wrong.home, Home::There(game.clone()));
        assert!(wrong.to_string().contains("Nothing was written"));
        assert!(mismatch(&game, &copies).is_none());

        let failed = anyhow::Error::from(wrong).context("restoring");
        assert!(failed.downcast_ref::<WrongLevel>().is_some());
    }

    #[test]
    fn a_link_left_to_the_user_is_looked_at_again_with_a_new_version() {
        let found = Path::new("/x/saves");
        assert!(!is_left_to_user("level-1", Some(3), found));
        leave_to_user("level-1", Some(3), found);
        assert!(is_left_to_user("level-1", Some(3), found));
        assert!(!is_left_to_user("level-1", Some(4), found));
        assert!(!is_left_to_user("level-1", Some(3), Path::new("/x")));
    }
}
