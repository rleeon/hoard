//! Which game a folder belongs to, when Steam's own appid says so.
//!
//! A folder's name is weak evidence of whose saves it holds. Unreal names the save
//! folder after the project, and studios reuse project names: Vampire: The
//! Masquerade - Justice writes to `AppData\Local\Lollipop\Saved`, the very folder
//! the catalogue lists for Lollipop Chainsaw RePOP, so a Steam Deck with the first
//! was offered the second (Dec 2026). The appid tells them apart, and it turns up in
//! two places: the Proton prefix the folder is in, and the log an Unreal game keeps
//! beside its saves, which is all there is on Windows.
//!
//! The appid does not have to be a game the catalogue can save. The title index
//! names thousands it has no folder for, and those are the ones this happens to.

use std::path::{Component, Path};

use hoard_manifest::ludusavi;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamOwner {
    pub app_id: u64,
    pub slug: String,
    pub display_name: String,
    /// Holds even where the catalogue lists the folder for another game.
    beats_catalogue: bool,
}

/// The game an Unreal log names. The folder says it itself, so it always holds.
pub fn by_log(app_id: u64) -> Option<SteamOwner> {
    by_app_id(app_id, true)
}

/// The game a Proton prefix was made for. Another can live in there too, installed
/// from the same store's launcher, so a folder the catalogue lists for that one stays
/// its own, unless this is a game the catalogue has no folder for.
pub fn by_prefix(app_id: u64) -> Option<SteamOwner> {
    by_app_id(app_id, ludusavi::find_by_steam_app_id(app_id).is_none())
}

fn by_app_id(app_id: u64, beats_catalogue: bool) -> Option<SteamOwner> {
    let (slug, display_name) = match ludusavi::find_by_steam_app_id(app_id) {
        Some(e) => (e.slug.to_string(), e.display_name.to_string()),
        None => {
            let title = ludusavi::title_for_app_id(app_id)?;
            let slug = crate::library::catalog_slug(&ludusavi::slugify(title), Some(title));
            (slug, title.to_string())
        }
    };
    (!slug.is_empty()).then_some(SteamOwner {
        app_id,
        slug,
        display_name,
        beats_catalogue,
    })
}

/// The game `path` belongs to: by its Unreal log, then by the prefix it is in.
pub fn of_folder(path: &Path) -> Option<SteamOwner> {
    crate::ai_triage::explore::unreal_app_id_of(path)
        .and_then(by_log)
        .or_else(|| prefix_app_id(path).and_then(by_prefix))
}

/// The game a folder of Steam's cloud is for (`userdata/<account>/<appid>/...`), which
/// Steam names by its number alone.
pub fn by_cloud(path: &Path) -> Option<SteamOwner> {
    let number = |s: &str| s.parse::<u64>().ok();
    names_in(path)
        .windows(3)
        .find(|w| w[0].eq_ignore_ascii_case("userdata") && number(w[1]).is_some())
        .and_then(|w| number(w[2]))
        .and_then(by_prefix)
}

fn names_in(path: &Path) -> Vec<&str> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect()
}

/// The appid of the Proton prefix `path` is in (`compatdata/<appid>/pfx/...`).
fn prefix_app_id(path: &Path) -> Option<u64> {
    names_in(path)
        .windows(3)
        .find(|w| w[0] == "compatdata" && w[2] == "pfx")
        .and_then(|w| w[1].parse().ok())
}

impl SteamOwner {
    /// Whether the folder should go by this game and not by `slug`, the one its
    /// name points at.
    ///
    /// Not when the two titles are one game in two editions: a demo or a remaster
    /// has an appid of its own and often writes where the full game does, and the
    /// catalogue's name for the folder is the one every machine agrees on.
    pub fn outranks(&self, slug: &str) -> bool {
        if self.slug == slug {
            return false;
        }
        let Some(named) = ludusavi::find_by_slug(slug) else {
            return true;
        };
        if !self.beats_catalogue {
            return false;
        }
        let letters = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        };
        let (ours, theirs) = (letters(&self.display_name), letters(named.display_name));
        !ours.contains(&theirs) && !theirs.contains(&ours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JUSTICE: u64 = 2_431_700;

    #[test]
    fn a_prefix_names_a_game_the_catalogue_has_no_folder_for() {
        let saves = Path::new(
            "/home/deck/.local/share/Steam/steamapps/compatdata/2431700/pfx/drive_c/users/steamuser/AppData/Local/Lollipop/Saved/SaveGames",
        );
        let owner = of_folder(saves).unwrap();
        assert_eq!(owner.app_id, JUSTICE);
        assert_eq!(owner.slug, "vampire-the-masquerade-justice");
        assert!(owner.outranks("lollipop-chainsaw-repop"));
        assert!(owner.outranks("lollipop"));
        // A non-Steam shortcut's made-up appid is nobody's.
        assert_eq!(
            of_folder(Path::new("/s/compatdata/3000000000/pfx/drive_c/users/u")),
            None
        );
    }

    #[test]
    fn steams_cloud_names_a_game_the_catalogue_has_no_folder_for() {
        let cloud = |rest: &str| by_cloud(Path::new(&format!("/s/userdata/52079950/{rest}")));
        let owner = cloud("2431700/remote").unwrap();
        assert_eq!(owner.slug, "vampire-the-masquerade-justice");
        assert_eq!(cloud("2431700"), Some(owner));
        assert_eq!(cloud("config"), None);
        assert_eq!(cloud("3000000000/remote"), None);
        assert_eq!(by_cloud(Path::new("/s/userdata/52079950")), None);
    }

    #[test]
    fn another_edition_of_the_same_game_keeps_the_catalogue_name() {
        let demo = SteamOwner {
            app_id: 1,
            slug: "stardew-valley-demo".into(),
            display_name: "Stardew Valley Demo".into(),
            beats_catalogue: true,
        };
        assert!(!demo.outranks("stardew-valley"));
    }

    #[test]
    fn a_prefix_does_not_take_a_listed_folder_for_a_game_with_its_own() {
        const STARDEW: u64 = 413_150;
        assert!(!by_prefix(STARDEW).unwrap().outranks("celeste"));
        assert!(by_prefix(STARDEW).unwrap().outranks("not-in-the-catalogue"));
        assert!(by_log(STARDEW).unwrap().outranks("celeste"));
    }
}
