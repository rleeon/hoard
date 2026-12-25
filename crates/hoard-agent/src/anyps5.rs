//! AnyPS5: turns a PS5 game into a program of its own, so there is no emulator with
//! one place for every save. What it leaves is a folder per game, wherever the user
//! put it, and the game writes next to itself:
//!
//! ```text
//! Astro Bot/
//!   app.exe, libs/     the converted program, under any name
//!   app0/              the game, with its title in sce_sys/param.json
//!   _sd/               the saves
//!   _sd_mem/           the small save some games keep in the console's memory
//! ```
//!
//! Read out of its `libSceSaveData.native` and its launcher's installer
//! (github.com/boykopovar/AnyPS5, github.com/AnyTogether/AnyPS5-Desktop, 25-12-2026).
//!
//! The saves model has no say here: it was trained before any of this existed, and it
//! would walk the whole game to get to the saves.

use std::path::{Path, PathBuf};

use hoard_core::kernel::slots;

use crate::correlation::CorrelationStore;
use crate::emulators;
use crate::filegroup;
use crate::manifest::Os;
use crate::roots;
use crate::state::CliState;

/// The console the saves are filed under (`emu-ps5-astro-bot`). Not the tool: the
/// title is what two machines agree on, and it reads as the game's name everywhere.
const SYSTEM: &str = "ps5";

/// Each folder of saves and the slot it always goes in, so two machines pair them
/// without anyone choosing. A game may have either one alone.
const SAVE_DIRS: &[(u32, &str)] = &[(slots::SAVES, "_sd"), (2, "_sd_mem")];

/// Where the launcher keeps the games it converts, inside the user's games folder.
const LAUNCHER_STORE: &str = ".AnyPS5/Games";

/// Where the launcher puts away the saves of whoever is not playing.
const PROFILES: &str = "_profiles";

/// Folders listed in one place at most.
const MAX_LISTED: usize = 512;

/// One converted game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub dir: PathBuf,
    pub title: String,
    pub slug: String,
}

impl Game {
    /// The game converted into `dir`. A dump that was never converted has an `app0`
    /// of its own at times, so something the conversion leaves is asked for too.
    pub fn at(dir: &Path) -> Option<Self> {
        if !dir.join("app0").is_dir() && !dir.join("app0.zar").is_file() {
            return None;
        }
        let converted = SAVE_DIRS.iter().any(|(_, name)| dir.join(name).is_dir())
            || dir.join("libs").is_dir()
            || dir.join("anyps5-conversion.json").is_file()
            || dir.join("anyps5-install.json").is_file();
        if !converted {
            return None;
        }
        let title = title_in(&dir.join("app0/sce_sys/param.json"))
            .or_else(|| dir.file_name()?.to_str().map(str::to_string))?;
        Some(Self {
            dir: dir.to_path_buf(),
            slug: filegroup::slug_for(&title, Some(SYSTEM)),
            title,
        })
    }

    /// The game a folder of saves is from.
    pub fn of_save(path: &Path) -> Option<Self> {
        slot_named(path)?;
        Self::at(path.parent()?)
    }

    /// The game `path` is in, or is.
    pub fn holding(path: &Path) -> Option<Self> {
        path.ancestors().find_map(Self::at)
    }

    /// Where the saves go, with their slot, whether or not the game made them yet.
    pub fn save_dirs(&self) -> impl Iterator<Item = (u32, PathBuf)> + '_ {
        SAVE_DIRS
            .iter()
            .map(|(slot, name)| (*slot, self.dir.join(name)))
    }

    /// The ones with something in them.
    pub fn saves(&self) -> Vec<PathBuf> {
        self.save_dirs()
            .map(|(_, dir)| dir)
            .filter(|dir| emulators::has_any_file(dir))
            .collect()
    }

    /// The square picture the console shows for it, if the dump kept it.
    pub fn icon(&self) -> PathBuf {
        self.dir.join("app0/sce_sys/icon0.png")
    }

    /// The one behind it.
    pub fn background(&self) -> PathBuf {
        self.dir.join("app0/sce_sys/pic0.png")
    }

    /// Whether several people play here. The launcher swaps the folders for the ones
    /// of whoever is playing, so they are not one person's saves to sync unasked.
    pub fn has_profiles(&self) -> bool {
        !emulators::read_dirs(&self.dir.join(PROFILES)).is_empty()
    }
}

fn slot_named(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    SAVE_DIRS
        .iter()
        .find(|(_, dir)| *dir == name)
        .map(|(slot, _)| *slot)
}

