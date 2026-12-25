//! Where this machine keeps each save, for the account's other machines, and where
//! they keep theirs.
//!
//! The service sends the whole list once after it starts and then only what
//! changes, so a session with a thousand games does not resend them on every copy.
//! A server without `/v1/device-saves` is never asked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use hoard_core::wire::SAVE_PLACES_MAX;
use tokio::time::{interval_at, Instant, MissedTickBehavior};

use crate::api::{ApiClient, SavePlace, SavePlaceOut, SavePlacesIn, SavePlacesQuery};
use crate::state::CliState;

/// How often the state is looked at. A read of its date when nothing changed.
const LOOK_SECS: u64 = 60;

/// The first look, past the session's own start, which is what links a new
/// machine to the account.
const FIRST_LOOK_SECS: u64 = 10;

/// The whole list again after this long, in case the server lost something.
const WHOLE_LIST_SECS: u64 = 24 * 60 * 60;

/// The other machines that keep `save`. Empty when the server cannot say.
pub async fn kept_elsewhere(api: &ApiClient, save: &SavePlacesQuery) -> Result<Vec<SavePlaceOut>> {
    if !api.has_save_places().await {
        return Ok(Vec::new());
    }
    api.other_save_places(save).await
}

/// Keeps the server told while the engine runs. The state file is fixed at the
/// start: another account's saves must not reach this one's server.
pub async fn keep_reported(api: ApiClient) {
    let device = CliState::device_path();
    let context = CliState::context_path_for(&crate::state::current_context_id());
    let (Ok(device), Ok(context)) = (device, context) else {
        return;
    };
    let mut told = Told::default();
    let mut read_at: Option<SystemTime> = None;
    let mut tick = interval_at(
        Instant::now() + Duration::from_secs(FIRST_LOOK_SECS),
        Duration::from_secs(LOOK_SECS),
    );
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let changed_at = std::fs::metadata(&context).and_then(|m| m.modified()).ok();
        if told.is_fresh() && changed_at == read_at {
            continue;
        }
        if !api.has_save_places().await {
            continue;
        }
        let Some(now) = saves_here(&device, &context) else {
            continue;
        };
        match told.tell(&api, now).await {
            Ok(()) => read_at = changed_at,
            Err(e) => tracing::debug!(error = %format!("{e:#}"), "places: not told, trying later"),
        }
    }
}

fn saves_here(device: &Path, context: &Path) -> Option<Vec<SavePlace>> {
    let state = CliState::load_split(device, context).ok()?;
    let home = home();
    Some(
        state
            .saves
            .into_iter()
            .map(|(save_id, s)| SavePlace {
                save_id,
                game_slug: s.game_slug,
                label: s.label,
                path: shown_path(&s.local_path, home.as_ref()),
                version_num: s.last_version_num,
            })
            .collect(),
    )
}

/// Proton's user inside every prefix. The same everywhere, so it names nobody.
const PROTON_USER: &str = "/drive_c/users/steamuser";

fn home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

/// A folder of this machine as its own user reads it, with the home as `~`.
pub fn short_path(path: &Path) -> String {
    under_home(path, home().as_ref())
}

fn under_home(path: &Path, home: Option<&PathBuf>) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let shown = match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~{sep}{}", rest.display()),
        None => path.display().to_string(),
    };
    if cfg!(windows) {
        shown.replace('/', "\\")
    } else {
        shown
    }
}

/// The folder as another machine shows it, without the OS user's name. A Wine
/// prefix under the home carries that name a second time.
fn shown_path(path: &Path, home: Option<&PathBuf>) -> String {
    under_home(path, home)
        .split(PROTON_USER)
        .map(crate::logship::redact)
        .collect::<Vec<_>>()
        .join(PROTON_USER)
}

/// What the server already knows from this machine.
#[derive(Default)]
struct Told {
    saves: Option<HashMap<String, SavePlace>>,
    whole_at: Option<Instant>,
}

impl Told {
    fn is_fresh(&self) -> bool {
        self.saves.is_some()
            && self
                .whole_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(WHOLE_LIST_SECS))
    }

    async fn tell(&mut self, api: &ApiClient, now: Vec<SavePlace>) -> Result<()> {
        let before = if self.is_fresh() {
            self.saves.as_ref()
        } else {
            None
        };
        let whole = before.is_none();
        for body in reports(before, &now) {
            api.report_save_places(&body).await?;
        }
        if whole {
            self.whole_at = Some(Instant::now());
        }
        self.saves = Some(now.into_iter().map(|p| (p.save_id.clone(), p)).collect());
        Ok(())
    }
}

