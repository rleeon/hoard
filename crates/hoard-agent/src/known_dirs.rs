//! Rules out paths that are not there without asking the disk for each one.
//!
//! A detection pass tries every template of 22,000 games in every place a game can
//! save, and again inside every Wine prefix. On a machine with nine prefixes that
//! was 187,000 questions to the disk every ten minutes, nearly all of them about
//! something inside a folder that does not exist. Listing once each folder that
//! does exist answers those from memory.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// A folder with more entries than this is asked about path by path.
const MAX_LISTED: usize = 20_000;

/// The folders one pass has listed. What it knows is as old as the pass, so it is
/// made for one and dropped with it.
#[derive(Default)]
pub struct KnownDirs(Option<RwLock<HashMap<PathBuf, Listing>>>);

enum Listing {
    /// The names in the folder, lowercased.
    Names(HashSet<String>),
    Missing,
    /// It is there and cannot be listed, or it is too big to.
    Unlisted,
}

impl KnownDirs {
    /// Knows nothing, so nothing is ruled out: for a question or two.
    pub fn none() -> Self {
        Self(None)
    }

    /// For the length of one pass. On macOS it knows nothing: listing someone's
    /// Documents can raise a permission prompt that asking about one path does not.
    pub fn for_one_pass() -> Self {
        if cfg!(target_os = "macos") {
            return Self::none();
        }
        Self(Some(RwLock::default()))
    }

    pub fn exists(&self, path: &Path) -> bool {
        self.may_exist(path) && path.exists()
    }

    /// `false` only when the path is certainly not there.
    pub fn may_exist(&self, path: &Path) -> bool {
        let (Some(listed), Some(parent), Some(name)) = (&self.0, path.parent(), path.file_name())
        else {
            return true;
        };
        if !path.is_absolute() {
            return true;
        }
        let known = listed.read().unwrap_or_else(|e| e.into_inner());
        if let Some(listing) = known.get(parent) {
            return listing.may_hold(name);
        }
        drop(known);
        if !self.may_exist(parent) {
            return false;
        }
        let listing = Listing::of(parent);
        let may = listing.may_hold(name);
        listed
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(parent.to_path_buf(), listing);
        may
    }
}

/// Names the system may find under another spelling are left for it to look up:
/// macOS and some file systems compose accents, Windows drops a final dot or space
/// and answers to `PROGRA~1`.
fn spelled_one_way(name: &str) -> bool {
    name.is_ascii() && !name.contains(['~', ':']) && !name.ends_with(['.', ' '])
}

impl Listing {
    fn of(dir: &Path) -> Self {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Self::Missing,
            Err(_) => return Self::Unlisted,
        };
        let mut names = HashSet::new();
        for entry in entries {
            let Ok(entry) = entry else {
                return Self::Unlisted;
            };
            if names.len() == MAX_LISTED {
                return Self::Unlisted;
            }
            names.insert(entry.file_name().to_string_lossy().to_lowercase());
        }
        Self::Names(names)
    }

    fn may_hold(&self, name: &OsStr) -> bool {
        match self {
            Self::Names(names) => name
                .to_str()
                .filter(|n| spelled_one_way(n))
                .is_none_or(|n| names.contains(&n.to_lowercase())),
            Self::Missing => false,
            Self::Unlisted => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_agrees_with_the_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("Vendor/Game/Saves")).unwrap();
        std::fs::write(root.join("Vendor/Game/settings.ini"), "").unwrap();
        std::fs::create_dir(root.join("Pokémon")).unwrap();
        let known = KnownDirs(Some(RwLock::default()));
        for path in [
            "Vendor",
            "Vendor/Game/Saves",
            "Vendor/Game/Saves/slot1",
            "Vendor/Game/settings.ini",
            "Vendor/Game/settings.ini/inside a file",
            "vendor/game/saves",
            "Other/Game/Saves",
            "Vendor/Game./Saves",
            "Vendor/../Vendor/Game",
            "Pokémon",
            "Pokemon",
            "VENDOR~1/Game",
        ] {
            let path = root.join(path);
            assert_eq!(known.exists(&path), path.exists(), "{}", path.display());
        }
        assert!(KnownDirs::none().may_exist(&root.join("Other/Game")));
        assert!(!known.may_exist(&root.join("Other/Game")));
    }

    #[cfg(unix)]
    #[test]
    fn links_and_folders_it_cannot_list_are_left_to_the_disk() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("real/Saves")).unwrap();
        symlink(root.join("real"), root.join("link")).unwrap();
        symlink(root.join("gone"), root.join("broken")).unwrap();
        let shut = root.join("shut");
        std::fs::create_dir_all(shut.join("Saves")).unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o311)).unwrap();

        let known = KnownDirs(Some(RwLock::default()));
        assert!(known.exists(&root.join("link/Saves")));
        assert!(!known.exists(&root.join("broken")));
        assert!(!known.exists(&root.join("broken/Saves")));
        assert!(known.exists(&shut.join("Saves")));
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}