pub fn is_slug(slug: &str) -> bool {
    slug.strip_prefix("emu-")
        .and_then(|rest| rest.strip_prefix(SYSTEM))
        .is_some_and(|rest| rest.starts_with('-'))
}

/// The slot of a folder of saves, or `None` for any other folder.
pub fn slot_of(path: &Path) -> Option<u32> {
    let slot = slot_named(path)?;
    Game::at(path.parent()?).map(|_| slot)
}

/// Every game converted here: where people keep and unpack games, and next to
/// `launched`, the programs seen running, which reaches any other place once the game
/// has been played.
pub fn installs<'a>(launched: impl Iterator<Item = &'a Path>) -> Vec<Game> {
    let os = Os::current();
    let mut places = roots::game_install_roots(os);
    places.extend(roots::portable_install_roots(os));
    if let Some(user) = directories::UserDirs::new() {
        places.push(user.home_dir().to_path_buf());
        let own = [user.download_dir(), user.desktop_dir(), user.document_dir()];
        places.extend(own.into_iter().flatten().map(Path::to_path_buf));
    }
    let mut out = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for place in places {
        if !seen.contains(&place) {
            games_in(&place, &mut out);
            seen.push(place);
        }
    }
    for dir in launched.filter_map(Path::parent) {
        add(&mut out, dir);
    }
    out
}

/// The games in a folder the user pointed at: itself, side by side in it, or in the
/// launcher's store.
pub fn games_at(dir: &Path) -> Vec<Game> {
    let mut out: Vec<Game> = Game::holding(dir).into_iter().collect();
    if out.is_empty() {
        games_in(dir, &mut out);
    }
    out
}

fn games_in(place: &Path, out: &mut Vec<Game>) {
    list(&place.join(LAUNCHER_STORE), out);
    for dir in emulators::read_dirs(place).iter().take(MAX_LISTED) {
        if add(out, dir) {
            continue;
        }
        // A folder just for these: `Games/PS5`, `AnyPS5 games`.
        let is_ps5 = dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_lowercase().contains("ps5"));
        if is_ps5 {
            list(&dir.join(LAUNCHER_STORE), out);
            list(dir, out);
        }
    }
}

fn list(place: &Path, out: &mut Vec<Game>) {
    for dir in emulators::read_dirs(place).iter().take(MAX_LISTED) {
        add(out, dir);
    }
}

fn add(out: &mut Vec<Game>, dir: &Path) -> bool {
    let Some(game) = Game::at(dir) else {
        return false;
    };
    if !out.iter().any(|g| g.dir == game.dir) {
        out.push(game);
    }
    true
}

/// The title in a `param.json`. The English one when there is one: a Japanese copy
/// says what a European one does there, and the other languages do not.
fn title_in(param: &Path) -> Option<String> {
    let text = std::fs::read_to_string(param).ok()?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let names = json.get("localizedParameters")?.as_object()?;
    let named = |language: &str| {
        let title = names.get(language)?.get("titleName")?.as_str()?;
        let title: String = title
            .chars()
            .filter(|c| !matches!(c, '™' | '®' | '©'))
            .collect();
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        (!title.is_empty()).then_some(title)
    };
    let default = names.get("defaultLanguage").and_then(|l| l.as_str());
    let mut languages = vec!["en-US", "en-GB"];
    languages.extend(default);
    languages.extend(names.keys().map(String::as_str));
    let title = languages.iter().copied().find_map(named)?;
    Some(title)
}

