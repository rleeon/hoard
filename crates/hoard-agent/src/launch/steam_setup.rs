//! Hoard in front of a game in Steam, and its Proton build: the one place the
//! service, the app and the CLI change them from.
//!
//! Steam writes its settings over on exit, so a change has to find it closed.
//! One asked for with Steam open can wait ([`WhenOpen::Wait`]): it is kept in
//! `steam-waiting.json` and the service makes it once Steam closes. Before that
//! the switch sprang back with the reason out of sight, at the top of the page,
//! and read as a switch that never turned on (Dec 2026).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{steam, GameLaunch, SteamSide};
use crate::config::CliConfig;
use crate::manifest::Os;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    /// Hoard in front of the game, or out of it.
    pub runner: Option<bool>,
    /// A Proton build by Steam's name; empty for Steam's default.
    pub proton: Option<String>,
}

/// What to do with a change while Steam is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhenOpen {
    /// Fail with [`steam::STEAM_RUNNING`].
    Refuse,
    /// Close it first, and the games in it with it.
    Close,
    /// Keep the change for when it closes.
    Wait,
}

impl WhenOpen {
    pub fn from_flags(close: bool, wait: bool) -> Self {
        match (close, wait) {
            (true, _) => Self::Close,
            (false, true) => Self::Wait,
            (false, false) => Self::Refuse,
        }
    }
}

/// One change at a time: both files are read, changed and written whole, and the
/// service sees Steam close at the same moment as whoever closed it.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn change(slug: &str, asked: &Change, when: WhenOpen) -> Result<()> {
    if when == WhenOpen::Close && steam::running() {
        steam::shutdown(&crate::steam::detect_steam_libraries(Os::current()))?;
    }
    let _turn = turn();
    let info = super::info(slug)?;
    if when == WhenOpen::Wait && steam::running() {
        let left = still_to_do(&info, asked)?;
        return keep(|all| merge(all, slug, asked, left));
    }
    let left = make(&info, asked)?;
    keep(|all| merge(all, slug, asked, left))?;
    if when == WhenOpen::Close {
        // Whoever closed Steam opens it again right after: the others' chance too.
        make_waiting();
    }
    Ok(())
}

/// Makes `asked` and says what is left to do. All of it when Steam opened
/// meanwhile: it may have read its settings before the write, and would then put
/// the old ones back on its way out, so the change is made again after that.
fn make(info: &GameLaunch, asked: &Change) -> Result<Change> {
    if let Some(on) = asked.runner {
        super::set_steam_runner(info, on)?;
    }
    if let Some(tool) = &asked.proton {
        super::set_proton(info, (!tool.is_empty()).then_some(tool.as_str()))?;
    }
    Ok(if steam::running() {
        asked.clone()
    } else {
        Change::default()
    })
}

/// The part of `asked` Steam does not have yet. Compares the line Steam would end
/// up with and not on or off: a game already behind a Hoard that is gone still
/// has to be put right.
fn still_to_do(info: &GameLaunch, asked: &Change) -> Result<Change> {
    let side = side(info)?;
    let runner = match asked.runner {
        Some(on) => {
            (super::steam_runner_line(info, side, on)? != side.launch_options).then_some(on)
        }
        None => None,
    };
    let now = side.compat_tool.as_deref().unwrap_or_default();
    Ok(Change {
        runner,
        proton: asked.proton.clone().filter(|tool| tool != now),
    })
}

fn side(info: &GameLaunch) -> Result<&SteamSide> {
    info.steam.as_ref().context("Steam does not open this game")
}

/// What `asked` names is settled by it, `left` being what still waits; the rest
/// of the game's entry stays as it was.
fn merge(all: &mut BTreeMap<String, Change>, slug: &str, asked: &Change, left: Change) {
    let entry = all.entry(slug.to_string()).or_default();
    if asked.runner.is_some() {
        entry.runner = left.runner;
    }
    if asked.proton.is_some() {
        entry.proton = left.proton;
    }
    if *entry == Change::default() {
        all.remove(slug);
    }
}

// ---- what waits for Steam to close

fn file() -> Result<PathBuf> {
    Ok(CliConfig::state_dir()?.join("steam-waiting.json"))
}

fn load(file: &Path) -> BTreeMap<String, Change> {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(file: &Path, all: &BTreeMap<String, Change>) -> Result<()> {
    if all.is_empty() {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("removing {}", file.display()))
            }
            _ => Ok(()),
        };
    }
    crate::atomic_write::write_atomic(file, &serde_json::to_vec_pretty(all)?)
}

/// Call it holding the [`turn`].
fn keep(edit: impl FnOnce(&mut BTreeMap<String, Change>)) -> Result<()> {
    let file = file()?;
    let mut all = load(&file);
    let before = all.clone();
    edit(&mut all);
    if all == before {
        return Ok(());
    }
    save(&file, &all)
}

pub fn waiting_for(slug: &str) -> Option<Change> {
    load(&file().ok()?).remove(slug)
}

pub fn any_waiting() -> bool {
    file().is_ok_and(|f| !load(&f).is_empty())
}

/// Makes what waits, with Steam closed; how many could not be made and stay.
pub fn apply_waiting() -> usize {
    let _turn = turn();
    make_waiting()
}

fn make_waiting() -> usize {
    let Ok(file) = file() else {
        return 0;
    };
    let mut failed = 0;
    for (slug, asked) in load(&file) {
        // Opened again meanwhile: what is left waits for the next time.
        if steam::running() {
            break;
        }
        let made = super::info(&slug).and_then(|info| {
            // A program picked for it since, or gone from Steam: nothing to change.
            if info.steam.is_none() {
                return Ok(Change::default());
            }
            make(&info, &asked)
        });
        match made {
            Ok(left) => {
                tracing::info!(game = %slug, change = ?asked, ?left, "steam: closed, the change that waited was made");
                if let Err(e) = keep(|all| merge(all, &slug, &asked, left)) {
                    tracing::warn!(game = %slug, error = %format!("{e:#}"), "steam: could not clear a change that waited");
                    failed += 1;
                }
            }
            Err(e) => {
                tracing::warn!(game = %slug, error = %format!("{e:#}"), "steam: a change that waited could not be made");
                failed += 1;
            }
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner(on: bool) -> Change {
        Change {
            runner: Some(on),
            proton: None,
        }
    }

    #[test]
    fn a_change_waits_until_it_is_undone_or_made() {
        let mut all = BTreeMap::new();
        merge(&mut all, "repo", &runner(true), runner(true));
        assert_eq!(all["repo"], runner(true));
        // Switched off again before Steam closed: Steam already has it off.
        merge(&mut all, "repo", &runner(false), Change::default());
        assert!(all.is_empty());
    }

    #[test]
    fn one_half_of_a_change_leaves_the_other_waiting() {
        let mut all = BTreeMap::new();
        let proton = Change {
            runner: None,
            proton: Some("proton_9".into()),
        };
        merge(&mut all, "repo", &runner(true), runner(true));
        merge(&mut all, "repo", &proton, proton.clone());
        assert_eq!(all["repo"].runner, Some(true));
        merge(&mut all, "repo", &runner(true), Change::default());
        assert_eq!(all["repo"], proton);
    }

    #[test]
    fn nothing_waiting_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("steam-waiting.json");
        save(&file, &BTreeMap::new()).unwrap();
        let all = BTreeMap::from([("repo".to_string(), runner(true))]);
        save(&file, &all).unwrap();
        assert_eq!(load(&file), all);
        save(&file, &BTreeMap::new()).unwrap();
        assert!(!file.exists());
    }
}
