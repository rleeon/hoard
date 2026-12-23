//! What happened the last times a game was started through `hoard run`: when,
//! for how long, how it ended, and the last lines it wrote to stderr.
//!
//! A game that closes three seconds after starting says why on stderr (a DLL
//! Wine cannot find, Vulkan without a driver, an anti-cheat refusing Proton),
//! and Steam throws that away. `hoard run` sends it to a file per game instead
//! of a pipe: a launcher that starts the real game and quits would leave the
//! game writing into a closed pipe, and the first line would kill it. The file
//! is overwritten on each start and emptied if a chatty game grows it past
//! [`LOG_CAP`].

use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::config::CliConfig;

/// Beyond it the log starts again from empty; only its end is ever read.
pub const LOG_CAP: u64 = 4 * 1024 * 1024;
const KEEP_RUNS: usize = 200;
const TAIL_LINES: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    pub slug: String,
    /// Unix seconds.
    pub at: u64,
    pub secs: u64,
    /// `None` when it never started; then `error` says why.
    pub code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The user said no to Windows' administrator prompt: nothing is wrong with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub declined: bool,
    pub program: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tail: Vec<String>,
}

impl Launch {
    /// Why it never started, in the system's own words, without the program's path.
    pub fn reason(&self) -> Option<&str> {
        let error = self.error.as_deref()?;
        let bare = error
            .strip_prefix("could not start ")
            .and_then(|e| e.strip_prefix(self.program.as_str()))
            .and_then(|e| e.strip_prefix(": "));
        Some(bare.unwrap_or(error))
    }
}

fn file() -> Result<PathBuf> {
    Ok(CliConfig::state_dir()?.join("launches.jsonl"))
}

/// The stderr file of `slug`'s current or last run.
pub fn log_path(slug: &str) -> Result<PathBuf> {
    let safe: String = slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok(CliConfig::logs_dir()?
        .join("games")
        .join(format!("{safe}.log")))
}

pub fn record(launch: &Launch) {
    let write = || -> Result<()> {
        let path = file()?;
        let mut lines: Vec<String> = std::fs::read_to_string(&path)
            .map(|t| t.lines().map(str::to_string).collect())
            .unwrap_or_default();
        lines.push(serde_json::to_string(launch)?);
        let start = lines.len().saturating_sub(KEEP_RUNS);
        let mut text = lines[start..].join("\n");
        text.push('\n');
        crate::atomic_write::write_atomic(&path, text.as_bytes())?;
        Ok(())
    };
    if let Err(e) = write() {
        tracing::warn!(error = %format!("{e:#}"), "launch history: could not record a run");
    }
}

/// The last `limit` runs, newest first; of one game when `slug` is given.
pub fn recent(slug: Option<&str>, limit: usize) -> Vec<Launch> {
    let Ok(text) = file().and_then(|p| Ok(std::fs::read_to_string(p)?)) else {
        return Vec::new();
    };
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Launch>(l).ok())
        .filter(|l| slug.is_none_or(|s| l.slug == s))
        .take(limit)
        .collect()
}

/// The last lines of a log, without reading a big one whole.
pub fn tail_of(path: &std::path::Path) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut lines: Vec<String> = BufReader::new(f)
        .lines()
        .map_while(|l| l.ok())
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take(400).collect())
        .collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    lines.drain(..start);
    lines
}

/// A fresh log for a run of `slug`, opened to append so emptying it while the
/// game writes does not leave a hole of zeros.
pub fn open_log(slug: &str) -> Result<(PathBuf, std::fs::File)> {
    let path = log_path(slug)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut fresh = std::fs::File::create(&path)?;
    let _ = fresh.flush();
    let file = std::fs::OpenOptions::new().append(true).open(&path)?;
    Ok((path, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_start_says_why_without_the_path() {
        let line = r#"{"slug":"larp","at":1797184710,"secs":0,"code":null,"error":"could not start C:\\G\\A.exe: needs permission (os error 740)","program":"C:\\G\\A.exe"}"#;
        let run: Launch = serde_json::from_str(line).unwrap();
        assert_eq!(run.reason(), Some("needs permission (os error 740)"));
        assert!(!run.declined, "a line from before the field");
        assert!(!serde_json::to_string(&run).unwrap().contains("declined"));
    }

    #[test]
    fn tail_keeps_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("x.log");
        let body: String = (0..100).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&log, body).unwrap();
        let tail = tail_of(&log);
        assert_eq!(tail.len(), TAIL_LINES);
        assert_eq!(tail.last().unwrap(), "line 99");
        assert!(tail_of(&dir.path().join("none")).is_empty());
    }
}
