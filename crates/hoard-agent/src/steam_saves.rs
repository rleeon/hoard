//! Games that Steam Cloud syncs too: whether Hoard copies them as well or
//! leaves them to Steam.
//!
//! Each game follows the preference (`Prefs::steam_games`) until it is given a
//! choice of its own (`CliState::steam_choices`). Leaving a game to Steam is a
//! pause on its folders, marked `left_to_steam` so that taking the choice back
//! lifts those pauses and never one the user put there.
//!
//! The preference alone leaves out only what Steam has really copied
//! ([`crate::catalog::SteamHere::copied`]): the catalogue also says yes to a game
//! whose Steam Cloud is off, and that game would end up with no copy anywhere.
//! With any doubt, Hoard copies.

use crate::catalog::{steam_autocloud_folders, steam_cloud_slugs, SteamHere};
use crate::prefs::Prefs;
use crate::state::{CliState, SaveState};
use anyhow::Result;
use hoard_core::ipc::SteamSaves;
use hoard_core::kernel::slots;
use std::collections::{BTreeSet, HashSet};

/// Gives a game its own choice, or with `None` back to the preference. The
/// service still has to be told (`Request::Reload`).
///
/// Blocking, like [`settle_on_disk`].
pub fn choose(slug: &str, choice: Option<SteamSaves>) -> Result<()> {
    // What 2.0 left behind goes first, or it would be read as this choice.
    settle_on_disk()?;
    let (mut state, path) = CliState::load_default()?;
    write_choice(&mut state, slug, choice);
    state.save(&path)?;
    settle_on_disk()?;
    Ok(())
}

fn write_choice(state: &mut CliState, slug: &str, choice: Option<SteamSaves>) {
    match choice {
        Some(choice) => state.steam_choices.insert(slug.to_string(), choice),
        None => state.steam_choices.remove(slug),
    };
    for save in state.saves.values_mut().filter(|s| s.game_slug == slug) {
        if choice == Some(SteamSaves::Steam) {
            leave(save);
        } else {
            lift(save);
        }
    }
}

/// The user pressed pause or resume on a folder left to Steam. A pause makes it
/// theirs. Resumed, from here on Hoard copies the game, or the next pass would
/// pause it again; its other folders stay paused, now as if by hand.
pub(crate) fn pressed_by_hand(state: &mut CliState, save_id: &str, paused: bool) {
    let Some(save) = state.saves.get_mut(save_id).filter(|s| s.left_to_steam) else {
        return;
    };
    save.left_to_steam = false;
    if paused {
        return;
    }
    let slug = save.game_slug.clone();
    for save in state.saves.values_mut().filter(|s| s.game_slug == slug) {
        save.left_to_steam = false;
    }
    state.steam_choices.insert(slug, SteamSaves::Both);
}

/// Linking a cloud save to a folder asks Hoard to sync it here, whatever the
/// preference or an older choice says. A game Hoard would copy anyway is left
/// without a choice, so it keeps following the preference.
pub fn linked_by_hand(slug: &str) -> Result<()> {
    let _writing = CliState::writing();
    let (mut state, path) = CliState::load_default()?;
    if link(&mut state, slug, preference()) {
        state.save(&path)?;
    }
    Ok(())
}

fn link(state: &mut CliState, slug: &str, preference: SteamSaves) -> bool {
    let now = state.steam_choices.get(slug).copied().unwrap_or(preference);
    if now == SteamSaves::Both {
        return false;
    }
    write_choice(state, slug, Some(SteamSaves::Both));
    true
}

/// Brings every pause in line with the choices, the preference and what Steam
/// copies now. True when the watch list changed.
///
/// Blocking: with something to decide it may sweep the disks for Steam. With the
/// preference at its default there is nothing to ask Steam.
pub fn settle_on_disk() -> Result<bool> {
    let preference = preference();
    let (state, _) = CliState::load_default()?;
    let first_look = !state.steam_choices_read;
    let whole_pauses = if first_look {
        all_paused(&state)
    } else {
        Vec::new()
    };
    let from_2_0 = if whole_pauses.is_empty() {
        Vec::new()
    } else {
        steam_cloud_slugs(&whole_pauses)
    };
    let copied: HashSet<String> = if preference == SteamSaves::Steam {
        let steam = SteamHere::now();
        undecided(&state)
            .into_iter()
            .filter(|slug| steam.copied(slug))
            .collect()
    } else {
        HashSet::new()
    };

    // Read again: asking Steam can take seconds, and the engine writes its
    // cursors in this file meanwhile.
    let _writing = CliState::writing();
    let (mut state, path) = CliState::load_default()?;
    adopt_from_2_0(&mut state, from_2_0);
    let changed = settle(&mut state, preference, &copied);
    if changed || first_look {
        state.steam_choices_read = true;
        state.save(&path)?;
    }
    if changed {
        tracing::info!(
            left_to_steam = state.saves.values().filter(|s| s.left_to_steam).count(),
            "steam saves: games left to Steam changed"
        );
    }
    Ok(changed)
}

