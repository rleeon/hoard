//! The latest notices, kept so they can be read after the notification is gone.
//!
//! A row is what happened, not the sentence that told it: [`super::text`] writes it
//! when somebody asks, so the list follows the language the user has now.
//!
//! It keeps the news whose switch is off too. A switch says what may interrupt, and
//! a list somebody opens interrupts nobody.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hoard_core::ipc::{MissingFolder, NoticeTopic};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::Kind;

/// Rows kept of each topic. By topic and not in all, or one afternoon of a game that
/// saves every few minutes would push out the folder that went missing.
const KEEP: usize = 100;

pub const FILE: &str = "notices.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    #[serde(default)]
    pub id: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// The game, as the notification called it.
    pub name: String,
    #[serde(default)]
    pub save_id: Option<String>,
    #[serde(default)]
    pub game_slug: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    pub kind: Kind,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    last_id: u64,
    /// Oldest first. Raw, so a row a newer Hoard wrote costs that row and not the
    /// file.
    #[serde(default)]
    rows: Vec<serde_json::Value>,
    /// Folders whose loss has been told, by save. Apart from the rows, which can be
    /// cleared: a cleared list must not tell them all again at the next start.
    #[serde(default)]
    told_gone: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Default)]
struct Inner {
    path: Option<PathBuf>,
    last_id: u64,
    rows: Vec<Row>,
    told_gone: BTreeMap<String, PathBuf>,
}

/// Only in memory until [`NoticeLog::open`] gives it a file.
#[derive(Debug, Default)]
pub struct NoticeLog(Mutex<Inner>);

impl NoticeLog {
    pub fn open(&self, path: PathBuf) {
        let stored: Stored = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                tracing::warn!(error = %err, path = %path.display(), "hoardd: the kept notices don't read; starting over");
                Stored::default()
            }),
            Err(_) => Stored::default(),
        };
        let mut inner = self.lock();
        inner.path = Some(path);
        inner.last_id = stored.last_id;
        inner.rows = stored
            .rows
            .into_iter()
            .filter_map(|row| serde_json::from_value(row).ok())
            .collect();
        inner.told_gone = stored.told_gone;
    }

    pub fn add(&self, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        let mut inner = self.lock();
        for mut row in rows {
            inner.last_id += 1;
            row.id = inner.last_id;
            inner.rows.push(row);
        }
        inner.trim();
        inner.save();
    }

    /// Newest first.
    pub fn rows(&self) -> Vec<Row> {
        self.lock().rows.iter().rev().cloned().collect()
    }

    pub fn row(&self, id: u64) -> Option<Row> {
        self.lock().rows.iter().find(|r| r.id == id).cloned()
    }

    pub fn clear(&self) {
        let mut inner = self.lock();
        inner.rows.clear();
        inner.save();
    }

    /// The folders of `saves` whose loss nobody has told yet, noted as told.
    pub fn newly_gone(&self, saves: &[MissingFolder]) -> Vec<MissingFolder> {
        let mut inner = self.lock();
        inner.told_gone.retain(|_, folder| !folder.exists());
        let fresh: Vec<MissingFolder> = saves
            .iter()
            .filter(|s| s.just_now || inner.told_gone.get(&s.save_id) != Some(&s.folder))
            .cloned()
            .collect();
        for save in &fresh {
            inner
                .told_gone
                .insert(save.save_id.clone(), save.folder.clone());
        }
        inner.save();
        fresh
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Inner {
    fn trim(&mut self) {
        let mut kept: HashMap<NoticeTopic, usize> = HashMap::new();
        let old: HashSet<u64> = self
            .rows
            .iter()
            .rev()
            .filter(|row| {
                let count = kept.entry(row.kind.topic()).or_default();
                *count += 1;
                *count > KEEP
            })
            .map(|row| row.id)
            .collect();
        self.rows.retain(|row| !old.contains(&row.id));
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Err(err) = self.write(path) {
            tracing::warn!(error = %format!("{err:#}"), "hoardd: couldn't keep the notices");
        }
    }

    fn write(&self, path: &Path) -> anyhow::Result<()> {
        let stored = Stored {
            last_id: self.last_id,
            rows: self
                .rows
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<_, _>>()?,
            told_gone: self.told_gone.clone(),
        };
        hoard_agent::atomic_write::write_atomic(path, &serde_json::to_vec(&stored)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: Kind) -> Row {
        Row {
            id: 0,
            at: OffsetDateTime::UNIX_EPOCH,
            name: "Factorio".into(),
            save_id: Some("s1".into()),
            game_slug: Some("factorio".into()),
            label: None,
            kind,
        }
    }

    fn saved(version: i64) -> Row {
        row(Kind::BackupSaved { version, bytes: 1 })
    }

    fn gone(save_id: &str, folder: &Path, just_now: bool) -> MissingFolder {
        MissingFolder {
            save_id: save_id.into(),
            game_slug: "factorio".into(),
            label: "main".into(),
            folder: folder.to_path_buf(),
            just_now,
        }
    }

    #[test]
    fn the_rows_survive_a_restart_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let log = NoticeLog::default();
        log.open(file.clone());
        log.add(vec![saved(1)]);
        log.add(vec![saved(2)]);

        let again = NoticeLog::default();
        again.open(file);
        assert_eq!(again.rows(), log.rows());
        assert_eq!(again.rows()[0].kind, saved(2).kind);
        again.add(vec![saved(3)]);
        let ids: Vec<u64> = again.rows().iter().map(|r| r.id).collect();
        assert_eq!(ids, [3, 2, 1], "an id is never given twice");
    }

    #[test]
    fn a_busy_topic_does_not_push_out_a_quiet_one() {
        let log = NoticeLog::default();
        log.add(vec![row(Kind::FolderMissing {
            path: "/saves".into(),
        })]);
        log.add((0..KEEP as i64 + 20).map(saved).collect());
        let rows = log.rows();
        assert_eq!(rows.len(), KEEP + 1);
        assert!(matches!(
            rows.last().unwrap().kind,
            Kind::FolderMissing { .. }
        ));
        assert_eq!(rows[0].kind, saved(KEEP as i64 + 19).kind);
    }

    #[test]
    fn a_row_from_a_newer_hoard_costs_only_itself() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let log = NoticeLog::default();
        log.open(file.clone());
        log.add(vec![saved(1), saved(2)]);
        let mut stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        stored["rows"][0]["kind"]["type"] = "something_new".into();
        std::fs::write(&file, stored.to_string()).unwrap();

        let again = NoticeLog::default();
        again.open(file.clone());
        assert_eq!(again.rows().len(), 1);

        std::fs::write(&file, b"{ half").unwrap();
        again.open(file);
        assert!(again.rows().is_empty());
    }

    /// The engine tells again what it finds gone every time it starts, and only what
    /// went while it watched is news the second time.
    #[test]
    fn a_missing_folder_is_told_once_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("saves");
        let file = dir.path().join(FILE);
        let log = NoticeLog::default();
        log.open(file.clone());
        assert_eq!(log.newly_gone(&[gone("s1", &folder, true)]).len(), 1);
        log.clear();

        let again = NoticeLog::default();
        again.open(file);
        assert!(again.newly_gone(&[gone("s1", &folder, false)]).is_empty());
        assert_eq!(again.newly_gone(&[gone("s1", &folder, true)]).len(), 1);

        // It came back, and went while Hoard was off.
        std::fs::create_dir(&folder).unwrap();
        assert!(again.newly_gone(&[]).is_empty());
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(again.newly_gone(&[gone("s1", &folder, false)]).len(), 1);
    }
}
