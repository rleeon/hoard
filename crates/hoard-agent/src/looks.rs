//! The name, the cover and the background the user picked for each game, the same on
//! every machine of the account.
//!
//! What is picked here is written down first and sent when the server can be reached.
//! What is picked elsewhere is asked for as soon as the server says there is something
//! new (`cloud_live`), and every [`LOOK_AGAIN`] in case that word was lost. A picture is
//! the link of the store that has it: each window downloads its own.
//!
//! A picture that is a file of the user's has no link, and stays on its machine: it is
//! only noted here, so that nothing older takes its place.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use hoard_core::ipc::GameLookState;
pub use hoard_core::ipc::LookPick as Pick;
use hoard_core::wire::{GameLook, GameLooksIn, GameLooksOut, LookField, GAME_LOOKS_MAX};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Notify};

use crate::api::ApiClient;

/// How often the server is asked without its having said anything.
const LOOK_AGAIN: Duration = Duration::from_secs(5 * 60);

/// After a failure, the server unreachable or refusing.
const RETRY: Duration = Duration::from_secs(60);

static ASK: LazyLock<Notify> = LazyLock::new(Notify::new);
static CHANGED: LazyLock<broadcast::Sender<()>> = LazyLock::new(|| broadcast::channel(8).0);

/// Two writers, the user here and the server, and one file.
static FILE: Mutex<()> = Mutex::new(());

/// Ask the server now: it said there is something new, or something was picked here.
pub fn poke() {
    ASK.notify_one();
}

/// Hears when what [`list`] says is not what it was.
pub fn subscribe() -> broadcast::Receiver<()> {
    CHANGED.subscribe()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The account's.
    value: Option<String>,
    /// This machine wears a file of the user's in its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    file: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Looks {
    /// The last answer's; zero until the first one.
    #[serde(default)]
    cursor: i64,
    #[serde(default)]
    games: BTreeMap<String, BTreeMap<LookField, Kept>>,
    /// Picked here and not on the server yet, oldest first.
    #[serde(default)]
    unsent: Vec<GameLook>,
    /// Names from before they travelled. The account's own come first, so they wait for
    /// the first answer.
    #[serde(default)]
    offered: Vec<GameLook>,
}

impl Looks {
    fn kept(&mut self, slug: &str, field: LookField) -> &mut Kept {
        let game = self.games.entry(slug.to_string()).or_default();
        game.entry(field).or_default()
    }

    fn pick(&mut self, slug: &str, field: LookField, pick: Pick) -> bool {
        let kept = self.kept(slug, field);
        let before = kept.clone();
        kept.file = pick == Pick::File;
        let value = match pick {
            Pick::File => return *kept != before,
            Pick::Value { value } => Some(value),
            Pick::Default => None,
        };
        kept.value = value.clone();
        let news = *kept != before;
        if news {
            self.send(GameLook {
                game_slug: slug.to_string(),
                field,
                value,
            });
        }
        news
    }

    fn send(&mut self, look: GameLook) {
        self.unsent
            .retain(|u| (&u.game_slug, u.field) != (&look.game_slug, look.field));
        self.unsent.push(look);
    }

    /// Takes the server's answer. True when a game looks different for it.
    fn learn(&mut self, answer: GameLooksOut) -> bool {
        let first = self.cursor == 0;
        let mut news = false;
        for look in answer.looks {
            let mine = |u: &GameLook| (&u.game_slug, u.field) == (&look.game_slug, look.field);
            // Picked here since, and about to be sent.
            if self.unsent.iter().any(mine) {
                continue;
            }
            let kept = self.kept(&look.game_slug, look.field);
            if kept.value == look.value {
                continue;
            }
            kept.value = look.value;
            // A file picked while there was no server to ask is newer than anything in
            // the first answer.
            if !(first && kept.file) {
                kept.file = false;
                news = true;
            }
        }
        // Never zero again, or a file picked later would count as from before.
        self.cursor = answer.cursor.max(1);
        for look in std::mem::take(&mut self.offered) {
            let known = self.games.get(&look.game_slug);
            if known.is_some_and(|g| g.contains_key(&look.field)) {
                continue;
            }
            if let Some(value) = look.value {
                news |= self.pick(&look.game_slug, look.field, Pick::Value { value });
            }
        }
        news
    }
}

fn file_for(context: &str) -> Result<PathBuf> {
    let dir = crate::config::CliConfig::state_dir()?.join("looks");
    Ok(dir.join(format!("{context}.json")))
}

fn read(file: &Path) -> Result<Looks> {
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("reading what is picked for each game, {}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Looks::default()),
        Err(e) => Err(e.into()),
    }
}