/// "Steam only" in 2.0 was the pause of every folder and nothing else.
fn adopt_from_2_0(state: &mut CliState, slugs: Vec<String>) {
    for slug in slugs {
        for save in state.saves.values_mut().filter(|s| s.game_slug == slug) {
            save.left_to_steam = save.paused;
        }
        state.steam_choices.insert(slug, SteamSaves::Steam);
    }
}

/// `copied`: the undecided games Steam has copied.
fn settle(state: &mut CliState, preference: SteamSaves, copied: &HashSet<String>) -> bool {
    let mut changed = false;
    let choices = &state.steam_choices;
    for save in state.saves.values_mut() {
        let first = slots::slot_of(&save.label).is_none_or(|n| n <= slots::SAVES);
        let steams = match choices.get(&save.game_slug) {
            Some(SteamSaves::Both) => false,
            // Every folder it had was left when this was chosen. One added since
            // was added for Hoard to copy.
            Some(SteamSaves::Steam) => save.left_to_steam || first,
            // A second folder is one the user added, mods or settings: Steam's
            // record is about the game and says nothing of that one.
            None => {
                preference == SteamSaves::Steam
                    && copied.contains(&save.game_slug)
                    && (first
                        || !steam_autocloud_folders(std::slice::from_ref(&save.local_path))
                            .is_empty())
            }
        };
        changed |= if steams { leave(save) } else { lift(save) };
    }
    changed
}

/// A folder the user paused stays the user's.
fn leave(save: &mut SaveState) -> bool {
    if save.paused {
        return false;
    }
    save.paused = true;
    save.left_to_steam = true;
    true
}

fn lift(save: &mut SaveState) -> bool {
    if !save.left_to_steam {
        return false;
    }
    save.paused = false;
    save.left_to_steam = false;
    true
}

fn preference() -> SteamSaves {
    Prefs::load_default()
        .map(|(p, _)| p.steam_games)
        .unwrap_or_default()
}

fn undecided(state: &CliState) -> BTreeSet<String> {
    state
        .saves
        .values()
        .map(|s| &s.game_slug)
        .filter(|slug| !state.steam_choices.contains_key(*slug))
        .cloned()
        .collect()
}

