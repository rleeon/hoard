//! Local disk space used by Hoard's own conflict copies, and clearing them.
//! The saves themselves are only ever read, never touched from here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::CliConfig;
use crate::library;
use crate::state::CliState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictGroup {
    pub save_id: String,
    pub display_name: String,
    pub copies: u32,
    pub bytes: u64,
    /// Folder names record when they were created (RFC 3339 with `-` for `:`).
    pub newest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceReport {
    pub conflicts: Vec<ConflictGroup>,
    pub conflicts_bytes: u64,
}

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

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn conflicts_in(root: &Path, names: &HashMap<String, String>) -> Vec<ConflictGroup> {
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
            let save_id = save.file_name().to_string_lossy().into_owned();
            let display_name = names
                .get(&save_id)
                .cloned()
                .unwrap_or_else(|| "Removed save".to_string());
            ConflictGroup {
                save_id,
                display_name,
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

pub fn local_space() -> Result<SpaceReport> {
    let state_dir = CliConfig::state_dir()?;
    let mut names = HashMap::new();
    if let Ok((state, _)) = CliState::load_default() {
        for (id, st) in &state.saves {
            names.insert(id.clone(), library::display_name_for_slug(&st.game_slug));
        }
    }
    let conflicts = conflicts_in(&state_dir.join("conflicts"), &names);
    let conflicts_bytes = conflicts.iter().map(|g| g.bytes).sum();
    Ok(SpaceReport {
        conflicts,
        conflicts_bytes,
    })
}

/// Delete conflict copies of `save_id`, or of every save when `None`.
/// Returns bytes freed. Refuses anything that is not a bare save id.
pub fn clear_conflicts(save_id: Option<&str>) -> Result<u64> {
    let state_dir = CliConfig::state_dir()?;
    clear_conflicts_in(&state_dir.join("conflicts"), save_id)
}

fn clear_conflicts_in(root: &Path, save_id: Option<&str>) -> Result<u64> {
    if let Some(id) = save_id {
        if !plain_id(id) {
            bail!("not a save id: {id:?}");
        }
    }
    let targets: Vec<PathBuf> = match save_id {
        Some(id) => vec![root.join(id)],
        None => std::fs::read_dir(root)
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
            Err(e) => {
                return Err(e).with_context(|| format!("deleting {}", dir.display()));
            }
        }
    }
    tracing::info!(freed, "conflict copies deleted");
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_folder_name_is_a_save_id() {
        assert!(plain_id("3c9a8b74-7f56-46a7-926b-bf4c952b2be3"));
        assert!(!plain_id(""));
        assert!(!plain_id(".."));
        assert!(!plain_id("a/b"));
        assert!(!plain_id(r"a\b"));
    }

    #[test]
    fn conflict_copies_are_counted_and_cleared() {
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

        let names = HashMap::from([("big".into(), "Factorio".into())]);
        let groups = conflicts_in(root, &names);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].save_id, "big");
        assert_eq!(groups[0].display_name, "Factorio");
        assert_eq!(groups[0].copies, 2);
        assert_eq!(groups[0].bytes, 30);
        assert_eq!(groups[1].display_name, "Removed save");

        let freed = clear_conflicts_in(root, Some("big")).unwrap();
        assert_eq!(freed, 30);
        assert_eq!(conflicts_in(root, &names).len(), 1);

        assert!(clear_conflicts_in(root, Some("../escape")).is_err());

        let rest = clear_conflicts_in(root, None).unwrap();
        assert_eq!(rest, 3);
        assert!(conflicts_in(root, &names).is_empty());
    }
}
