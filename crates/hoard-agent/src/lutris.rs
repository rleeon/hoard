//! The game Lutris is running, from the file it keeps while one runs.
//!
//! Lutris writes the game's name to `~/.cache/lutris/now-playing.txt` when the
//! game starts and deletes it when the game stops (`lutris/game.py` in 0.5.22).
//! Inside the Flatpak, where the host's processes can't be seen, that is how a
//! Lutris game reads as running; checked on 01-12-2026 with Doki Doki Literature
//! Club, the file was gone a second after the game quit. A Lutris that dies with
//! a game up leaves the file behind, and only a boot clears it: a file older
//! than the boot is ignored.
//!
//! The Flatpak build of Lutris keeps its cache under `~/.var/app`, which no other
//! Flatpak can read, so only a Lutris installed on the host is seen.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn now_playing() -> Option<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    read_now_playing(
        &home.join(".cache/lutris/now-playing.txt"),
        sysinfo::System::boot_time(),
    )
}

fn read_now_playing(path: &Path, boot_secs: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    if mtime < boot_secs {
        return None;
    }
    let name = std::fs::read_to_string(path).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn reads_the_name_while_the_file_is_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("now-playing.txt");
        assert_eq!(read_now_playing(&path, 0), None);
        std::fs::write(&path, "Doki Doki Literature Club!").unwrap();
        assert_eq!(
            read_now_playing(&path, 0).as_deref(),
            Some("Doki Doki Literature Club!")
        );
        // Left behind before the boot: nothing runs.
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(read_now_playing(&path, now + 60), None);
        std::fs::write(&path, "\n").unwrap();
        assert_eq!(read_now_playing(&path, 0), None);
    }
}