/// The requests that take the server from `before` to `now`; `None` is a server
/// that knows nothing yet, and gets the whole list.
fn reports(before: Option<&HashMap<String, SavePlace>>, now: &[SavePlace]) -> Vec<SavePlacesIn> {
    let changed: Vec<&SavePlace> = now
        .iter()
        .filter(|p| before.and_then(|b| b.get(&p.save_id)) != Some(p))
        .collect();
    let gone: Vec<&String> = before
        .into_iter()
        .flat_map(|b| b.keys())
        .filter(|id| !now.iter().any(|p| p.save_id == **id))
        .collect();

    let mut out: Vec<SavePlacesIn> = Vec::new();
    if before.is_none() {
        out.push(SavePlacesIn {
            reset: true,
            ..Default::default()
        });
    }
    for (i, part) in changed.chunks(SAVE_PLACES_MAX).enumerate() {
        let saves = part.iter().map(|p| (*p).clone()).collect();
        match out.first_mut().filter(|_| i == 0) {
            Some(first) => first.saves = saves,
            None => out.push(SavePlacesIn {
                saves,
                ..Default::default()
            }),
        }
    }
    for part in gone.chunks(SAVE_PLACES_MAX) {
        out.push(SavePlacesIn {
            gone: part.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, version: i64) -> SavePlace {
        SavePlace {
            save_id: id.into(),
            game_slug: id.into(),
            label: "main".into(),
            path: format!("~/{id}"),
            version_num: Some(version),
        }
    }

    fn known(places: &[SavePlace]) -> HashMap<String, SavePlace> {
        places
            .iter()
            .map(|p| (p.save_id.clone(), p.clone()))
            .collect()
    }

    #[test]
    fn the_first_report_is_the_whole_list_and_the_next_ones_what_changed() {
        let now = [place("a", 1), place("b", 1)];
        let first = reports(None, &now);
        assert_eq!(first.len(), 1);
        assert!(first[0].reset);
        assert_eq!(first[0].saves, now);

        assert!(reports(Some(&known(&now)), &now).is_empty());

        let later = reports(Some(&known(&now)), &[place("a", 2)]);
        assert_eq!(later[0].saves, [place("a", 2)]);
        assert_eq!(later[1].gone, ["b"]);
        assert!(later.iter().all(|r| !r.reset));
    }

    /// Tracking nothing still has to clear what the server had.
    #[test]
    fn a_machine_with_no_saves_says_so() {
        let first = reports(None, &[]);
        assert_eq!(first.len(), 1);
        assert!(first[0].reset && first[0].saves.is_empty());
    }

    #[test]
    fn a_long_list_goes_in_parts_and_only_the_first_clears() {
        let now: Vec<_> = (0..SAVE_PLACES_MAX * 2 + 1)
            .map(|i| place(&i.to_string(), 1))
            .collect();
        let all = reports(None, &now);
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().filter(|r| r.reset).count(), 1);
        assert!(all[0].reset);
        assert_eq!(all.iter().map(|r| r.saves.len()).sum::<usize>(), now.len());
        assert!(all.iter().all(|r| r.saves.len() <= SAVE_PLACES_MAX));
    }

    #[test]
    fn the_name_of_the_os_user_never_leaves() {
        let sep = std::path::MAIN_SEPARATOR;
        let home = PathBuf::from("/data/ana");
        let shown = |p: &str| shown_path(Path::new(p), Some(&home));
        let native = |p: &str| p.replace('/', &sep.to_string());
        assert_eq!(shown("/data/ana/Saves/X"), native("~/Saves/X"));
        assert_eq!(shown("/data/ana"), "~");
        assert_eq!(shown("/mnt/sd/Saves"), native("/mnt/sd/Saves"));
        assert_eq!(
            shown("/data/ana/.wine/drive_c/users/ana/AppData"),
            native("~/.wine/drive_c/users/<user>/AppData")
        );
        assert!(!shown("/home/ana/Saves").contains("ana"));
        assert!(!shown(r"C:\Users\ana\Saved Games").contains("ana"));
    }

    #[cfg(not(windows))]
    #[test]
    fn protons_own_user_stays_so_the_path_can_be_used() {
        let home = PathBuf::from("/home/ana");
        let path = "/home/ana/.steam/pfx/drive_c/users/steamuser/AppData/X";
        assert_eq!(
            shown_path(Path::new(path), Some(&home)),
            "~/.steam/pfx/drive_c/users/steamuser/AppData/X"
        );
    }
}
