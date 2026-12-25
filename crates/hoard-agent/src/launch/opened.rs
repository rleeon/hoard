//! The games Hoard opened that are still open.
//!
//! `hoard run` starts the game and waits for it, so while it waits the game is
//! being played, whatever its program is called. It says so with a file it keeps
//! locked: the system lets go of the lock however `hoard run` ends, and the service
//! still finds it after a restart, which a message at launch would not survive.
//!
//! Until 25-12-2026 the service looked for every game among the processes, even one
//! Hoard had just opened. GTA VI's launcher and program share no name with the game,
//! and seventy minutes of it counted as none.

use std::collections::HashSet;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{ensure, Result};

use crate::config::CliConfig;

/// Younger than this, a file nobody holds may be about to be locked.
const SETTLED: Duration = Duration::from_secs(60);

/// Its game counts as open until this is dropped.
pub struct Opened {
    path: PathBuf,
    file: Option<File>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn dir() -> Result<PathBuf> {
    Ok(CliConfig::state_dir()?.join("opened"))
}

/// Says that `slug` is open.
pub fn mark(slug: &str) -> Result<Opened> {
    mark_in(&dir()?, slug)
}

fn mark_in(dir: &Path, slug: &str) -> Result<Opened> {
    // It becomes a file name.
    ensure!(
        hoard_core::ids::slugify(slug) == slug,
        "{slug} is not a slug"
    );
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{slug}.{}", std::process::id()));
    let file = File::create(&path)?;
    file.lock()?;
    Ok(Opened {
        path,
        file: Some(file),
    })
}

/// The games open now.
pub fn slugs() -> HashSet<String> {
    dir().map(|d| slugs_in(&d)).unwrap_or_default()
}

fn slugs_in(dir: &Path) -> HashSet<String> {
    let mut open = HashSet::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return open;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Shared, so two readers at once do not take each other for a game.
        let held = File::open(&path).map(|f| f.try_lock_shared());
        match held {
            Ok(Err(TryLockError::WouldBlock)) => {
                if let Some(slug) = path.file_stem().and_then(|s| s.to_str()) {
                    open.insert(slug.to_string());
                }
            }
            Ok(Ok(())) if settled(&path) => {
                let _ = std::fs::remove_file(&path);
            }
            _ => {}
        }
    }
    open
}

fn settled(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > SETTLED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_open_for_as_long_as_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        assert!(slugs_in(dir.path()).is_empty());
        let gta = mark_in(dir.path(), "larp").unwrap();
        let rust = mark_in(dir.path(), "rust").unwrap();
        assert_eq!(
            slugs_in(dir.path()),
            HashSet::from(["larp".to_string(), "rust".to_string()])
        );
        drop(gta);
        assert_eq!(slugs_in(dir.path()), HashSet::from(["rust".to_string()]));
        drop(rust);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_a_killed_run_leaves_is_not_a_game() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("larp.1");
        let new = dir.path().join("rust.2");
        let file = File::create(&old).unwrap();
        file.set_modified(std::time::SystemTime::now() - SETTLED * 2)
            .unwrap();
        drop(file);
        File::create(&new).unwrap();
        assert!(slugs_in(dir.path()).is_empty());
        // The new one could be a game that is starting.
        assert!(!old.exists() && new.exists());
    }

    #[test]
    fn only_a_slug_becomes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["../larp", "a/b", "Larp", ""] {
            assert!(mark_in(dir.path(), bad).is_err(), "{bad}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