/// One change to the file, whole. What the closure answers comes back.
fn edit<T>(file: &Path, change: impl FnOnce(&mut Looks) -> T) -> Result<T> {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut looks = read(file).unwrap_or_else(|e| {
        tracing::warn!(error = %format!("{e:#}"), "looks: starting over");
        Looks::default()
    });
    let before = looks.clone();
    let answer = change(&mut looks);
    if looks != before {
        crate::atomic_write::write_atomic(file, &serde_json::to_vec_pretty(&looks)?)?;
    }
    Ok(answer)
}

pub(crate) fn name_of(slug: &str) -> Option<String> {
    let mut looks = read(&file_for(&crate::state::current_context_id()).ok()?).ok()?;
    looks.games.get_mut(slug)?.remove(&LookField::Name)?.value
}

/// Everything picked in the account in use.
pub fn list() -> Result<Vec<GameLookState>> {
    let looks = read(&file_for(&crate::state::current_context_id())?)?;
    let one = |slug: &String, field: LookField, kept: Kept| GameLookState {
        look: GameLook {
            game_slug: slug.clone(),
            field,
            value: kept.value,
        },
        file: kept.file,
    };
    let games = looks.games.iter();
    Ok(games
        .flat_map(|(slug, game)| game.iter().map(move |(f, k)| one(slug, *f, k.clone())))
        .collect())
}

/// Picks something for a game, here and on the account's other machines.
pub fn pick(slug: &str, field: LookField, pick: Pick) -> Result<()> {
    let slug = slug.trim();
    anyhow::ensure!(!slug.is_empty(), "which game?");
    let pick = match pick {
        Pick::Value { value } => {
            let kept = field.accept(&value);
            let value = match field {
                LookField::Name => kept.context("a name has from 1 to 120 characters"),
                _ => kept.filter(|url| is_shop_picture(url)).context(
                    "a picture is an https:// link to one on Steam, the Microsoft Store, GOG, \
                     VNDB or SteamGridDB",
                ),
            }?;
            Pick::Value { value }
        }
        other => other,
    };
    let file = file_for(&crate::state::current_context_id())?;
    if edit(&file, |looks| looks.pick(slug, field, pick))? {
        let _ = CHANGED.send(());
        poke();
    }
    Ok(())
}

/// The names a window had kept to itself. One the account already has stays as it is.
pub fn offer(names: Vec<(String, String)>) -> Result<()> {
    let file = file_for(&crate::state::current_context_id())?;
    edit(&file, |looks| {
        looks.offered = names
            .into_iter()
            .filter_map(|(game_slug, name)| {
                Some(GameLook {
                    game_slug,
                    field: LookField::Name,
                    value: Some(LookField::Name.accept(&name)?),
                })
            })
            .collect();
    })?;
    poke();
    Ok(())
}

