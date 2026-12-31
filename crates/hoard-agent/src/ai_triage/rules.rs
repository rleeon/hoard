//! What a model brings besides its weights: where to look, what to leave alone, what to
//! ask about and from what score.
//!
//! All of it was written in the walk, so a game that saves in a new place waited for a
//! Hoard release even with the model ready for it. What a model says here adds to what the
//! walk does already:
//!
//! ```json
//! {
//!   "marks":  {"sure": 0.955, "ask": 0.5, "faint": 0.15},
//!   "limits": {"visits": 4000, "listed": 4000, "games": 2000, "top": 350, "deep": 96},
//!   "places": [{"at": "<home>/Games/Lutris/saves", "os": ["linux"]},
//!              {"at": "<home>/Games/Lutris/*/saves", "holds": "one_game"},
//!              {"at": "<drive>/Giochi", "holds": "games"}],
//!   "skip":   ["<appdata>/SomeLauncher/logs/**"],
//!   "ask":    ["<documents>/Some Studio/*/Profiles"],
//!   "off":    ["dated_copy"]
//! }
//! ```
//!
//! It can widen the search and raise questions, never lower a guard. A place as wide as the
//! home or a disk is only searched for what the catalogue knows, a save the catalogue knows
//! is never skipped, and nothing here gets a folder kept: at most it is asked about.
//!
//! A rule with a word this Hoard does not know is left out whole, so a model written for a
//! newer one runs here too, with the rules both understand.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use super::features::{CanonicalPath, OS_LINUX, OS_MACOS, OS_WINDOWS, ROOT_NAMES};
use crate::pathexpand::glob_match;

/// The rules of the walk a model can turn off by the name they have in the reports. They
/// tune; the ones that keep a home, a disk or a whole install from being kept are not here.
const CAN_BE_OFF: [&str; 9] = [
    "dated_copy",
    "install_data",
    "kept_by_the_store",
    "peek_game_identity",
    "peek_negative_content",
    "save_among_game_files",
    "save_words_only",
    "steams_own",
    "unity_game",
];

/// The guards a question goes past when a model asks about that very folder. The rest are
/// what keeps Hoard from offering a disk, an install or the system's own folders.
const GIVE_WAY: [&str; 9] = [
    "backup_mirror_with_sibling",
    "container_dir_without_own_files",
    "dangerous_zone_tends_review",
    "engine_editor_data",
    "foreign_content_dir",
    "has_more_specific_save_subdir",
    "nongame_app_dir",
    "screenshots_only",
    "unreal_saved_without_savegames",
];

#[derive(Debug, Clone)]
pub struct Rules {
    /// From here up the model is sure enough to keep a folder nothing else vouches for.
    pub(crate) sure: f32,
    /// From here up a folder is worth a question on the model's word alone.
    pub(crate) ask: f32,
    /// Below this not even a folder with other signs is asked about.
    pub(crate) faint: f32,
    pub(crate) max_visits: usize,
    /// The folders the catalogue lists, and the ones on the way to them, have a budget of
    /// their own: on a PC full of games, everything past the limits was lost, known saves
    /// included (Dec 2026).
    pub(crate) max_listed: usize,
    /// Games in one place: a Steam library, the Proton folders, the Flatpak apps. It was
    /// 200, and a Linux PC with 206 Proton folders never had the last six looked at
    /// (Dec 2026).
    pub(crate) max_games: usize,
    pub(crate) max_top: usize,
    pub(crate) max_deep: usize,
    places: Vec<Place>,
    skip: Vec<Pattern>,
    ask_about: Vec<Pattern>,
    off: Vec<String>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            sure: 0.955,
            ask: 0.5,
            faint: 0.15,
            max_visits: 4_000,
            max_listed: 4_000,
            max_games: 2_000,
            max_top: 350,
            max_deep: 96,
            places: Vec::new(),
            skip: Vec::new(),
            ask_about: Vec::new(),
            off: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Written {
    marks: HashMap<String, f32>,
    limits: HashMap<String, usize>,
    places: Vec<Value>,
    skip: Vec<Value>,
    ask: Vec<Value>,
    off: Vec<String>,
}

impl Rules {
    pub(crate) fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let w: Written =
            serde_json::from_slice(bytes).map_err(|e| format!("rules of the model: {e}"))?;
        let own = Self::default();
        // Bounded: a slip in a model must not make every folder a question, nor a walk of
        // hours out of one of seconds.
        let mark =
            |name: &str, own: f32, low: f32| w.marks.get(name).map_or(own, |v| v.clamp(low, 1.0));
        let limit = |name: &str, own: usize, most: usize| {
            w.limits
                .get(name)
                .map_or(own, |v| *v.clamp(&(own / 4), &most))
        };
        let patterns = |list: &[Value]| {
            list.iter()
                .filter_map(|v| Pattern::parse(v.as_str()?))
                .collect()
        };
        Ok(Self {
            sure: mark("sure", own.sure, 0.9),
            ask: mark("ask", own.ask, 0.25),
            faint: mark("faint", own.faint, 0.02),
            max_visits: limit("visits", own.max_visits, 20_000),
            max_listed: limit("listed", own.max_listed, 20_000),
            max_games: limit("games", own.max_games, 10_000),
            max_top: limit("top", own.max_top, 2_000),
            max_deep: limit("deep", own.max_deep, 1_000),
            places: w.places.iter().filter_map(Place::parse).collect(),
            skip: patterns(&w.skip),
            ask_about: patterns(&w.ask),
            off: w.off,
        })
    }

