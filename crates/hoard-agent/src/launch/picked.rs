//! The programs picked for Play, read as a sign that their game is open.
//!
//! The process list is matched by the game's name, its folder and the files it
//! writes. A program the user picked can fail all three and still be the game to
//! them: a launcher in its own folder left the page offering Play with it open.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use super::stop::norm_path;
use super::LaunchConfig;

struct Pick {
    path: PathBuf,
    key: String,
    slug: String,
}

/// By file name, so a process that is none of them costs one lookup.
#[derive(Default)]
pub struct Picked(HashMap<String, Vec<Pick>>);

impl Picked {
    pub fn load() -> Self {
        Self::of(&super::load_all())
    }

    /// Leaves out what runs for more than one game, since seeing it open does not
    /// say which: a program picked for several, an emulator, a store's client.
    fn of(all: &BTreeMap<String, LaunchConfig>) -> Self {
        let mut games_of: HashMap<String, usize> = HashMap::new();
        let mut picks = Vec::new();
        for (slug, config) in all {
            let Some(program) = config.program.as_deref().map(str::trim) else {
                continue;
            };
            let path = PathBuf::from(program);
            let Some(leaf) = path.file_name().map(|f| f.to_string_lossy().to_lowercase()) else {
                continue;
            };
            let key = norm_path(&path);
            *games_of.entry(key.clone()).or_default() += 1;
            if crate::emulators::by_process(&leaf).is_none()
                && crate::correlation::is_game_like(&leaf, Some(&path))
            {
                let slug = slug.clone();
                picks.push((leaf, Pick { path, key, slug }));
            }
        }
        let mut by_leaf: HashMap<String, Vec<Pick>> = HashMap::new();
        for (leaf, pick) in picks {
            if games_of[&pick.key] == 1 {
                by_leaf.entry(leaf).or_default().push(pick);
            }
        }
        Picked(by_leaf)
    }

    /// The game this process is the program of. Without a path, which the system
    /// may keep to itself for a program run as administrator, its name decides as
    /// long as one game alone has it.
    pub fn game_of(&self, name: &str, exe: Option<&Path>) -> Option<&str> {
        if self.0.is_empty() {
            return None;
        }
        let Some(exe) = exe else {
            return match self.0.get(&name.to_lowercase())?.as_slice() {
                [only] => Some(&only.slug),
                _ => None,
            };
        };
        let leaf = exe.file_name()?.to_string_lossy().to_lowercase();
        let picks = self.0.get(&leaf)?;
        let key = norm_path(exe);
        picks
            .iter()
            .find(|p| p.key == key)
            .or_else(|| picks.iter().find(|p| same_file(&p.path, exe)))
            .map(|p| p.slug.as_str())
    }
}

/// The system names a process with links resolved, and the pick is kept as it was
/// chosen: `/home` is a link to `/var/home` on the immutable distributions.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(picks: &[(&str, &str)]) -> Picked {
        let all = picks
            .iter()
            .map(|(slug, program)| {
                let config = LaunchConfig {
                    program: Some(program.to_string()),
                    ..LaunchConfig::default()
                };
                (slug.to_string(), config)
            })
            .collect();
        Picked::of(&all)
    }

    #[test]
    fn a_picked_launcher_is_its_game_whatever_it_is_called() {
        let p = picked(&[("some-game", "/games/Another Name/TheLauncher.exe")]);
        let at = |path: &str| p.game_of("TheLauncher.exe", Some(Path::new(path)));
        assert_eq!(at("/games/Another Name/TheLauncher.exe"), Some("some-game"));
        assert_eq!(at("/elsewhere/TheLauncher.exe"), None);
        assert_eq!(p.game_of("thelauncher.exe", None), Some("some-game"));
        assert_eq!(p.game_of("other.exe", None), None);
    }

    #[test]
    fn what_runs_for_several_games_names_none() {
        let p = picked(&[
            ("one", "/games/shared/start.exe"),
            ("two", "/games/shared/start.exe"),
            ("three", "/emus/eden.exe"),
            ("four", "/apps/Steam/steam.exe"),
            ("five", "/games/five/play.exe"),
            ("six", "/games/six/play.exe"),
        ]);
        for path in [
            "/games/shared/start.exe",
            "/emus/eden.exe",
            "/apps/Steam/steam.exe",
        ] {
            assert_eq!(p.game_of("x", Some(Path::new(path))), None, "{path}");
        }
        let six = Path::new("/games/six/play.exe");
        assert_eq!(p.game_of("play.exe", Some(six)), Some("six"));
        assert_eq!(p.game_of("play.exe", None), None, "two games, one name");
    }

    #[cfg(unix)]
    #[test]
    fn a_pick_reached_through_a_link_is_the_same_program() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("var");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("game"), "").unwrap();
        std::os::unix::fs::symlink(&real, tmp.path().join("home")).unwrap();
        let chosen = tmp.path().join("home/game");
        let p = picked(&[("linked", chosen.to_str().unwrap())]);
        let seen = real.canonicalize().unwrap().join("game");
        assert_eq!(p.game_of("game", Some(&seen)), Some("linked"));
    }
}
