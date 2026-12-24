//! One game's files inside a folder it shares with others.
//!
//! RetroArch and most emulators drop every game's save loose in one folder:
//! `saves/snes/Chrono Trigger.srm` next to `Super Metroid.srm`, with the states
//! in a subfolder. A save of that kind is a folder plus a name, and this module
//! says which files carry the name.
//!
//! [`stem_of`] gives every file exactly one name, so two games of one folder can
//! never claim the same file, and "Mario" does not catch "Mario Kart".

/// What follows an emulator's state in a file name: the slot's thumbnail, the
/// automatic state, a copy kept aside.
const TRAILERS: &[&str] = &["png", "auto", "bak", "old"];

fn is_state_ext(ext: &str) -> bool {
    let ext = ext.to_ascii_lowercase();
    ext.strip_prefix("state")
        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        || ext == "srm"
        || ext == "sav"
}

fn split_ext(name: &str) -> Option<(&str, &str)> {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())
}

/// The name a file is filed under: its base name without the extension, and
/// without the state's own when the file is a companion of one
/// (`Game.state1.png`, `Game.state.auto.png`).
pub fn stem_of(rel_path: &str) -> &str {
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    let Some((mut stem, mut ext)) = split_ext(name) else {
        return name;
    };
    let whole = stem;
    while TRAILERS.contains(&ext.to_ascii_lowercase().as_str()) {
        let Some((shorter, inner)) = split_ext(stem) else {
            return whole;
        };
        (stem, ext) = (shorter, inner);
        if is_state_ext(ext) {
            return stem;
        }
    }
    whole
}

/// Whether two names are the same one. Case never tells two games apart: on
/// Windows it cannot, and a save has to mean the same on every machine.
pub fn same_stem(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn belongs(rel_path: &str, stem: &str) -> bool {
    same_stem(stem_of(rel_path), stem)
}

/// `rel_path` with its name changed to `to`, for a machine where the game's file
/// is called something else ("(USA)" here, "(Europe)" there).
pub fn renamed(rel_path: &str, to: &str) -> String {
    let stem = stem_of(rel_path);
    let name_at = rel_path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let rest = &rel_path[name_at + stem.len()..];
    format!("{}{to}{rest}", &rel_path[..name_at])
}

/// The one name every file of a version carries, or `None` when it holds several
/// (an app that knew nothing of names uploaded the whole folder).
pub fn only_stem<'a>(rel_paths: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut paths = rel_paths.into_iter();
    let first = stem_of(paths.next()?);
    paths.all(|p| same_stem(stem_of(p), first)).then_some(first)
}

/// The title inside a ROM's name: "Chrono Trigger (USA) [!]" is "Chrono
/// Trigger". Two machines with different dumps meet by it.
pub fn title_of(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(if c == '_' { ' ' } else { c }),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        stem.trim().to_string()
    } else {
        out
    }
}

/// What the tags of a dump are made of: where it was sold and its languages.
const REGIONS: &[&str] = &[
    "usa",
    "europe",
    "japan",
    "world",
    "asia",
    "korea",
    "china",
    "taiwan",
    "hong kong",
    "australia",
    "brazil",
    "canada",
    "france",
    "germany",
    "italy",
    "spain",
    "netherlands",
    "sweden",
    "scandinavia",
    "uk",
    "u",
    "e",
    "j",
    "ue",
    "ju",
    "jue",
    "en",
    "fr",
    "de",
    "es",
    "it",
    "ja",
    "pt",
    "nl",
    "sv",
    "ko",
    "zh",
];

/// Whether the name carries a dump's tags: `(USA)`, `(Japan, En)`, `[!]`. Any
/// other bracket is a PC game's: a character's id, a date, a slot number.
pub fn looks_like_rom(stem: &str) -> bool {
    if stem.contains("[!]") {
        return true;
    }
    stem.split('(').skip(1).any(|rest| {
        rest.split_once(')').is_some_and(|(tag, _)| {
            tag.split([',', '+'])
                .all(|t| REGIONS.contains(&t.trim().to_lowercase().as_str()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_and_its_thumbnail_go_with_the_save() {
        for p in [
            "Chrono Trigger.srm",
            "Chrono Trigger.rtc",
            "libretro.snes9x/Chrono Trigger.state",
            "states/Chrono Trigger.state1",
            "states/Chrono Trigger.state12.png",
            "states/Chrono Trigger.state.auto",
            "states/Chrono Trigger.state.auto.png",
            "Chrono Trigger.srm.bak",
            "CHRONO TRIGGER.SRM",
        ] {
            assert!(belongs(p, "Chrono Trigger"), "{p}");
        }
    }

    /// The case the issue names.
    #[test]
    fn a_shorter_name_never_catches_a_longer_one() {
        for p in [
            "Mario Kart.srm",
            "Mario Kart.state1",
            "Mario.Kart.srm",
            "Super Mario.srm",
            "Mario (USA).srm",
        ] {
            assert!(!belongs(p, "Mario"), "{p}");
        }
        assert!(belongs("Mario.srm", "Mario"));
    }

    #[test]
    fn dots_in_the_title_are_the_titles() {
        assert_eq!(stem_of("Mr. Do!.srm"), "Mr. Do!");
        assert_eq!(stem_of("Dr. Mario.state1.png"), "Dr. Mario");
        assert_eq!(stem_of("Vol.2.srm"), "Vol.2");
        assert_eq!(stem_of("cover.art.png"), "cover.art");
        assert_eq!(stem_of("noext"), "noext");
        assert_eq!(stem_of(".hidden"), ".hidden");
    }

    #[test]
    fn a_version_takes_the_name_the_other_machine_uses() {
        assert_eq!(
            renamed("states/CT (USA).state1.png", "CT (Europe)"),
            "states/CT (Europe).state1.png"
        );
        assert_eq!(renamed("CT (USA).srm", "CT"), "CT.srm");
        assert_eq!(only_stem(["a/X.srm", "b/x.state1"]), Some("X"));
        assert_eq!(only_stem(["X.srm", "Y.srm"]), None);
        assert_eq!(only_stem([]), None);
    }

    #[test]
    fn a_dumps_tags_are_not_the_title() {
        assert_eq!(title_of("Chrono Trigger (USA) [!]"), "Chrono Trigger");
        assert_eq!(title_of("Super_Metroid (Japan, USA)"), "Super Metroid");
        assert_eq!(title_of("(untitled)"), "(untitled)");
        for rom in [
            "Chrono Trigger (USA)",
            "Metroid (Japan, USA) (En) (Rev 1)",
            "Zelda (E) [b1]",
            "Kirby [!]",
        ] {
            assert!(looks_like_rom(rom), "{rom}");
        }
        for pc in [
            "autosave 1 - mike (75DB535A-4F20)",
            "MAP_EP_1 (2026-10-15_22-08)",
            "AutoSave[0]",
            "Campaign (2)",
            "[Example] Island",
        ] {
            assert!(!looks_like_rom(pc), "{pc}");
        }
        assert!(!looks_like_rom("autosave_1"));
        assert!(!looks_like_rom("Chrono Trigger"));
    }
}
