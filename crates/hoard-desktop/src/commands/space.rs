//! What Hoard itself takes on this device's disk, for Settings › Space: the
//! conflict copies the agent parks before a newer cloud version replaces a
//! local file. The saves themselves are the
//! user's and are only counted, never touched, from here.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// The conflict copies of one save: `<state>/conflicts/<save_id>/<when>/…`.
#[derive(Serialize)]
pub struct ConflictGroup {
    pub save_id: String,
    pub copies: u32,
    pub bytes: u64,
    /// Folder names are the moment they were made (RFC 3339 with `-` for `:`).
    pub newest: Option<String>,
}

#[derive(Serialize)]
pub struct SpaceReport {
    pub conflicts: Vec<ConflictGroup>,
    pub conflicts_bytes: u64,
}

fn state_dir() -> Result<PathBuf, String> {
    hoard_agent::config::CliConfig::state_dir().map_err(|e| e.to_string())
}

/// Bytes under `dir`, links not followed. Zero for what cannot be read.
fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

fn conflicts_in(root: &Path) -> Vec<ConflictGroup> {
    let Ok(saves) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<ConflictGroup> = saves
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|save| {
            let mut copies = 0;
            let mut newest: Option<String> = None;
            if let Ok(stamps) = std::fs::read_dir(save.path()) {
                for stamp in stamps.flatten() {
                    if !stamp.file_type().is_ok_and(|t| t.is_dir()) {
                        continue;
                    }
                    copies += 1;
                    let name = stamp.file_name().to_string_lossy().into_owned();
                    if newest.as_ref().is_none_or(|n| name > *n) {
                        newest = Some(name);
                    }
                }
            }
            ConflictGroup {
                save_id: save.file_name().to_string_lossy().into_owned(),
                copies,
                bytes: size_of(&save.path()),
                newest,
            }
        })
        .filter(|g| g.copies > 0)
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.bytes));
    out
}

#[tauri::command]
pub async fn local_space() -> Result<SpaceReport, String> {
    let state = state_dir()?;
    tokio::task::spawn_blocking(move || {
        let conflicts = conflicts_in(&state.join("conflicts"));
        let conflicts_bytes = conflicts.iter().map(|g| g.bytes).sum();
        SpaceReport {
            conflicts,
            conflicts_bytes,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Deletes the conflict copies of `save_id`, or of every save when `None`.
/// Returns the bytes freed. A save id is a folder name and nothing more: one
/// with a separator or a dot in it is refused rather than joined.
#[tauri::command]
pub async fn clear_conflicts(save_id: Option<String>) -> Result<u64, String> {
    if let Some(id) = &save_id {
        if !plain_id(id) {
            return Err(format!("not a save id: {id:?}"));
        }
    }
    let root = state_dir()?.join("conflicts");
    tokio::task::spawn_blocking(move || {
        let targets: Vec<PathBuf> = match save_id {
            Some(id) => vec![root.join(id)],
            None => std::fs::read_dir(&root)
                .map(|it| {
                    it.flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|e| e.path())
                        .collect()
                })
                .unwrap_or_default(),
        };
        let mut freed = 0;
        for dir in targets {
            let bytes = size_of(&dir);
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => freed += bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("could not delete {}: {e}", dir.display())),
            }
        }
        tracing::info!(freed, "conflict copies deleted from Settings");
        Ok(freed)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::{conflicts_in, plain_id};

    #[test]
    fn only_a_bare_folder_name_is_a_save_id() {
        assert!(plain_id("3c9a8b74-7f56-46a7-926b-bf4c952b2be3"));
        assert!(!plain_id(""));
        assert!(!plain_id(".."));
        assert!(!plain_id("a/b"));
        assert!(!plain_id(r"a\b"));
    }

    #[test]
    fn conflict_copies_are_counted_per_save_biggest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (save, stamp, bytes) in [
            ("small", "2026-12-01T10-00-00Z", 3usize),
            ("big", "2026-12-01T10-00-00Z", 10),
            ("big", "2026-12-03T19-26-56Z", 20),
        ] {
            let d = root.join(save).join(stamp);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("_autosave1.zip"), vec![0u8; bytes]).unwrap();
        }
        std::fs::create_dir_all(root.join("empty")).unwrap();

        let groups = conflicts_in(root);
        assert_eq!(groups.len(), 2, "a save with no copies is left out");
        assert_eq!(groups[0].save_id, "big");
        assert_eq!(groups[0].copies, 2);
        assert_eq!(groups[0].bytes, 30);
        assert_eq!(groups[0].newest.as_deref(), Some("2026-12-03T19-26-56Z"));
        assert_eq!(groups[1].bytes, 3);
    }
}