    pub(crate) fn is_on(&self, rule: &str) -> bool {
        debug_assert!(CAN_BE_OFF.contains(&rule), "{rule}");
        !(CAN_BE_OFF.contains(&rule) && self.off.iter().any(|o| o == rule))
    }

    /// Whether the model says to leave this folder alone. The caller asks only about what
    /// the catalogue does not know.
    pub(crate) fn skips(&self, cp: &CanonicalPath) -> bool {
        self.skip.iter().any(|p| p.matches(cp))
    }

    /// Whether the model wants this folder asked about, whatever score it gets. `guard` is
    /// what stopped it.
    pub(crate) fn asks_about(&self, cp: &CanonicalPath, guard: Option<&str>) -> bool {
        guard.is_none_or(|g| GIVE_WAY.contains(&g)) && self.ask_about.iter().any(|p| p.matches(cp))
    }

    pub(crate) fn places_on(&self, os_kind: u8) -> impl Iterator<Item = &Place> {
        self.places.iter().filter(move |p| p.is_on(os_kind))
    }
}

// ---- places

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Holds {
    /// Saves, a folder per game: the walk judges what is inside.
    #[default]
    Saves,
    /// One game's saves: the folder itself is judged.
    OneGame,
    /// Anything: only what the catalogue lists is looked at.
    Listed,
    /// Games, an install per folder.
    Games,
    /// Anything, installs among it: only the ones the catalogue knows by name.
    KnownGames,
    /// Wine prefixes.
    Prefixes,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    at: String,
    /// `windows` goes for the Wine prefixes too. None is every system.
    #[serde(default)]
    os: Vec<String>,
    #[serde(default)]
    pub(crate) holds: Holds,
    /// The root the model should take it for: `Application Data` is an `<appdata>`.
    #[serde(default)]
    called: Option<String>,
}