fn all_paused(state: &CliState) -> Vec<String> {
    undecided(state)
        .into_iter()
        .filter(|slug| {
            state
                .saves
                .values()
                .filter(|s| &s.game_slug == slug)
                .all(|s| s.paused)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn save(slug: &str, label: &str, path: &Path) -> SaveState {
        SaveState {
            local_path: path.to_path_buf(),
            game_slug: slug.to_string(),
            label: label.to_string(),
            last_backup_at: None,
            last_version_num: None,
            paused: false,
            left_to_steam: false,
            preset: None,
            set_hash: None,
            processes: Vec::new(),
            shared_processes: false,
            allow_device_local: None,
            backup_on_close: None,
        }
    }

    fn state(rows: &[(&str, &str, &str)]) -> CliState {
        let mut state = CliState::default();
        for (id, slug, label) in rows {
            let row = save(slug, label, Path::new("/nowhere"));
            state.saves.insert(id.to_string(), row);
        }
        state
    }

    fn copied(slugs: &[&str]) -> HashSet<String> {
        slugs.iter().map(|s| s.to_string()).collect()
    }

    fn paused(state: &CliState) -> Vec<&str> {
        let mut ids: Vec<&str> = state
            .saves
            .iter()
            .filter(|(_, s)| s.paused)
            .map(|(id, _)| id.as_str())
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn the_preference_leaves_only_what_steam_copied() {
        let mut st = state(&[("a", "hades", "1"), ("b", "factorio", "1")]);
        assert!(!settle(&mut st, SteamSaves::Both, &copied(&["hades"])));
        assert!(settle(&mut st, SteamSaves::Steam, &copied(&["hades"])));
        assert_eq!(paused(&st), ["a"]);
        assert!(!settle(&mut st, SteamSaves::Steam, &copied(&["hades"])));

        // Steam Cloud switched off later: Hoard copies it again.
        assert!(settle(&mut st, SteamSaves::Steam, &copied(&[])));
        assert!(paused(&st).is_empty());
    }

    #[test]
    fn a_games_own_choice_wins_over_the_preference() {
        let mut st = state(&[("a", "hades", "1"), ("b", "factorio", "1")]);
        write_choice(&mut st, "hades", Some(SteamSaves::Both));
        write_choice(&mut st, "factorio", Some(SteamSaves::Steam));
        settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
        assert_eq!(paused(&st), ["b"]);
        settle(&mut st, SteamSaves::Both, &copied(&[]));
        assert_eq!(paused(&st), ["b"]);

        write_choice(&mut st, "factorio", None);
        assert!(paused(&st).is_empty());
        assert!(st.steam_choices.contains_key("hades"));
        assert!(!st.steam_choices.contains_key("factorio"));
    }

    #[test]
    fn a_pause_by_hand_is_never_lifted() {
        let mut st = state(&[("a", "hades", "1")]);
        st.saves.get_mut("a").unwrap().paused = true;
        for choice in [Some(SteamSaves::Steam), Some(SteamSaves::Both), None] {
            write_choice(&mut st, "hades", choice);
            settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
            settle(&mut st, SteamSaves::Both, &copied(&[]));
            assert_eq!(paused(&st), ["a"], "{choice:?}");
        }
    }

    #[test]
    fn resuming_a_folder_keeps_the_game_from_steam() {
        let mut st = state(&[("a", "hades", "1")]);
        settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
        pressed_by_hand(&mut st, "a", false);
        st.saves.get_mut("a").unwrap().paused = false;
        assert!(!settle(&mut st, SteamSaves::Steam, &copied(&["hades"])));
        assert!(paused(&st).is_empty());
    }

    #[test]
    fn a_pause_pressed_on_a_folder_left_to_steam_becomes_the_users() {
        let mut st = state(&[("a", "hades", "1")]);
        settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
        pressed_by_hand(&mut st, "a", true);
        assert!(st.steam_choices.is_empty());
        settle(&mut st, SteamSaves::Both, &copied(&[]));
        assert_eq!(paused(&st), ["a"]);
    }

    #[test]
    fn a_game_linked_by_hand_is_hoards_too() {
        let mut st = state(&[("a", "hades", "1")]);
        assert!(!link(&mut st, "hades", SteamSaves::Both));
        assert!(st.steam_choices.is_empty(), "it goes on following it");
        assert!(link(&mut st, "hades", SteamSaves::Steam));
        assert!(!settle(&mut st, SteamSaves::Steam, &copied(&["hades"])));

        write_choice(&mut st, "hades", Some(SteamSaves::Steam));
        assert!(link(&mut st, "hades", SteamSaves::Both), "an older choice");
        assert!(paused(&st).is_empty());
    }

    /// Steam's record is the game's, so a second folder needs Steam's own mark.
    #[test]
    fn a_folder_the_user_added_is_still_copied() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = state(&[("a", "hades", "1"), ("b", "hades", "2 · Mods")]);
        st.saves.get_mut("b").unwrap().local_path = dir.path().to_path_buf();
        settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
        assert_eq!(paused(&st), ["a"]);

        std::fs::write(dir.path().join("steam_autocloud.vdf"), "").unwrap();
        settle(&mut st, SteamSaves::Steam, &copied(&["hades"]));
        assert_eq!(paused(&st), ["a", "b"]);
    }

    /// Chosen for the game, it takes every folder there was; one added after that
    /// was added to be copied.
    #[test]
    fn a_folder_added_after_choosing_steam_is_copied() {
        let mut st = state(&[("a", "hades", "1"), ("b", "hades", "2")]);
        write_choice(&mut st, "hades", Some(SteamSaves::Steam));
        let late = save("hades", "3", Path::new("/nowhere"));
        st.saves.insert("c".into(), late);
        settle(&mut st, SteamSaves::Both, &copied(&[]));
        assert_eq!(paused(&st), ["a", "b"]);
    }

    #[test]
    fn steam_only_from_2_0_becomes_a_choice_that_can_be_undone() {
        let mut st = state(&[("a", "hades", "1")]);
        st.saves.get_mut("a").unwrap().paused = true;
        assert_eq!(all_paused(&st), ["hades"]);
        adopt_from_2_0(&mut st, vec!["hades".into()]);
        settle(&mut st, SteamSaves::Both, &copied(&[]));
        assert_eq!(paused(&st), ["a"]);
        assert_eq!(st.steam_choices["hades"], SteamSaves::Steam);
        write_choice(&mut st, "hades", None);
        assert!(paused(&st).is_empty());
    }
}