/// A picture the shop listed: over HTTPS, on Steam's, the Microsoft Store's,
/// GOG's, VNDB's or SteamGridDB's CDN. Nothing else is downloaded, sized
/// or picked: a link from another machine is no safer than one from the web.
pub fn is_shop_picture(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let gog = |h: &str| {
        h == "images.gog-statics.com"
            || h.strip_prefix("images-")
                .and_then(|rest| rest.strip_suffix(".gog-statics.com"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    url.scheme() == "https"
        && url.host_str().is_some_and(|h| {
            h.ends_with(".steamstatic.com")
                || h == "steamcdn-a.akamaihd.net"
                || h == "store-images.s-microsoft.com"
                || gog(h)
                || h == "t.vndb.org"
                || h == "cdn.steamgriddb.com"
                || h == "cdn2.steamgriddb.com"
        })
}

/// Keeps this machine and the server equal while the engine runs. The file is fixed at
/// the start: another account's picks must not reach this one's server.
pub async fn keep_synced(api: ApiClient) {
    let Ok(file) = file_for(&crate::state::current_context_id()) else {
        return;
    };
    loop {
        let wait = match sync_once(&api, &file).await {
            Ok(()) => LOOK_AGAIN,
            Err(e) => {
                tracing::debug!(error = %format!("{e:#}"), "looks: not synced, trying later");
                RETRY
            }
        };
        let _ = tokio::time::timeout(wait, ASK.notified()).await;
    }
}

async fn sync_once(api: &ApiClient, file: &Path) -> Result<()> {
    if !api.has_game_looks().await {
        return Ok(());
    }
    loop {
        let unsent = read(file)?.unsent;
        let looks: Vec<_> = unsent.into_iter().take(GAME_LOOKS_MAX).collect();
        if !looks.is_empty() {
            let body = GameLooksIn { looks };
            api.put_game_looks(&body).await?;
            // By value: one picked again meanwhile is still to be sent.
            edit(file, |l| l.unsent.retain(|u| !body.looks.contains(u)))?;
            continue;
        }
        let answer = api.game_looks(read(file)?.cursor).await?;
        let news = edit(file, |looks| looks.learn(answer))?;
        if news {
            let _ = CHANGED.send(());
        }
        // An offered name nobody had is sent on the next lap.
        if read(file)?.unsent.is_empty() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LookField::{Background, Cover, Name};

    fn row(slug: &str, field: LookField, value: Option<&str>) -> GameLook {
        GameLook {
            game_slug: slug.into(),
            field,
            value: value.map(Into::into),
        }
    }

    fn answer(cursor: i64, looks: &[GameLook]) -> GameLooksOut {
        GameLooksOut {
            looks: looks.to_vec(),
            cursor,
        }
    }

    fn value(v: &str) -> Pick {
        Pick::Value { value: v.into() }
    }

    #[test]
    fn a_pick_is_sent_once_and_its_echo_is_no_news() {
        let mut looks = Looks::default();
        assert!(looks.pick("larp", Name, value("GTA V")));
        assert!(looks.pick("larp", Name, value("GTA VI")));
        assert!(!looks.pick("larp", Name, value("GTA VI")));
        assert_eq!(looks.unsent, [row("larp", Name, Some("GTA VI"))]);
        looks.unsent.clear();
        assert!(!looks.learn(answer(9, &[row("larp", Name, Some("GTA VI"))])));
        assert_eq!(looks.cursor, 9);
    }

    #[test]
    fn what_was_picked_elsewhere_arrives_unless_something_newer_waits_here() {
        let mut looks = Looks::default();
        looks.pick("larp", Cover, value("https://a/mine.jpg"));
        let theirs = [
            row("larp", Cover, Some("https://a/theirs.jpg")),
            row("larp", Background, Some("https://a/wide.jpg")),
        ];
        assert!(looks.learn(answer(5, &theirs)));
        let game = &looks.games["larp"];
        assert_eq!(game[&Cover].value.as_deref(), Some("https://a/mine.jpg"));
        assert_eq!(
            game[&Background].value.as_deref(),
            Some("https://a/wide.jpg")
        );
    }

    #[test]
    fn a_file_of_ones_own_stays_until_something_new_is_picked_elsewhere() {
        let link = |v| [row("larp", Cover, Some(v))];
        let mut looks = Looks::default();
        looks.pick("larp", Cover, Pick::File);
        assert!(looks.unsent.is_empty(), "a file has no link to send");
        // From before the file was picked: the first answer brings everything.
        assert!(!looks.learn(answer(5, &link("https://a/old.jpg"))));
        assert!(looks.games["larp"][&Cover].file);
        // Asking again brings the same row, and it is not news either.
        assert!(!looks.learn(answer(5, &link("https://a/old.jpg"))));
        assert!(looks.games["larp"][&Cover].file);
        assert!(looks.learn(answer(8, &link("https://a/new.jpg"))));
        assert!(!looks.games["larp"][&Cover].file);
    }

    #[test]
    fn going_back_to_the_default_travels_too() {
        let mut looks = Looks::default();
        looks.learn(answer(5, &[row("larp", Cover, Some("https://a/a.jpg"))]));
        assert!(looks.pick("larp", Cover, Pick::Default));
        assert_eq!(looks.unsent, [row("larp", Cover, None)]);
        // Of a file as well: what is wanted is Hoard's own, everywhere.
        let mut looks = Looks::default();
        looks.learn(answer(5, &[row("larp", Cover, Some("https://a/a.jpg"))]));
        looks.pick("larp", Cover, Pick::File);
        looks.pick("larp", Cover, Pick::Default);
        assert_eq!(looks.unsent, [row("larp", Cover, None)]);
    }

    #[test]
    fn a_name_from_before_gives_way_to_the_accounts() {
        let mut looks = Looks {
            offered: vec![
                row("larp", Name, Some("GTA VI")),
                row("hades", Name, Some("Hades PC")),
            ],
            ..Default::default()
        };
        assert!(looks.learn(answer(5, &[row("hades", Name, Some("Hades"))])));
        assert_eq!(looks.unsent, [row("larp", Name, Some("GTA VI"))]);
        assert_eq!(looks.games["hades"][&Name].value.as_deref(), Some("Hades"));
        assert!(looks.offered.is_empty());
    }

    #[test]
    fn the_file_survives_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("looks").join("cloud.json");
        assert_eq!(read(&file).unwrap(), Looks::default());
        edit(&file, |l| l.pick("larp", Name, value("GTA VI"))).unwrap();
        edit(&file, |l| l.pick("larp", Cover, Pick::File)).unwrap();
        let back = read(&file).unwrap();
        assert_eq!(back.games["larp"][&Name].value.as_deref(), Some("GTA VI"));
        assert!(back.games["larp"][&Cover].file);
    }
}