/// The folders each name at the start of a place stands for on this machine.
pub(crate) type Bases = Vec<(&'static str, Vec<PathBuf>)>;

impl Place {
    fn parse(v: &Value) -> Option<Self> {
        let mut place: Self = serde_json::from_value(v.clone()).ok()?;
        place.at = place.at.replace('\\', "/");
        let (_, rest) = split_root(&place.at)?;
        let steps: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        let climbs = steps.iter().any(|s| matches!(*s, "." | ".." | "**"));
        // `<home>/*` is the whole home by another name.
        let anything_first = steps.first().is_some_and(|s| !says_something(s));
        let known_name = match (&place.called, place.holds) {
            (None, _) => true,
            // It names what is around the saves, and here there is nothing around.
            (Some(_), Holds::OneGame) => false,
            (Some(_), _) => place.called().is_some(),
        };
        (!climbs && !anything_first && known_name).then_some(place)
    }

    fn is_on(&self, os_kind: u8) -> bool {
        let name = match os_kind {
            OS_WINDOWS => "windows",
            OS_LINUX => "linux",
            OS_MACOS => "macos",
            _ => return false,
        };
        self.os.is_empty() || self.os.iter().any(|o| o == name)
    }

    pub(crate) fn called(&self) -> Option<&'static str> {
        let name = self.called.as_deref()?;
        ROOT_NAMES.into_iter().find(|r| *r == name)
    }

    /// The folders it is on this disk, with whether each is too wide to wander through: one
    /// of the bases, or a folder that has one inside.
    pub(crate) fn folders(&self, bases: &Bases, most: usize) -> Vec<(PathBuf, bool)> {
        let Some((root, rest)) = split_root(&self.at) else {
            return Vec::new();
        };
        let mut at: Vec<PathBuf> = bases
            .iter()
            .filter(|(name, _)| *name == root)
            .flat_map(|(_, dirs)| dirs.clone())
            .collect();
        for step in rest.split('/').filter(|s| !s.is_empty()) {
            at = at
                .into_iter()
                .flat_map(|dir| match step.contains(['*', '?']) {
                    false => vec![dir.join(step)],
                    true => children_like(&dir, step),
                })
                .take(most)
                .collect();
        }
        at.into_iter()
            .filter(|dir| dir.is_dir())
            .map(|dir| {
                let mut all = bases.iter().flat_map(|(_, dirs)| dirs);
                let wide = all.any(|base| base.starts_with(&dir));
                (dir, wide)
            })
            .collect()
    }
}