/// The game `slug` names, if it is on this machine: where its saves are tracked, else
/// where [`installs`] looks.
pub fn find(slug: &str) -> Option<Game> {
    let tracked = CliState::load_default().ok().and_then(|(state, _)| {
        let mut rows = state.saves.values().filter(|s| s.game_slug == slug);
        rows.find_map(|s| Game::of_save(&s.local_path))
    });
    tracked.or_else(|| {
        let seen = CorrelationStore::default_path()
            .map(|p| CorrelationStore::load(&p))
            .unwrap_or_default();
        let games = installs(seen.launched_exes());
        games.into_iter().find(|game| game.slug == slug)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    fn put(path: PathBuf, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// A game as the converter leaves it, never run.
    pub(crate) fn convert(dir: &Path, title: &str) {
        put(dir.join("app.exe"), b"MZ");
        put(dir.join("libs/libkernel.prx"), b"dll");
        put(dir.join("app0/eboot.bin"), b"elf");
        put(dir.join("app0/data/level1.sav"), b"part of the game");
        let param = format!(
            r#"{{"titleId":"PPSA01234","localizedParameters":{{"defaultLanguage":"ja-JP",
               "ja-JP":{{"titleName":"アストロボット"}},"en-US":{{"titleName":"{title}"}}}}}}"#
        );
        put(dir.join("app0/sce_sys/param.json"), param.as_bytes());
    }

    #[test]
    fn a_converted_game_goes_by_the_title_it_carries() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ps5_dump_final");
        convert(&dir, "ASTRO BOT™");
        let game = Game::at(&dir).unwrap();
        assert_eq!(
            (game.title.as_str(), game.slug.as_str()),
            ("ASTRO BOT", "emu-ps5-astro-bot")
        );
        assert_eq!(game.saves(), Vec::<PathBuf>::new(), "never played");
        assert_eq!(Game::holding(&dir.join("app0/data")), Some(game));
    }

    #[test]
    fn a_title_with_no_english_name_is_still_told_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let slug = |folder: &str, title: &str| {
            let dir = tmp.path().join(folder);
            fs::create_dir_all(dir.join("_sd")).unwrap();
            let param = format!(
                r#"{{"localizedParameters":{{"defaultLanguage":"ja-JP","ja-JP":{{"titleName":"{title}"}}}}}}"#
            );
            put(dir.join("app0/sce_sys/param.json"), param.as_bytes());
            Game::at(&dir).unwrap().slug
        };
        assert_ne!(slug("a", "桃太郎"), slug("b", "金太郎"));
    }

    #[test]
    fn without_a_title_the_folder_names_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Dreaming Sarah");
        fs::create_dir_all(dir.join("app0")).unwrap();
        assert_eq!(Game::at(&dir), None, "a dump nobody converted");
        fs::create_dir_all(dir.join("_sd")).unwrap();
        assert_eq!(Game::at(&dir).unwrap().slug, "emu-ps5-dreaming-sarah");
        put(dir.join("app0/sce_sys/param.json"), b"not json");
        assert_eq!(Game::at(&dir).unwrap().title, "Dreaming Sarah");
    }

    #[test]
    fn each_folder_of_saves_has_its_own_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Astro Bot");
        convert(&dir, "ASTRO BOT");
        put(dir.join("_sd_mem/u1/slot0.bin"), b"mem");
        put(dir.join("_sd/SAVE0/data.bin"), b"save");
        assert_eq!(
            Game::at(&dir).unwrap().saves(),
            [dir.join("_sd"), dir.join("_sd_mem")]
        );
        assert_eq!(slot_of(&dir.join("_sd")), Some(1));
        assert_eq!(slot_of(&dir.join("_sd_mem")), Some(2));
        assert_eq!(slot_of(&dir.join("app0")), None);
        // The same name in some other program's folder is not this.
        let other = tmp.path().join("other/_sd");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(slot_of(&other), None);
    }

    #[test]
    fn games_are_found_side_by_side_in_a_folder_of_theirs_and_in_the_launchers() {
        let tmp = tempfile::tempdir().unwrap();
        for (dir, title) in [
            ("Astro Bot", "ASTRO BOT"),
            ("PS5 games/Returnal", "Returnal"),
            (".AnyPS5/Games/PPSA02530-1f2e", "Saros"),
            ("Steam/steamapps/common/Hidden", "Too deep"),
        ] {
            convert(&tmp.path().join(dir), title);
        }
        let mut out = Vec::new();
        games_in(tmp.path(), &mut out);
        let mut titles: Vec<&str> = out.iter().map(|g| g.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["ASTRO BOT", "Returnal", "Saros"]);
        // Pointing inside a game is pointing at it.
        let inside = games_at(&tmp.path().join("Astro Bot/app0/sce_sys"));
        assert_eq!(inside.len(), 1);
    }

    #[test]
    fn a_game_anywhere_is_known_by_the_program_that_ran() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a/b/c/Saros");
        convert(&dir, "Saros");
        let exe = dir.join("app.exe");
        let found = installs([exe.as_path()].into_iter());
        assert!(found.iter().any(|g| g.dir == dir), "{found:?}");
    }

    #[test]
    fn other_peoples_saves_put_away_by_the_launcher_are_noticed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Astro Bot");
        convert(&dir, "ASTRO BOT");
        assert!(!Game::at(&dir).unwrap().has_profiles());
        put(dir.join("_profiles/2/_sd/SAVE0/data.bin"), b"save");
        assert!(Game::at(&dir).unwrap().has_profiles());
    }
}
