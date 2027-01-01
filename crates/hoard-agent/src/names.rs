//! What each game is called, for whatever has to name one.
//!
//! Inside, a game goes by its slug, and a slug in words is no name: `r-e-p-o` came out
//! as "R E P O", and Warhammer as "Warhammer 40 000 Space Marine Ii".

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result;
use hoard_manifest::ludusavi;

use crate::{emulators, filegroup, looks, playtime_catalog};

/// The user's own name for it, or its makers', or its slug in words.
pub fn title(slug: &str) -> String {
    looks::name_of(slug)
        .or_else(|| catalogued(slug).map(str::to_string))
        .or_else(|| looked_up().remove(slug))
        .unwrap_or_else(|| in_words(slug))
}

pub fn catalogued(slug: &str) -> Option<&'static str> {
    // What any name in no Latin letters comes to, and the catalogue has one.
    if slug == "game" {
        return None;
    }
    playtime_catalog::by_slug(slug)
        .map(|g| g.display_name)
        .or_else(|| ludusavi::find_by_slug(slug).map(|e| e.display_name))
        .or_else(|| ludusavi::find_title_by_slug(slug).map(|t| t.display_name))
}

/// The names of games no catalogue here has, by slug: a phone's on Google Play, and an
/// emulator's in the lists of discs. Only the window asks for them, and it leaves here
/// what it finds.
pub fn looked_up() -> BTreeMap<String, String> {
    let kept = looked_up_file().and_then(|file| Ok(std::fs::read(file)?));
    kept.ok()
        .and_then(|names| serde_json::from_slice(&names).ok())
        .unwrap_or_default()
}

pub fn keep_looked_up(names: &BTreeMap<String, String>) -> Result<()> {
    crate::atomic_write::write_atomic(&looked_up_file()?, &serde_json::to_vec(names)?)
}

fn looked_up_file() -> Result<PathBuf> {
    Ok(crate::config::CliConfig::state_dir()?.join("google_play_names.json"))
}

pub fn in_words(slug: &str) -> String {
    // A game added by hand can be spelt the way its owner wants it.
    if slug.contains(' ') || slug.chars().any(char::is_uppercase) {
        return slug.to_string();
    }
    if let Some(name) = in_an_emulator(slug) {
        return name;
    }
    let words = filegroup::without_console(slug).split(['-', '_']);
    let words = words.filter(|w| !w.is_empty()).map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

/// What a scan calls a save filed under its emulator, `PPSSPP: ULUS10466DATA`: the game
/// goes there by its serial.
fn in_an_emulator(slug: &str) -> Option<String> {
    let filed = slug.strip_prefix("emu-")?;
    let under = |id: &str| {
        filed
            .strip_prefix(id)
            .filter(|t| t.is_empty() || t.starts_with('-'))
    };
    let defs = emulators::CATALOG
        .iter()
        .filter(|def| under(def.id).is_some());
    let mut def = defs.max_by_key(|def| def.id.len())?;
    let mut serial = under(def.id)?;
    let states = emulators::find(&format!("{}-states", def.id));
    if let Some((states, of)) = states.zip(serial.strip_suffix("-states")) {
        (def, serial) = (states, of);
    }
    let serial = serial.replace('-', " ").to_uppercase();
    Some(match serial.trim() {
        "" => def.display_name.to_string(),
        serial => format!("{}: {serial}", def.display_name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_keeps_what_a_slug_loses() {
        for (slug, name) in [
            ("r-e-p-o", "R.E.P.O."),
            (
                "warhammer-40-000-space-marine-ii",
                "Warhammer 40,000: Space Marine II",
            ),
            ("valorant", "VALORANT"),
        ] {
            assert_eq!(catalogued(slug), Some(name));
        }
        assert_eq!(catalogued("game"), None);
        assert_eq!(catalogued("emu-snes-chrono-trigger"), None);
    }

    #[test]
    fn a_game_nobody_knows_goes_by_its_slug_in_words() {
        assert_eq!(in_words("hollow-knight"), "Hollow Knight");
        assert_eq!(in_words("emu-snes-chrono-trigger"), "Chrono Trigger");
        assert_eq!(in_words("emu-ps5-astro-bot"), "Astro Bot");
        assert_eq!(in_words("emu-pokemon-red"), "Pokemon Red");
        assert_eq!(in_words("OpenMW Saves"), "OpenMW Saves");
        for (slug, name) in [
            ("emu-ppsspp", "PPSSPP"),
            ("emu-ppsspp-ulus10466data", "PPSSPP: ULUS10466DATA"),
            (
                "emu-ppsspp-ulus10160-1-03-states",
                "PPSSPP States: ULUS10160 1 03",
            ),
            ("emu-retroarch-states", "RetroArch States"),
            ("emu-dolphin-wii-rsbe01", "Dolphin (Wii): RSBE01"),
        ] {
            assert_eq!(in_words(slug), name);
        }
    }
}