fn children_like(dir: &std::path::Path, pattern: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| glob_match(pattern, &e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

// ---- patterns

/// Folders by the root they are under and the names on the way down: `*` and `?` inside a
/// name, `**` for any number of folders. `<any>` is every root.
#[derive(Debug, Clone)]
struct Pattern {
    root: String,
    names: Vec<String>,
}

impl Pattern {
    fn parse(text: &str) -> Option<Self> {
        let text = text.replace('\\', "/");
        let (root, rest) = split_root(&text)?;
        let names: Vec<String> = rest
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let known = root == "<any>" || ROOT_NAMES.contains(&root);
        // One with no name in it is everything under a root.
        (known && names.iter().any(|n| says_something(n))).then(|| Self {
            root: root.to_string(),
            names,
        })
    }

    fn matches(&self, cp: &CanonicalPath) -> bool {
        (self.root == "<any>" || ROOT_NAMES[cp.root_kind] == self.root)
            && names_match(&self.names, &cp.raw_segments)
    }
}

fn names_match(pattern: &[String], names: &[String]) -> bool {
    match pattern.split_first() {
        None => names.is_empty(),
        Some((p, rest)) if p == "**" => {
            (0..=names.len()).any(|skipped| names_match(rest, &names[skipped..]))
        }
        Some((p, rest)) => names
            .split_first()
            .is_some_and(|(n, below)| glob_match(p, n) && names_match(rest, below)),
    }
}

/// `<root>/the/rest`, or only `<root>`.
fn split_root(text: &str) -> Option<(&str, &str)> {
    let end = text.strip_prefix('<')?.find('>')? + 2;
    let (root, rest) = text.split_at(end);
    (rest.is_empty() || rest.starts_with('/')).then_some((root, rest))
}

fn says_something(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::super::features::canonicalize_path;
    use super::*;

    fn rules(json: &str) -> Rules {
        Rules::from_json(json.as_bytes()).unwrap()
    }

    #[test]
    fn what_a_model_leaves_out_stays_as_it_was() {
        let (none, own) = (rules("{}"), Rules::default());
        assert_eq!(format!("{none:?}"), format!("{own:?}"));
        let some = rules(r#"{"marks":{"ask":0.4},"limits":{"visits":9000}}"#);
        assert_eq!((some.ask, some.sure), (0.4, own.sure));
        assert_eq!((some.max_visits, some.max_games), (9_000, own.max_games));
    }

    #[test]
    fn a_slip_is_held_within_bounds() {
        let wild = rules(
            r#"{"marks":{"sure":0.1,"ask":-3,"faint":7},"limits":{"visits":0,"deep":99999999}}"#,
        );
        assert_eq!((wild.sure, wild.ask, wild.faint), (0.9, 0.25, 1.0));
        assert_eq!((wild.max_visits, wild.max_deep), (1_000, 1_000));
        assert!(Rules::from_json(b"not json").is_err());
        assert!(Rules::from_json(br#"{"marks":{"ask":"half"}}"#).is_err());
    }

    /// A model for a later Hoard: what this one does not know goes, the rest is used.
    #[test]
    fn a_rule_this_hoard_does_not_know_is_left_out_whole() {
        let r = rules(
            r#"{"novel":{"a":1},"marks":{"novel":0.3},
                "places":[{"at":"<home>/A"},{"at":"<home>/B","unless":"x"},
                          {"at":"<home>/C","holds":"novel"},{"at":"<home>/D","called":"<novel>"},
                          {"at":"<home>/E","holds":"one_game","called":"<appdata>"}],
                "skip":["<any>/**/logs",{"at":"x"},"<novel>/x"],"off":["novel"]}"#,
        );
        let at: Vec<&str> = r.places.iter().map(|p| p.at.as_str()).collect();
        assert_eq!(at, ["<home>/A"]);
        assert_eq!(r.skip.len(), 1);
    }

    #[test]
    fn a_pattern_goes_by_root_and_names() {
        let hit = |pattern: &str, path: &str| {
            Pattern::parse(pattern).is_some_and(|p| p.matches(&canonicalize_path(path)))
        };
        let roaming = r"C:\Users\u\AppData\Roaming";
        let logs = format!(r"{roaming}\Launcher\v2\Logs");
        assert!(hit("<appdata>/launcher/*/logs", &logs));
        assert!(hit("<appdata>/Launcher/**", &logs));
        assert!(hit("<any>/**/logs", &logs));
        assert!(!hit("<appdata>/launcher/logs", &logs));
        assert!(!hit("<localappdata>/launcher/**", &logs));
        // A long appid is `<numid>` in the canonical path. The rule goes by the real one.
        let cloud = "/home/u/.local/share/Steam/userdata/52079950/2371090/remote";
        assert!(hit("<steamcloud>/*/2371090/**", cloud));
        for everything in ["<appdata>/**", "<any>/*/**", "<appdata>", "appdata/x"] {
            assert!(Pattern::parse(everything).is_none(), "{everything}");
        }
    }

    #[test]
    fn a_place_is_found_on_disk_and_a_wide_one_is_told_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home/u");
        for d in ["Lutris/a/saves", "Lutris/b/saves", "Lutris/c", "Documents"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let bases: Bases = vec![
            ("<home>", vec![home.clone()]),
            ("<drive>", vec![tmp.path().to_path_buf()]),
        ];
        let found = |at: &str| {
            let r = rules(&format!(r#"{{"places":[{{"at":"{at}"}}]}}"#));
            let place = r.places_on(OS_LINUX).next();
            place.map_or(Vec::new(), |p| p.folders(&bases, 100))
        };
        let lutris = |x: &str| (home.join("Lutris").join(x).join("saves"), false);
        assert_eq!(found("<home>/Lutris/*/saves"), [lutris("a"), lutris("b")]);
        assert_eq!(found("<home>"), [(home.clone(), true)]);
        assert_eq!(found("<drive>/home"), [(tmp.path().join("home"), true)]);
        for no in [
            "<home>/../x",
            "<home>/*",
            "<home>/**/saves",
            "/etc",
            "<novel>/a",
        ] {
            assert!(found(no).is_empty(), "{no}");
        }
    }

    #[test]
    fn a_guard_is_never_turned_off() {
        let r =
            rules(r#"{"off":["dated_copy","dangerous_sync_root"],"ask":["<appdata>/game/**"]}"#);
        assert!(!r.is_on("dated_copy") && r.is_on("steams_own"));
        let cp = canonicalize_path(r"C:\Users\u\AppData\Roaming\Game\stats");
        assert!(r.asks_about(&cp, None) && r.asks_about(&cp, Some("foreign_content_dir")));
        for guard in [
            "dangerous_sync_root",
            "install_or_prefix_folder",
            "os_internal_dir",
            "wrapper_container_root",
        ] {
            assert!(!r.asks_about(&cp, Some(guard)), "{guard}");
        }
    }
}
