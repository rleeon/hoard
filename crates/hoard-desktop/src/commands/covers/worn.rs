//! The covers and backgrounds picked on the account's other machines, put on this one's
//! games.
//!
//! The service has the list (`hoard_agent::looks`) and says when it changes; the
//! pictures are this window's. Beside each one that came from a link goes the link, in
//! a file of the same name: a picture with none is a file of the user's, which nothing
//! from the list takes away unless something newer was picked elsewhere.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use hoard_core::ipc::{GameLookState, LookPick, Payload, Request};
use hoard_core::wire::LookField;
use tauri::{AppHandle, Emitter, Manager};

use super::{drop_custom, fresh_custom_slot, largest_picture, own_dir, play, CoverKey, Own};

/// Waits before trying again the pictures a store did not give.
const TRIES: [u64; 5] = [0, 15, 60, 300, 1800];

impl Own {
    fn field(self) -> LookField {
        match self {
            Own::Cover => LookField::Cover,
            Own::Background => LookField::Background,
        }
    }
}

/// The picture of `key` changed on this machine without the window having asked.
#[derive(Clone, serde::Serialize)]
struct Changed {
    key: String,
    background: bool,
}

/// Has every frame that draws the game load it again.
pub(super) fn announce(app: &AppHandle, cover: &CoverKey, own: Own) {
    let changed = Changed {
        key: cover.raw(),
        background: matches!(own, Own::Background),
    };
    let _ = app.emit("art://changed", changed);
}

/// Tells the service what was picked for a game. An older one does not know the
/// request, and the pick stays on this machine.
pub(super) async fn tell(app: &AppHandle, cover: &CoverKey, own: Own, pick: LookPick) {
    let CoverKey::Slug(slug) = cover else {
        return;
    };
    let request = Request::PickGameLook {
        slug: slug.clone(),
        field: own.field(),
        pick,
    };
    let state = app.state::<crate::state::AppState>();
    state.daemon.tell("keep what a game wears", request).await;
}

fn link_file(dir: &Path, stem: &str, own: Own) -> PathBuf {
    dir.join(format!("{stem}{}.link", own.suffix()))
}

pub(super) fn note_link(dir: &Path, stem: &str, own: Own, link: Option<&str>) {
    let file = link_file(dir, stem, own);
    let _ = match link {
        Some(link) => std::fs::write(file, link),
        None => std::fs::remove_file(file),
    };
}

/// What to do with one game's picture, by the list and the link it has here.
#[derive(Debug, PartialEq)]
enum Todo {
    Nothing,
    Wear(String),
    /// It was given up on another machine.
    TakeOff,
}

fn todo(look: &GameLookState, worn: Option<&str>) -> Todo {
    match (&look.look.value, worn) {
        _ if look.file => Todo::Nothing,
        (Some(link), worn) if worn != Some(link) => Todo::Wear(link.clone()),
        (None, Some(_)) => Todo::TakeOff,
        _ => Todo::Nothing,
    }
}

/// Puts on every game what was picked for it elsewhere. A newer call takes over from
/// one still waiting for a store.
pub(crate) async fn wear_looks(app: AppHandle) {
    static TURN: AtomicU64 = AtomicU64::new(0);
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    for wait in TRIES {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        let _one = ONE.lock().await;
        if TURN.load(Ordering::Relaxed) != turn || wear_all(&app).await {
            return;
        }
    }
}

/// The account's list, and from it which games are a phone's ([`play::learn`]). `None`
/// from a service that has none or is not there.
pub(super) async fn looks(app: &AppHandle) -> Option<Vec<GameLookState>> {
    let state = app.state::<crate::state::AppState>();
    let Ok(Payload::GameLooks { looks }) = state.daemon.request(Request::GameLooks).await else {
        return None;
    };
    let apps = looks.iter().filter(|l| l.look.field == LookField::App);
    let apps = apps.filter_map(|l| Some((l.look.game_slug.clone(), l.look.value.clone()?)));
    play::learn(apps.collect());
    Some(looks)
}

/// True when nothing is left to do.
async fn wear_all(app: &AppHandle) -> bool {
    let Some(looks) = looks(app).await else {
        return true;
    };
    let Ok(dir) = own_dir(app).await else {
        return true;
    };
    let mut done = true;
    for look in looks {
        let own = match look.look.field {
            LookField::Cover => Own::Cover,
            LookField::Background => Own::Background,
            LookField::Name | LookField::App => continue,
        };
        let cover = CoverKey::Slug(look.look.game_slug.clone());
        let stem = cover.stem();
        let worn = tokio::fs::read_to_string(link_file(&dir, &stem, own)).await;
        match todo(&look, worn.ok().as_deref()) {
            Todo::Nothing => continue,
            Todo::Wear(link) => match largest_picture(&link).await {
                Ok((bytes, ext)) => {
                    let Ok(to) = fresh_custom_slot(app, &cover, own, ext).await else {
                        return true;
                    };
                    if let Err(e) = tokio::fs::write(&to, &bytes).await {
                        tracing::warn!(error = %e, stem, "covers: couldn't keep a picture");
                        return true;
                    }
                    note_link(&dir, &stem, own, Some(&link));
                }
                Err(e) => {
                    tracing::debug!(error = %e, stem, "covers: a picture picked elsewhere is still to come");
                    done = false;
                    continue;
                }
            },
            Todo::TakeOff => drop_custom(app, &dir, &cover, own).await,
        }
        announce(app, &cover, own);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use hoard_core::wire::GameLook;

    fn look(value: Option<&str>, file: bool) -> GameLookState {
        GameLookState {
            look: GameLook {
                game_slug: "larp".into(),
                field: LookField::Cover,
                value: value.map(Into::into),
            },
            file,
        }
    }

    #[test]
    fn a_picture_is_fetched_once_and_a_file_of_ones_own_left_alone() {
        let link = "https://a/a.jpg";
        assert_eq!(
            todo(&look(Some(link), false), None),
            Todo::Wear(link.into())
        );
        assert_eq!(todo(&look(Some(link), false), Some(link)), Todo::Nothing);
        let other = Some("https://a/b.jpg");
        assert_eq!(
            todo(&look(Some(link), false), other),
            Todo::Wear(link.into())
        );
        assert_eq!(todo(&look(Some(link), true), None), Todo::Nothing);
        assert_eq!(todo(&look(None, false), Some(link)), Todo::TakeOff);
        // Picked before links were kept: whose it is cannot be told, so it stays.
        assert_eq!(todo(&look(None, false), None), Todo::Nothing);
    }

    #[test]
    fn the_link_goes_beside_its_picture() {
        let dir = tempfile::tempdir().unwrap();
        note_link(dir.path(), "slug-larp", Own::Background, Some("https://a"));
        let file = dir.path().join("slug-larp_custom_hero.link");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "https://a");
        note_link(dir.path(), "slug-larp", Own::Background, None);
        assert!(!file.exists());
    }
}
