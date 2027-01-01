//! AI-guided save-folder explorer: walks the usual save roots of this machine with the
//! triage model and returns what it would track, review or leave alone.
//!
//! Policy:
//! - Minimum effort is never zero: every non-system depth-1 folder under a save root is
//!   inspected before deciding whether to stop or descend.
//! - Deeper levels (depth 2+) are explored only when the model is uncertain (`REVIEW`),
//!   spots a container/save-subdir clue, or sees a catalog ancestor hint.
//! - Dangerous territory (game install directories, top-level Documents) is visible to
//!   the model with a stricter `TRACK` bar so uncertain cases tend to `REVIEW` while
//!   overwhelming save folders can still reach `TRACK`.
//! - Ambiguous non-empty `REVIEW` folders trigger a bounded 4 KB header peek on up to
//!   2 files to measure the cost and signal of inspecting file contents on demand.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;

use super::features::{
    canonicalize_path, ends_with_backup_suffix, enrich_disk_with_peek, is_cache_or_neg_dir,
    is_dangerous_root_canon, scan_disk_features, segment_is_save_named, CanonicalPath,
    CatalogContext, DiskFeatures, PeekIdentity, OS_LINUX, OS_MACOS, OS_WINDOWS, ROOT_APPDATA,
    ROOT_EMUCLOUD, ROOT_GAMEDIR, ROOT_LOCALAPPDATA, ROOT_LOCALLOW, ROOT_MYGAMES, ROOT_NAMES,
    ROOT_SAVEDGAMES, ROOT_STEAMCLOUD,
};
use super::model::{Decision, ExplorerAction, TriageModel, TriageOutput};
use super::rules::{Bases, Holds, Rules};
use crate::retrobat::RetroBat;
use crate::steam_owner::{self, SteamOwner};

// Cycle guard only; depth itself is a soft recommendation inside `decide_descend`.
const SAFETY_MAX_DEPTH: usize = 24;
/// What Steam keeps for itself among the games of its cloud: its settings, screenshots,
/// controller layouts, SteamVR and the notes on games.
const STEAMS_OWN: [&str; 5] = ["7", "760", "241100", "250820", "2371090"];
/// Why a folder is only asked about: the save is loose among the game's own files.
const AMONG_GAME_FILES: &str = "save_among_game_files";

// ---- catalog reference book

#[derive(Debug, Clone, Copy)]
struct GameMeta {
    slug: &'static str,
}

#[derive(Debug, Default)]
pub(crate) struct CatalogBook {
    by_appid: HashMap<u64, GameMeta>,
    by_install_dir: HashMap<String, GameMeta>,
    by_exact_canon: HashMap<String, GameMeta>,
    ancestor_prefixes: HashSet<String>,
    by_gamedir_exact: HashSet<(&'static str, String)>,
    gamedir_ancestors: HashSet<(&'static str, String)>,
    by_name_key: HashMap<String, Option<GameMeta>>,
    /// Titles only (display name, slug, install dirs), `None` when two games share one.
    /// Unlike `by_name_key` it carries no template segments, so a studio name never reads
    /// as a game when the peek resolves a name found inside a file.
    by_title_key: HashMap<String, Option<GameMeta>>,
    by_slug_templates: HashMap<&'static str, Vec<String>>,
    /// Save files a game keeps loose among its own: the folder, under the install, and the
    /// file's name or pattern.
    loose_saves: HashMap<&'static str, Vec<(String, String)>>,
}

enum PeekIdentityVerdict {
    /// An opaque id folder named by a mapping file: proof, and the game's slug.
    Strong(GameMeta),
    /// A generic `name`/`title`/`appid` field: names the folder, proves nothing.
    Weak(GameMeta),
    /// Two or more different games in one folder's files: a launcher library cache or an
    /// install manifest, never one game's save.
    Listing,
    Nothing,
}

#[derive(Debug, Clone)]
struct CatalogMatch {
    slug: String,
    is_exact: bool,
    from_catalog: bool,
    is_strong_catalog: bool,
}

pub(crate) fn norm_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_generic_name_key(k: &str) -> bool {
    k.len() < 3
        || matches!(
            k,
            "save"
                | "saves"
                | "savegame"
                | "savegames"
                | "saved"
                | "savedata"
                | "remote"
                | "data"
                | "game"
                | "games"
                | "config"
                | "settings"
                | "profile"
                | "profiles"
                | "user"
                | "users"
                | "local"
                | "roaming"
                | "documents"
                | "steam"
                | "appdata"
                | "common"
                | "content"
                | "main"
                | "default"
                | "storage"
                | "players"
                | "accounts"
                | "userdata"
        )
}

pub(crate) fn normalize_catalog_template(raw: &str) -> Option<(String, bool)> {
    let mut s = raw.replace('\\', "/");
    while s.ends_with('/') {
        s.pop();
    }
    if s.is_empty() {
        return None;
    }

    // Wildcard globs (`/*`, `/*.sav`) target a directory; concrete filenames target a single file
    // inside a parent that may also hold unrelated game assets.
    let mut parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    let mut saw_glob = false;
    let mut stripped_concrete_file = false;
    while let Some(&last) = parts.last() {
        if last == "*" || last == "**" || last.contains('*') || last.contains('?') {
            saw_glob = true;
            parts.pop();
            continue;
        }
        if let Some((_, ext)) = last.rsplit_once('.') {
            if !ext.is_empty()
                && ext.len() <= 6
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && !last.starts_with('.')
            {
                if !saw_glob {
                    stripped_concrete_file = true;
                }
                parts.pop();
                continue;
            }
        }
        break;
    }
    if parts.is_empty() {
        return None;
    }

    let first = parts[0];
    let (root_tok, rest_start) = match first {
        "<winDocuments>" => {
            if parts
                .get(1)
                .is_some_and(|p| p.eq_ignore_ascii_case("my games"))
            {
                ("<mygames>", 2)
            } else {
                ("<documents>", 1)
            }
        }
        "<winAppData>" => {
            if parts.get(1) == Some(&"..")
                && parts
                    .get(2)
                    .is_some_and(|p| p.eq_ignore_ascii_case("locallow"))
            {
                ("<locallow>", 3)
            } else if parts.get(1) == Some(&"..")
                && parts
                    .get(2)
                    .is_some_and(|p| p.eq_ignore_ascii_case("local"))
            {
                ("<localappdata>", 3)
            } else {
                ("<appdata>", 1)
            }
        }
        "<winLocalAppData>" => {
            if parts.get(1) == Some(&"..")
                && parts
                    .get(2)
                    .is_some_and(|p| p.eq_ignore_ascii_case("locallow"))
            {
                ("<locallow>", 3)
            } else if parts.get(1) == Some(&"..")
                && parts
                    .get(2)
                    .is_some_and(|p| p.eq_ignore_ascii_case("roaming"))
            {
                ("<appdata>", 3)
            } else {
                ("<localappdata>", 1)
            }
        }
        // `<winLocalAppData>Low` is how a few entries spell it.
        "<winLocalAppDataLow>" | "<winLocalAppData>Low" => ("<locallow>", 1),
        "<winSavedGames>" => ("<savedgames>", 1),
        "<winPublic>" => {
            if parts
                .get(1)
                .is_some_and(|p| p.eq_ignore_ascii_case("documents"))
            {
                ("<publicdocs>", 2)
            } else {
                ("<publicdocs>", 1)
            }
        }
        "<winProgramData>" => ("<programdata>", 1),
        "<xdgData>" => ("<xdgdata>", 1),
        "<xdgConfig>" => ("<xdgconfig>", 1),
        // Read the way a path on disk is. A quarter of the games with a Windows path are
        // listed as `<home>/AppData/LocalLow/...`, and kept as `<home>` they never
        // matched the folder on disk: the walk took them for strangers.
        "<home>" => {
            let cp = canonicalize_path(&parts.join("/"));
            (
                ROOT_NAMES[cp.root_kind],
                parts.len().saturating_sub(cp.segments.len()),
            )
        }
        "<base>" | "<game>" => ("<gamedir>", 1),
        "<root>"
            if parts
                .get(1)
                .is_some_and(|p| p.eq_ignore_ascii_case("userdata")) =>
        {
            ("<steamcloud>", 2)
        }
        "<root>"
            if parts
                .get(1)
                .is_some_and(|p| p.eq_ignore_ascii_case("savegames")) =>
        {
            (UBISOFT, 1)
        }
        _ => return None,
    };

    let mut out = Vec::with_capacity(parts.len());
    out.push(root_tok.to_string());
    for (seg_idx, seg) in parts[rest_start..].iter().enumerate() {
        let low = seg.to_lowercase();
        let norm = match low.as_str() {
            "<storeuserid>" if root_tok == "<steamcloud>" && seg_idx == 0 => "<numid>".to_string(),
            "<storeuserid>" if root_tok == UBISOFT => "<guid>".to_string(),
            "<storeuserid>" | "<osusername>" => "<uid>".to_string(),
            s if s.starts_with('<') && s.ends_with('>') => "<uid>".to_string(),
            s if s.len() >= 15 && s.chars().all(|c| c.is_ascii_digit()) => "<uid>".to_string(),
            s if root_tok == "<steamcloud>"
                && out.len() == 2
                && s.chars().all(|c| c.is_ascii_digit()) =>
            {
                // Keep Steam appid literal in <steamcloud>/<numid>/<appid>/...
                s.to_string()
            }
            s => s.to_string(),
        };
        out.push(norm);
    }
    if out.len() < 2 {
        return None;
    }
    Some((out.join("/"), stripped_concrete_file))
}

/// The folder, under the game's install, and the file name of a save the catalogue knows
/// there: `<base>/SaveFile.gwsave`, `<base>/LUNACID_Data/SAVE_*.MIDNIGHT`. The walk never
/// looks at a whole install, passes over its bulky data, and takes a folder full of the
/// game's own files for just that (Duke Nukem 3D's `gameroot`).
fn loose_save(item: &hoard_manifest::ludusavi::LudusaviSavePath) -> Option<(String, String)> {
    if !item.tags.contains(&"save") {
        return None;
    }
    let path = item.path.replace('\\', "/");
    let path = path.strip_prefix("<base>/")?;
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let dir = dir.strip_suffix("**").unwrap_or(dir).trim_end_matches('/');
    let names_a_file = file
        .rsplit_once('.')
        .is_some_and(|(stem, ext)| ext != "*" && !(stem.is_empty() || ext.is_empty()));
    (names_a_file && !dir.contains(['<', '*', '?'])).then(|| (dir.to_string(), file.to_string()))
}

/// Where the Ubisoft launcher keeps every game's saves, wherever it is installed:
/// `<ubisoft>/savegames/<guid>/<game id>`.
const UBISOFT: &str = "<ubisoft>";

fn canonical_lookup_key(cp: &CanonicalPath, install_rel: Option<&str>) -> String {
    if let Some(rel) = install_rel {
        return format!("<gamedir>/{rel}");
    }
    if let Some(i) = cp
        .segments
        .iter()
        .position(|s| s == "ubisoft game launcher")
    {
        let mut key = UBISOFT.to_string();
        for (n, seg) in cp.segments[i + 1..].iter().enumerate() {
            key.push('/');
            // The game's id is what tells one game from another, and `segments` hides
            // a long one.
            key.push_str(if n == 2 {
                &cp.raw_segments[i + 1 + n]
            } else {
                seg
            });
        }
        return key;
    }
    cp.canonical_str.clone()
}

impl CatalogBook {
    /// Indexes the catalogue hoardd already holds: the downloaded copy, or the one
    /// built into the binary.
    pub(crate) fn from_catalog(os_kind: u8) -> Self {
        let mut book = CatalogBook::default();
        // The games with a folder of their own inside each listed one, three at most.
        let mut inside: HashMap<String, Vec<&'static str>> = HashMap::new();

        for e in hoard_manifest::ludusavi::catalog() {
            let meta = GameMeta { slug: e.slug };

            for aid in e.steam_app_id.iter().chain(e.steam_extra_ids) {
                book.by_appid.entry(*aid).or_insert(meta);
            }
            for idir in e.install_dirs {
                let k = idir.trim().to_lowercase();
                if !k.is_empty() {
                    book.by_install_dir.entry(k).or_insert(meta);
                }
            }
            for raw in [e.display_name, e.slug]
                .into_iter()
                .chain(e.install_dirs.iter().copied())
            {
                let k = norm_key(raw);
                if k.len() < 4 || is_generic_name_key(&k) {
                    continue;
                }
                match book.by_title_key.get(&k) {
                    None => {
                        book.by_title_key.insert(k, Some(meta));
                    }
                    Some(Some(m)) if m.slug != meta.slug => {
                        book.by_title_key.insert(k, None);
                    }
                    _ => {}
                }
            }

            let insert_name =
                |map: &mut HashMap<String, Option<GameMeta>>, raw_name: &str, m: &GameMeta| {
                    let k = norm_key(raw_name);
                    if is_generic_name_key(&k) {
                        return;
                    }
                    map.entry(k)
                        .and_modify(|slot| {
                            if let Some(existing) = slot {
                                if existing.slug != m.slug {
                                    *slot = None;
                                }
                            }
                        })
                        .or_insert(Some(*m));
                };

            insert_name(&mut book.by_name_key, e.slug, &meta);
            insert_name(&mut book.by_name_key, e.display_name, &meta);

            // On Linux, Proton/Wine games use Windows paths, so load both Windows and Linux paths.
            let mut path_lists = Vec::new();
            match os_kind {
                OS_WINDOWS => path_lists.push(e.paths.windows),
                OS_LINUX => {
                    path_lists.push(e.paths.linux);
                    path_lists.push(e.paths.windows);
                }
                OS_MACOS => path_lists.push(e.paths.mac),
                _ => {
                    path_lists.push(e.paths.windows);
                    path_lists.push(e.paths.linux);
                }
            }

            for list in path_lists {
                for item in list {
                    if let Some(loose) = loose_save(item) {
                        let known = book.loose_saves.entry(meta.slug).or_default();
                        if !known.contains(&loose) {
                            known.push(loose);
                        }
                    }
                    let Some((canon, is_single_file)) = normalize_catalog_template(item.path)
                    else {
                        continue;
                    };
                    if !is_single_file {
                        let tlist = book.by_slug_templates.entry(meta.slug).or_default();
                        if !tlist.contains(&canon) {
                            tlist.push(canon.clone());
                        }
                    }
                    let segs: Vec<&str> = canon.split('/').collect();
                    if canon.starts_with("<gamedir>/") {
                        // Game-relative templates must stay scoped to their own slug so
                        // `<gamedir>/game` from one title never flags another title's assets dir.
                        if !is_single_file {
                            book.by_gamedir_exact.insert((meta.slug, canon.clone()));
                        }
                        for end in 2..segs.len() {
                            book.gamedir_ancestors
                                .insert((meta.slug, segs[..end].join("/")));
                        }
                        continue;
                    }

                    if !is_single_file {
                        book.by_exact_canon.entry(canon.clone()).or_insert(meta);
                    }

                    // Register ancestor prefixes so the explorer knows a deeper catalog save exists.
                    for end in 2..segs.len() {
                        let games = inside.entry(segs[..end].join("/")).or_default();
                        if games.len() < 3 && !games.contains(&meta.slug) {
                            games.push(meta.slug);
                        }
                    }
                    // Also index non-generic segments under the root if unique.
                    for seg in segs.iter().skip(1) {
                        if !seg.starts_with('<') {
                            insert_name(&mut book.by_name_key, seg, &meta);
                        }
                    }
                }
            }
        }

        // `~/.config/unity3d` is listed for one game's `*.es3`, and a thousand others save
        // in there. Where two more games do, the folder is nobody's save.
        book.by_exact_canon.retain(|folder, game| {
            inside
                .get(folder)
                .is_none_or(|games| games.iter().filter(|g| **g != game.slug).count() < 2)
        });
        book.ancestor_prefixes = inside.into_keys().collect();
        book
    }

    fn is_ancestor(&self, lookup_key: &str, context_game: Option<&GameMeta>) -> bool {
        if lookup_key.starts_with("<gamedir>/") {
            return context_game.is_some_and(|m| {
                self.gamedir_ancestors
                    .contains(&(m.slug, lookup_key.to_string()))
            });
        }
        self.ancestor_prefixes.contains(lookup_key)
    }

    /// The catalogue lists this folder as a save.
    fn is_listed(&self, lookup_key: &str, context_game: Option<&GameMeta>) -> bool {
        if lookup_key.starts_with("<gamedir>/") {
            return context_game.is_some_and(|m| {
                self.by_gamedir_exact
                    .contains(&(m.slug, lookup_key.to_string()))
            });
        }
        self.by_exact_canon.contains_key(lookup_key)
    }

    fn title_match(&self, raw: &str, allow_spans: bool) -> Option<GameMeta> {
        let full = norm_key(raw);
        if full.len() >= 4 {
            if let Some(Some(m)) = self.by_title_key.get(&full) {
                return Some(*m);
            }
        }
        if !allow_spans {
            return None;
        }
        // `Xbox Hollow Knight` -> `Hollow Knight`: the longest run of words that is a title.
        let words: Vec<String> = raw
            .split(|c: char| !c.is_alphanumeric())
            .map(norm_key)
            .filter(|w| !w.is_empty())
            .collect();
        let n = words.len();
        for len in (1..n).rev() {
            for st in 0..=n - len {
                let k: String = words[st..st + len].concat();
                if k.len() < 6 || is_generic_name_key(&k) {
                    continue;
                }
                if let Some(Some(m)) = self.by_title_key.get(&k) {
                    return Some(*m);
                }
            }
        }
        None
    }

    fn resolve_identity(&self, id: &PeekIdentity) -> PeekIdentityVerdict {
        let mut strong: Vec<GameMeta> = Vec::new();
        let mut weak: Vec<GameMeta> = Vec::new();
        for t in &id.mapped {
            if let Some(m) = self.title_match(t, true) {
                strong.push(m);
            }
        }
        for t in &id.fields {
            // A one-word `name` such as `python` or `Edge` is everywhere; only a distinctive
            // full title may name a folder.
            let distinctive = norm_key(t).len() >= 8 || t.split_whitespace().count() >= 2;
            if distinctive {
                if let Some(m) = self.title_match(t, false) {
                    weak.push(m);
                }
            }
        }
        for aid in &id.appids {
            if let Some(m) = self.by_appid.get(aid) {
                weak.push(*m);
            }
        }
        let slugs: HashSet<&str> = strong.iter().chain(weak.iter()).map(|m| m.slug).collect();
        if slugs.len() >= 2 {
            return PeekIdentityVerdict::Listing;
        }
        if let Some(m) = strong.into_iter().next() {
            return PeekIdentityVerdict::Strong(m);
        }
        if let Some(m) = weak.into_iter().next() {
            return PeekIdentityVerdict::Weak(m);
        }
        PeekIdentityVerdict::Nothing
    }

    fn lookup(
        &self,
        cp: &CanonicalPath,
        lookup_key: &str,
        context_appid: Option<u64>,
        context_game: Option<&GameMeta>,
    ) -> CatalogMatch {
        if lookup_key.starts_with("<gamedir>/") {
            if let Some(meta) = context_game {
                let exact = self
                    .by_gamedir_exact
                    .contains(&(meta.slug, lookup_key.to_string()));
                return CatalogMatch {
                    slug: meta.slug.to_string(),
                    is_exact: exact,
                    from_catalog: true,
                    is_strong_catalog: true,
                };
            }
        }
        if let Some(meta) = self.by_exact_canon.get(lookup_key) {
            return CatalogMatch {
                slug: meta.slug.to_string(),
                is_exact: true,
                from_catalog: true,
                is_strong_catalog: true,
            };
        }
        // Check Steam Cloud appid at position 1 (supports 2-3 digit Valve appids like 550 L4D2, 400 Portal)
        // and 4-8 digit appids inside wrapper paths.
        if cp.root_kind == ROOT_STEAMCLOUD {
            if let Some(seg) = cp.raw_segments.get(1) {
                if seg.len() >= 2 && seg.len() <= 8 && seg.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(aid) = seg.parse::<u64>() {
                        if let Some(meta) = self.by_appid.get(&aid) {
                            return CatalogMatch {
                                slug: meta.slug.to_string(),
                                is_exact: false,
                                from_catalog: true,
                                is_strong_catalog: true,
                            };
                        }
                    }
                }
            }
        }
        for seg in &cp.raw_segments {
            if seg.len() >= 4 && seg.len() <= 8 && seg.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(aid) = seg.parse::<u64>() {
                    if let Some(meta) = self.by_appid.get(&aid) {
                        return CatalogMatch {
                            slug: meta.slug.to_string(),
                            is_exact: false,
                            from_catalog: true,
                            is_strong_catalog: true,
                        };
                    }
                }
            }
        }
        if let Some(aid) = context_appid {
            if let Some(meta) = self.by_appid.get(&aid) {
                return CatalogMatch {
                    slug: meta.slug.to_string(),
                    is_exact: false,
                    from_catalog: true,
                    is_strong_catalog: true,
                };
            }
        }
        if let Some(meta) = context_game {
            return CatalogMatch {
                slug: meta.slug.to_string(),
                is_exact: false,
                from_catalog: true,
                is_strong_catalog: true,
            };
        }
        // Reverse scan of segments against unique catalog names/aliases (weak hint only).
        for seg in cp.raw_segments.iter().rev() {
            let k = norm_key(seg);
            if let Some(Some(meta)) = self.by_name_key.get(&k) {
                return CatalogMatch {
                    slug: meta.slug.to_string(),
                    is_exact: false,
                    from_catalog: true,
                    is_strong_catalog: false,
                };
            }
        }

        let derived = derive_slug_from_canon(cp);
        CatalogMatch {
            slug: derived,
            is_exact: false,
            from_catalog: false,
            is_strong_catalog: false,
        }
    }
}

fn derive_slug_from_canon(cp: &CanonicalPath) -> String {
    title_index(cp)
        .map(|i| cp.segments[i].clone())
        .unwrap_or_else(|| UNNAMED.to_string())
}

// ---- names for what the catalogue does not know

/// The slug of a finding nothing up its path names. It never tracks on its own.
pub(crate) const UNNAMED: &str = "unknown";

/// Folders that say where a save sits, never whose it is.
const PLACE_WORDS: &[&str] = &[
    "data",
    "userdata",
    "user",
    "users",
    "player",
    "players",
    "profiles",
    "local",
    "content",
    "files",
    "storage",
    "main",
    "config",
    "settings",
    "cache",
    "backup",
    "backups",
    "default",
    "common",
    "game",
    "games",
    "steam",
    "saved",
    "remote",
    "autosave",
    "slots",
    "account",
    "accounts",
    "persistent",
    "shared",
    "global",
];

/// The folder an unlisted finding is named after: the nearest one up its path that
/// reads as a title. On a Windows PC in Dec 2026 the leaf was the name and a game that
/// keeps `larp\data\7952987A\saves\<user>\<guid>\Player~333dc56d\v7` came out as three
/// games, `v7`, `v1` and `v110`.
fn title_index(cp: &CanonicalPath) -> Option<usize> {
    cp.segments.iter().rposition(|s| reads_as_title(s))
}

/// Whether a folder name reads as a title rather than a place, an id, a version or a
/// container the game keys by hash. Every word of it has to be one of those for it
/// not to be a title, so `user_1234` and `Player~333dc56d` are not and `Anno 1800` is.
fn reads_as_title(seg: &str) -> bool {
    if seg.starts_with('<') || seg.contains('~') || segment_is_save_named(seg) {
        return false;
    }
    seg.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|w| !PLACE_WORDS.contains(&w) && !is_version_name(w) && !is_id_word(w))
}

/// `v7`, `v110`, `r2`, `1.0.3`: one version of a save, renamed the next time it is
/// written, so never the folder a save is kept by.
fn is_version_name(seg: &str) -> bool {
    let rest = ["version", "ver", "v", "r"]
        .iter()
        .find_map(|p| seg.strip_prefix(p))
        .filter(|r| !r.is_empty())
        .unwrap_or(seg);
    let shaped = rest
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'.' || b == b'_');
    let digits = rest.bytes().any(|b| b.is_ascii_digit());
    shaped && digits && (rest.len() < seg.len() || rest.contains('.'))
}

/// `4553`, `0009000000000001`, `7952987a`: numbers and hex with a digit in them.
fn is_id_word(w: &str) -> bool {
    w.bytes().all(|b| b.is_ascii_digit())
        || (w.len() >= 3
            && w.bytes().all(|b| b.is_ascii_hexdigit())
            && w.bytes().any(|b| b.is_ascii_digit()))
}

/// The title the finding goes by, in the folder's own spelling. `None` for a catalogue
/// game (its title is the catalogue's) and for one nothing up its path names.
pub(crate) fn title_of(f: &ExploreFinding) -> Option<String> {
    if f.from_catalog {
        return None;
    }
    let cp = canonicalize_path(&f.virtual_path);
    title_index(&cp).and_then(|i| cp.raw_segments.get(i).cloned())
}

/// Where the title folder of an unlisted finding is on disk: the path cut back to it.
fn title_dir(f: &ExploreFinding) -> Option<PathBuf> {
    let cp = canonicalize_path(&f.virtual_path);
    let i = title_index(&cp)?;
    let up = cp.segments.len().checked_sub(i + 1)?;
    let mut dir = f.path.clone();
    for _ in 0..up {
        dir = dir.parent()?.to_path_buf();
    }
    Some(dir)
}

/// Settles the findings the catalogue does not name, before the nested pass:
///
/// - With no title anywhere up the path there is nothing to call it, so it waits for a
///   person in REVIEW (`Goldberg UplayEmu Saves\4553`).
/// - The pieces under one title folder are one game kept in one folder, the nearest
///   one holding them all. Three pieces as three slots would back up a version folder
///   that is gone by the next save.
/// - A lone piece kept in a version folder moves up to the folder that outlives it.
///
/// Never up to the title folder itself: inside an install folder that is the game's
/// whole install. The pieces then stay apart, each out of its version folder, one
/// game with its slots.
fn settle_unlisted(findings: &mut Vec<ExploreFinding>) {
    for f in findings.iter_mut().filter(|f| !f.from_catalog) {
        if f.slug == UNNAMED && f.decision == Decision::Track {
            f.decision = Decision::Review;
        }
    }

    let mut groups: Vec<(PathBuf, Vec<usize>)> = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        if f.from_catalog
            || f.slug == UNNAMED
            || !matches!(f.decision, Decision::Track | Decision::Review)
        {
            continue;
        }
        let Some(dir) = title_dir(f) else { continue };
        if dir == f.path {
            continue;
        }
        match groups.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, list)) => list.push(i),
            None => groups.push((dir, vec![i])),
        }
    }

    let mut gone: HashSet<usize> = HashSet::new();
    let mut merged: Vec<ExploreFinding> = Vec::new();
    for (dir, list) in groups {
        let plan: Vec<(PathBuf, Vec<usize>)> = match keeping_folder(findings, &list, &dir) {
            Some(common) => vec![(common, list)],
            None => list
                .iter()
                .filter_map(|&i| keeping_folder(findings, &[i], &dir).map(|c| (c, vec![i])))
                .collect(),
        };
        for (common, list) in plan {
            if list.len() == 1 && common == findings[list[0]].path {
                continue;
            }
            merged.push(merge_pieces(findings, &list, common));
            gone.extend(list.iter().copied());
        }
    }
    if gone.is_empty() {
        return;
    }
    let mut idx = 0usize;
    findings.retain(|_| {
        let keep = !gone.contains(&idx);
        idx += 1;
        keep
    });
    findings.extend(merged);
}

// ---- profile folders

/// A dashed GUID or a Steam64 id: the shapes a game names a player's profile by.
/// Console emulators key their saves by title and user numbers instead, which is why
/// a chain of plain numbers alone is not a profile.
fn is_profile_key(seg: &str) -> bool {
    let s = seg.trim_start_matches('{').trim_end_matches('}');
    let guid = s.len() == 36
        && s.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    let steam64 =
        s.len() == 17 && s.starts_with("7656119") && s.bytes().all(|b| b.is_ascii_digit());
    guid || steam64
}

/// Nothing in here but folders named by a player's id: whatever there is to judge is one
/// level down. `Saved Games/Surviving Mars Relaunched` scored 0.866 against a bar of
/// 0.881, so the walk stopped at it, and the folder inside with 278 MB of saves, a clear
/// TRACK, was never looked at (a Windows PC, Dec 2026).
///
/// A game's own backups are kept per player too: STALKER 2 has five dated copies in
/// `Saved/Backups/<steam id>`, and each would be one more folder of the same game.
fn holds_only_players(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    if ends_with_backup_suffix(&name) || is_cache_or_neg_dir(&name) {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut any = false;
    for e in entries.flatten() {
        let folder = e.file_type().is_ok_and(|t| t.is_dir());
        if !folder || !is_profile_key(&e.file_name().to_string_lossy()) {
            return false;
        }
        any = true;
    }
    any
}

/// The save folder a finding is kept one or more profile ids below, when everything
/// between the two is an id and one of them is a profile key. A folder that holds nothing
/// but players is that folder too, whatever its name: `Surviving Mars Relaunched`.
fn profiles_root(f: &ExploreFinding) -> Option<PathBuf> {
    let mut chain: Vec<String> = Vec::new();
    for (up, dir) in f.path.ancestors().enumerate().take(4) {
        let name = dir.file_name()?.to_string_lossy().to_lowercase();
        let id = is_profile_key(&name) || is_id_word(&name.replace('-', ""));
        if up > 0 && (segment_is_save_named(&name) || !id && holds_only_players(dir)) {
            return chain
                .iter()
                .any(|s| is_profile_key(s))
                .then(|| dir.to_path_buf());
        }
        if !id {
            return None;
        }
        chain.push(name);
    }
    None
}

/// Keeps a save made per profile from its save folder. A folder tracked one profile
/// deep never backs up the next profile the game makes beside it, and moving the
/// save up later would leave its old copies one level off. On a Windows PC in Dec
/// 2026 the walk kept `larp\data\7952987A\saves\0009000000000001\<guid>`, where
/// the user's hoardd keeps `saves`.
fn lift_out_of_profiles(findings: &mut Vec<ExploreFinding>) {
    let mut groups: Vec<(PathBuf, Vec<usize>)> = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        if !matches!(f.decision, Decision::Track | Decision::Review) {
            continue;
        }
        let Some(root) = profiles_root(f) else {
            continue;
        };
        let cp = canonicalize_path(&virtual_parent(&findings[i], &root));
        if is_dangerous_root_canon(&cp) || title_index(&cp).is_none() {
            continue;
        }
        match groups.iter_mut().find(|(d, _)| *d == root) {
            Some((_, list)) => list.push(i),
            None => groups.push((root, vec![i])),
        }
    }
    groups.retain(|(_, list)| {
        list.iter()
            .all(|&i| findings[i].slug == findings[list[0]].slug)
    });
    if groups.is_empty() {
        return;
    }
    let mut gone: HashSet<usize> = HashSet::new();
    let mut lifted: Vec<ExploreFinding> = Vec::new();
    for (root, mut list) in groups {
        // The walk may have kept the save folder too: one folder, one finding.
        list.extend((0..findings.len()).filter(|&i| findings[i].path == root));
        lifted.push(merge_pieces(findings, &list, root));
        gone.extend(list);
    }
    let mut idx = 0usize;
    findings.retain(|_| {
        let keep = !gone.contains(&idx);
        idx += 1;
        keep
    });
    findings.extend(lifted);
}

/// The nearest folder holding every piece, out of any version folder, and strictly
/// below the title folder. `None` when only the title folder holds them all.
fn keeping_folder(findings: &[ExploreFinding], list: &[usize], dir: &Path) -> Option<PathBuf> {
    let mut common = findings[*list.first()?].path.clone();
    for &i in &list[1..] {
        while !findings[i].path.starts_with(&common) {
            common = common.parent()?.to_path_buf();
        }
    }
    while common
        .file_name()
        .is_some_and(|n| is_version_name(&n.to_string_lossy().to_lowercase()))
    {
        match common.parent() {
            Some(up) if up.starts_with(dir) && up != dir => common = up.to_path_buf(),
            _ => break,
        }
    }
    (common != dir && common.starts_with(dir)).then_some(common)
}

/// How the model reads `dir`, a folder `f` is in: the finding's own virtual path cut to it.
/// The path on disk will not do, it may not say the folder is `Documents`.
fn virtual_parent(f: &ExploreFinding, dir: &Path) -> String {
    let up = f.path.components().count() - dir.components().count();
    let mut path = f.virtual_path.as_str();
    for _ in 0..up {
        path = path.rsplit_once(['/', '\\']).map_or("", |(head, _)| head);
    }
    path.to_string()
}

/// One finding standing for the pieces, at `common`: the best piece's verdict, a
/// TRACK if any piece was one, and the folder's own size.
fn merge_pieces(findings: &[ExploreFinding], list: &[usize], common: PathBuf) -> ExploreFinding {
    let best = *list
        .iter()
        .min_by(|a, b| {
            let (fa, fb) = (&findings[**a], &findings[**b]);
            let rank = |f: &ExploreFinding| (f.decision != Decision::Track) as u8;
            rank(fa).cmp(&rank(fb)).then_with(|| {
                fb.p_full
                    .unwrap_or(fb.p_route)
                    .total_cmp(&fa.p_full.unwrap_or(fa.p_route))
            })
        })
        .expect("a group has a piece");
    let mut one = findings[best].clone();
    let popped = one.path.components().count() - common.components().count();
    one.depth = one.depth.saturating_sub(popped);
    one.virtual_path = virtual_parent(&one, &common);
    one.canonical_path = canonicalize_path(&one.virtual_path).canonical_str;
    one.path = common;
    if let Some(disk) = scan_disk_features(&one.path, 0) {
        one.files = disk.files;
        one.subdirs = disk.subdirs;
        one.total_bytes = disk.total_bytes;
        one.leaf_is_save_named = disk.leaf_is_save_named;
    }
    one
}

// ---- root discovery (Linux / Windows / macOS)

#[derive(Debug, Clone)]
struct ExploreRoot {
    path: PathBuf,
    dangerous: bool,
    context_appid: Option<u64>,
    context_game: Option<GameMeta>,
    install_root: Option<PathBuf>,
    /// The catalogue's name for this folder when its path does not say it: `Documents`
    /// moved to `D:\Papers` is still `<documents>`.
    alias: Option<&'static str>,
    /// Somebody's whole home or a system folder: only what the catalogue lists there is
    /// looked at.
    listed_only: bool,
    /// The one folder in it to look at, when it is there only to be the way to it.
    only: Option<std::ffi::OsString>,
}

impl ExploreRoot {
    fn at(path: PathBuf) -> Self {
        Self {
            path,
            dangerous: false,
            context_appid: None,
            context_game: None,
            install_root: None,
            alias: None,
            listed_only: false,
            only: None,
        }
    }

    fn listed_only(path: PathBuf) -> Self {
        Self {
            dangerous: true,
            listed_only: true,
            ..Self::at(path)
        }
    }

    /// A game's own folder.
    fn install(path: PathBuf, game: Option<GameMeta>) -> Self {
        Self {
            dangerous: true,
            context_game: game,
            install_root: Some(path.clone()),
            ..Self::at(path)
        }
    }

    fn called(self, alias: &'static str) -> Self {
        Self {
            alias: Some(alias),
            ..self
        }
    }
}

fn parse_steam_library_paths(vdf_path: &Path) -> Vec<PathBuf> {
    let Ok(txt) = fs::read_to_string(vdf_path) else {
        return Vec::new();
    };
    let mut libs = Vec::new();
    for line in txt.lines() {
        let trimmed = line.trim();
        let parts: Vec<&str> = trimmed.split('"').collect();
        if parts.len() >= 4 && parts[1].eq_ignore_ascii_case("path") {
            let p = PathBuf::from(parts[3].replace("\\\\", "\\"));
            if p.is_dir() && !libs.contains(&p) {
                libs.push(p);
            }
        }
    }
    libs
}

fn push_if_dir(roots: &mut Vec<ExploreRoot>, seen: &mut HashSet<PathBuf>, r: ExploreRoot) {
    if !r.path.is_dir() {
        return;
    }
    let key = fs::canonicalize(&r.path).unwrap_or_else(|_| r.path.clone());
    if seen.insert(key) {
        roots.push(r);
    }
}

/// Where Windows and its stores keep things on this PC. Asked of the same code the
/// detector uses: the walk used to guess them, and never saw a `Documents` moved to
/// OneDrive or to another disk, nor a Steam outside `Program Files` (Dec 2026).
#[derive(Debug, Default)]
struct WindowsPlaces {
    home: Option<PathBuf>,
    roaming: Option<PathBuf>,
    local: Option<PathBuf>,
    documents: Vec<PathBuf>,
    saved_games: Vec<PathBuf>,
    /// `ProgramData` and the public profile.
    shared: Vec<PathBuf>,
    steam: Vec<PathBuf>,
    ubisoft: Vec<PathBuf>,
    /// This PC's own fixed disks.
    disks: Vec<PathBuf>,
}

impl WindowsPlaces {
    fn of_this_pc() -> Self {
        let os = crate::manifest::Os::Windows;
        let known = |template| crate::pathexpand::expand_path(template, os);
        let var = |name| env::var_os(name).map(PathBuf::from);
        Self {
            home: var("USERPROFILE"),
            roaming: var("APPDATA"),
            local: var("LOCALAPPDATA"),
            documents: known("<winDocuments>"),
            saved_games: known("<winSavedGames>"),
            shared: [known("<winProgramData>"), known("<winPublic>/Documents")].concat(),
            steam: crate::steam::detect_steam_libraries(os),
            ubisoft: crate::roots::other_store_roots(os),
            disks: crate::roots::internal_drive_roots(os),
        }
    }

    /// What each root a model can name is on this PC.
    fn bases(&self) -> Bases {
        let one = |dir: &Option<PathBuf>| dir.iter().cloned().collect();
        let programs = ["ProgramFiles", "ProgramFiles(x86)"];
        let data = |d: &&PathBuf| !d.ends_with("Documents");
        vec![
            ("<home>", one(&self.home)),
            ("<documents>", self.documents.clone()),
            ("<savedgames>", self.saved_games.clone()),
            ("<appdata>", one(&self.roaming)),
            ("<localappdata>", one(&self.local)),
            (
                "<locallow>",
                one(&self.home.as_ref().map(|h| h.join("AppData/LocalLow"))),
            ),
            (
                "<programdata>",
                self.shared.iter().filter(data).cloned().collect(),
            ),
            (
                "<progfiles>",
                programs
                    .iter()
                    .filter_map(env::var_os)
                    .map(PathBuf::from)
                    .collect(),
            ),
            ("<steam>", self.steam.clone()),
            ("<drive>", own_disks(OS_WINDOWS, &self.disks)),
        ]
    }

    /// `Documents` can be anywhere, a whole disk, the home or an office server included.
    /// Those are not for wandering through.
    fn is_plain_folder(&self, dir: &Path) -> bool {
        let low = |p: &Path| p.to_string_lossy().to_lowercase();
        let on_our_disks = self.disks.iter().any(|d| low(dir).starts_with(&low(d)));
        let holds_the_home = self.home.as_ref().is_some_and(|h| h.starts_with(dir));
        on_our_disks && !holds_the_home && !self.disks.iter().any(|d| d == dir)
    }
}

fn add_windows_roots(
    at: &WindowsPlaces,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for dir in &at.saved_games {
        push_if_dir(
            roots,
            seen,
            ExploreRoot::at(dir.clone()).called("<savedgames>"),
        );
    }
    for dir in &at.documents {
        push_if_dir(
            roots,
            seen,
            ExploreRoot::at(dir.join("My Games")).called("<mygames>"),
        );
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                dangerous: true,
                listed_only: !at.is_plain_folder(dir),
                ..ExploreRoot::at(dir.clone()).called("<documents>")
            },
        );
    }
    if let Some(home) = &at.home {
        add_windows_profile_roots(home, book, roots, seen);
    }
    for dir in at.roaming.iter().chain(&at.local) {
        push_if_dir(roots, seen, ExploreRoot::at(dir.clone()));
    }
    for account in crate::steam::steam_user_dirs(&at.steam).unwrap_or_default() {
        push_if_dir(roots, seen, ExploreRoot::at(account));
    }
    for launcher in &at.ubisoft {
        push_if_dir(roots, seen, ExploreRoot::at(launcher.join("savegames")));
    }
    for library in &at.steam {
        let Ok(rd) = fs::read_dir(library.join("steamapps").join("common")) else {
            continue;
        };
        for e in rd.flatten().take(rules.max_games) {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let name = e.file_name().to_string_lossy().to_lowercase();
                let meta = book.by_install_dir.get(&name).cloned();
                push_if_dir(roots, seen, ExploreRoot::install(e.path(), meta));
            }
        }
    }
    add_ruled_places(rules, OS_WINDOWS, &at.bases(), None, book, roots, seen);
    // Copies without Steam keep its layout here, one folder per appid.
    for dir in &at.shared {
        push_if_dir(roots, seen, ExploreRoot::at(dir.join("Steam")));
    }
    for dir in at.shared.iter().chain(&at.home) {
        push_if_dir(roots, seen, ExploreRoot::listed_only(dir.clone()));
    }
}

fn discover_roots(os_kind: u8, book: &CatalogBook, rules: &Rules) -> Vec<ExploreRoot> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    // Asked for only when there is one: finding the libraries and the disks takes a while.
    let ruled = rules.places_on(os_kind).next().is_some();
    if os_kind == OS_WINDOWS {
        add_windows_roots(
            &WindowsPlaces::of_this_pc(),
            book,
            rules,
            &mut roots,
            &mut seen,
        );
    } else if os_kind == OS_LINUX {
        let home = env::var("HOME").ok().map(PathBuf::from);
        if let Some(ref h) = home {
            let xdg_data = env::var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| h.join(".local/share"));
            let xdg_cfg = env::var("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| h.join(".config"));
            let own = [("<xdgdata>", &xdg_data), ("<xdgconfig>", &xdg_cfg)];
            let bases = ruled.then(|| home_bases(os_kind, h, &own));
            add_linux_home_roots(h, xdg_data, xdg_cfg, book, rules, &mut roots, &mut seen);
            if let Some(bases) = bases {
                add_ruled_places(rules, os_kind, &bases, None, book, &mut roots, &mut seen);
            }
            push_if_dir(&mut roots, &mut seen, ExploreRoot::listed_only(h.clone()));
        }
    } else if os_kind == OS_MACOS {
        if let Ok(home) = env::var("HOME") {
            let home = PathBuf::from(home);
            add_macos_home_roots(&home, book, rules, &mut roots, &mut seen);
            if ruled {
                let support = home.join("Library/Application Support");
                let bases = home_bases(os_kind, &home, &[("<macappsupport>", &support)]);
                add_ruled_places(rules, os_kind, &bases, None, book, &mut roots, &mut seen);
            }
            push_if_dir(&mut roots, &mut seen, ExploreRoot::listed_only(home));
        }
    }

    add_drive_game_roots(os_kind, book, rules, &mut roots, &mut seen);
    roots
}

// ---- places a model names

/// This machine's own disks, without the ones that hold another system.
fn own_disks(os_kind: u8, disks: &[PathBuf]) -> Vec<PathBuf> {
    let ours = |d: &&PathBuf| !looks_like_other_system(d, os_kind);
    disks.iter().filter(ours).cloned().collect()
}

/// What each root a model can name is on a Linux or a Mac. `own` are the ones of that
/// system alone.
fn home_bases(os_kind: u8, home: &Path, own: &[(&'static str, &PathBuf)]) -> Bases {
    let os = match os_kind {
        OS_MACOS => crate::manifest::Os::Mac,
        _ => crate::manifest::Os::Linux,
    };
    let disks = own_disks(os_kind, &crate::roots::internal_drive_roots(os));
    let mut bases: Bases = vec![
        ("<home>", vec![home.to_path_buf()]),
        ("<steam>", crate::steam::detect_steam_libraries(os)),
        ("<drive>", disks),
    ];
    bases.extend(
        own.iter()
            .map(|(name, dir)| (*name, vec![dir.to_path_buf()])),
    );
    bases
}

/// What each root a model can name is for one user of a Wine prefix.
fn prefix_bases(prefix: &Path, user: &Path) -> Bases {
    let drive = prefix.join("drive_c");
    let data = user.join("AppData");
    vec![
        ("<home>", vec![user.to_path_buf()]),
        ("<documents>", vec![user.join("Documents")]),
        ("<savedgames>", vec![user.join("Saved Games")]),
        ("<appdata>", vec![data.join("Roaming")]),
        ("<localappdata>", vec![data.join("Local")]),
        ("<locallow>", vec![data.join("LocalLow")]),
        ("<programdata>", vec![drive.join("ProgramData")]),
        (
            "<progfiles>",
            ["Program Files", "Program Files (x86)"]
                .map(|p| drive.join(p))
                .to_vec(),
        ),
        ("<drive>", vec![drive]),
    ]
}

/// The places the model names (`rules`), each looked at as what it says it holds. One as
/// wide as the home or a disk is only searched for what the catalogue knows.
fn add_ruled_places(
    rules: &Rules,
    os_kind: u8,
    bases: &Bases,
    appid: Option<u64>,
    book: &CatalogBook,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for place in rules.places_on(os_kind) {
        for (dir, wide) in place.folders(bases, rules.max_games) {
            match place.holds {
                Holds::Games if !wide => add_games_in(&dir, book, rules, roots, seen),
                Holds::Games | Holds::KnownGames => add_named_installs(&dir, book, roots, seen),
                // Windows has none, and the ones inside a prefix would go round.
                Holds::Prefixes if os_kind == OS_WINDOWS => {}
                Holds::Prefixes => scan_wine_prefix_collection(&dir, book, rules, roots, seen),
                Holds::OneGame => {
                    let (Some(above), Some(name), false) = (dir.parent(), dir.file_name(), wide)
                    else {
                        continue;
                    };
                    // Not through `seen`: the home is in it, looked at only for what the
                    // catalogue lists, and this folder can be right below.
                    roots.push(ExploreRoot {
                        only: Some(name.to_os_string()),
                        context_appid: appid,
                        context_game: appid.and_then(|id| book.by_appid.get(&id).copied()),
                        ..ExploreRoot::at(above.to_path_buf())
                    });
                }
                Holds::Saves | Holds::Listed => {
                    let root = ExploreRoot {
                        listed_only: wide || place.holds == Holds::Listed,
                        context_appid: appid,
                        context_game: appid.and_then(|id| book.by_appid.get(&id).copied()),
                        alias: place.called(),
                        ..ExploreRoot::at(dir)
                    };
                    push_if_dir(roots, seen, root);
                }
            }
        }
    }
}

/// Folders where people keep games on their other disks. Last in the list, so the
/// visit budget reaches the profile first.
const DRIVE_GAME_DIRS: &[&str] = &[
    "XboxGames",
    "Epic Games",
    "GOG Games",
    "Games",
    "Juegos",
    "Jeux",
    "Spiele",
    "Giochi",
    "Jogos",
];

/// The games folders of this machine's own disks, each game as an install root.
///
/// Only internal fixed disks (`roots::internal_drive_roots`): a network share is
/// never searched for saves, only reached through a Steam library the user added
/// there. A disk that holds another operating system is skipped whole: its games
/// are that system's, and backing them up from here would make two machines sync
/// the same folder.
fn add_drive_game_roots(
    os_kind: u8,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    let os = match os_kind {
        OS_WINDOWS => crate::manifest::Os::Windows,
        OS_MACOS => crate::manifest::Os::Mac,
        _ => crate::manifest::Os::Linux,
    };
    for drive in crate::roots::internal_drive_roots(os) {
        if looks_like_other_system(&drive, os_kind) {
            tracing::info!(drive = %drive.display(), "ai explore: disk holds another system; not searched");
            continue;
        }
        for coll in DRIVE_GAME_DIRS {
            add_games_in(&drive.join(coll), book, rules, roots, seen);
        }
        add_named_installs(&drive, book, roots, seen);
    }
    if os_kind == OS_WINDOWS {
        for programs in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = env::var_os(programs) {
                let dir = Path::new(&dir);
                add_games_in(
                    &dir.join("GOG Galaxy").join("Games"),
                    book,
                    rules,
                    roots,
                    seen,
                );
                add_named_installs(dir, book, roots, seen);
            }
        }
    }
}

/// Every folder of `dir`, a place that only holds games, as an install root.
fn add_games_in(
    dir: &Path,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    let xbox = dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("XboxGames"));
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten().take(rules.max_games) {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        // Store apps put the game one level down, in `Content`.
        let content = e.path().join("Content");
        let path = if xbox && content.is_dir() {
            content
        } else {
            e.path()
        };
        let meta = book.by_install_dir.get(&name).cloned();
        push_if_dir(roots, seen, ExploreRoot::install(path, meta));
    }
}

/// The games installed straight in `dir`, a disk or Program Files. Anything else can be
/// there too, so only the folders the catalogue knows as a game's: `D:\Celeste`.
fn add_named_installs(
    dir: &Path,
    book: &CatalogBook,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if let Some(game) = book.by_install_dir.get(&name) {
            if !is_generic_name_key(&norm_key(&name)) {
                push_if_dir(roots, seen, ExploreRoot::install(e.path(), Some(*game)));
            }
        }
    }
}

/// A disk that is the root of a whole other system: another Windows (not the one
/// running) or a Linux root.
pub(crate) fn looks_like_other_system(drive: &Path, os_kind: u8) -> bool {
    let linux_root = ["home", "etc", "usr"]
        .iter()
        .all(|d| drive.join(d).is_dir());
    let windows_root =
        drive.join("Windows").join("System32").is_dir() && drive.join("Users").is_dir();
    if os_kind == OS_WINDOWS {
        let system_drive = env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        let this = drive
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase();
        if this == system_drive.to_lowercase() {
            return false;
        }
        return linux_root || windows_root;
    }
    windows_root || (linux_root && drive != Path::new("/"))
}

/// What one walk over this machine found.
pub struct ExploreOutcome {
    pub(crate) findings: Vec<ExploreFinding>,
    /// Every folder the walk looked at. Whatever reports what the model thinks of a
    /// folder reads it from here, so no report can contradict what the detector
    /// acts on.
    pub(crate) seen: Vec<SeenFolder>,
    pub took_ms: u64,
    pub visited: usize,
    pub roots: usize,
}

/// The model's word on one folder of a walk, after the catalogue, the peek and the
/// guards had their say.
#[derive(Debug, Clone)]
pub(crate) struct SeenFolder {
    /// With links resolved. A Linux Steam library is reached as `~/.steam/steam`
    /// and as `~/.steam/debian-installation`, and a tracked folder and the walk can
    /// each come in through a different one.
    pub(crate) real: PathBuf,
    pub(crate) decision: &'static str,
    /// What the walk did with it: `listed`, `discarded`, `descend` or `rejected`.
    pub(crate) outcome: &'static str,
    pub(crate) p: f32,
    pub(crate) guard: Option<&'static str>,
}

/// Walks this machine's save roots with `model`. Blocking, and not for a moment: half a
/// second on a typical Linux and 4 s on a typical Windows, where one in ten takes over
/// 20 s (182 PCs, Dec 2026).
/// Nothing inside `excluded`, the folders the user told Hoard not to look into, is
/// read or judged.
pub(crate) fn explore_machine(model: &TriageModel, excluded: &[PathBuf]) -> ExploreOutcome {
    let started = Instant::now();
    let os_kind = super::features::host_os_kind();
    let book = CatalogBook::from_catalog(os_kind);
    let roots = discover_roots(os_kind, &book, &model.rules);
    let mut explorer = Explorer {
        model,
        book: &book,
        os_kind,
        sandbox_root: None,
        // One that is not on this disk has nothing to keep out of.
        excluded: excluded
            .iter()
            .filter_map(|p| p.canonicalize().ok())
            .collect(),
        skip: Vec::new(),
        visited_paths: HashSet::new(),
        unreal_appids: HashMap::new(),
        retrobats: crate::retrobat::installs(),
        findings: Vec::new(),
        discarded: Vec::new(),
        visited_log: Some(Vec::new()),
        stats: ExploreStats::default(),
    };
    for r in &roots {
        explorer.walk_root(r);
    }
    settle_unlisted(&mut explorer.findings);
    lift_out_of_profiles(&mut explorer.findings);
    let _ = dedupe_nested_tracks(&mut explorer.findings);
    let _ = prune_redundant_reviews(&mut explorer.findings);
    let seen = explorer
        .visited_log
        .take()
        .unwrap_or_default()
        .into_iter()
        .map(|row| SeenFolder {
            real: row.path.canonicalize().unwrap_or(row.path),
            decision: row.decision,
            outcome: row.outcome,
            p: row.p_full.unwrap_or(row.p_route),
            guard: row.hard_guard,
        })
        .collect();
    ExploreOutcome {
        seen,
        took_ms: started.elapsed().as_millis() as u64,
        visited: explorer.stats.visited_total,
        roots: roots.len(),
        findings: explorer.findings,
    }
}

fn add_windows_profile_roots(
    home: &Path,
    book: &CatalogBook,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for sg in ["Saved Games", "Juegos guardados", "Gespeicherte Spiele"] {
        push_if_dir(roots, seen, ExploreRoot::at(home.join(sg)));
    }
    for doc in [
        "Documents",
        "Documentos",
        "Dokumente",
        "Mes documents",
        "Documenti",
    ] {
        push_if_dir(
            roots,
            seen,
            ExploreRoot::at(home.join(doc).join("My Games")),
        );
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                dangerous: true,
                ..ExploreRoot::at(home.join(doc))
            },
        );
    }
    let games = home.join("Games");
    push_if_dir(roots, seen, ExploreRoot::at(games.clone()));
    add_named_installs(&games, book, roots, seen);
    push_if_dir(
        roots,
        seen,
        ExploreRoot::at(home.join("AppData").join("LocalLow")),
    );
}

fn scan_wine_prefix_collection(
    parent: &Path,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    let Ok(rd) = fs::read_dir(parent) else { return };
    for e in rd.flatten().take(rules.max_games) {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let p = e.path();
        if p.join("drive_c/users").is_dir() {
            add_wine_prefix_roots(&p, None, book, rules, roots, seen);
        } else if p.join("pfx/drive_c/users").is_dir() {
            add_wine_prefix_roots(&p.join("pfx"), None, book, rules, roots, seen);
        }
    }
}

fn add_linux_home_roots(
    h: &Path,
    xdg_data: PathBuf,
    xdg_cfg: PathBuf,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for sub in ["Saved Games", "Documents/My Games", ".renpy"] {
        push_if_dir(roots, seen, ExploreRoot::at(h.join(sub)));
    }
    push_if_dir(roots, seen, ExploreRoot::at(xdg_data.clone()));
    push_if_dir(roots, seen, ExploreRoot::at(xdg_cfg));

    // Generic Wine prefixes (~/.wine, ~/.wine64), Heroic, Lutris, and Bottles (native + Flatpak).
    for wp in [h.join(".wine"), h.join(".wine64")] {
        add_wine_prefix_roots(&wp, None, book, rules, roots, seen);
    }
    for prefix_hub in [
        h.join("Games/Heroic/Prefixes"),
        h.join("Games/Heroic/Prefixes/default"),
        h.join(".var/app/com.heroicgameslauncher.hgl/Games/Heroic/Prefixes"),
        h.join("Games"),
        h.join("Wine"),
        xdg_data.join("bottles/bottles"),
        h.join(".config/hydralauncher/wine-prefixes"),
        h.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
    ] {
        scan_wine_prefix_collection(&prefix_hub, book, rules, roots, seen);
    }

    // Native Flatpak game XDG sandboxes (`~/.var/app/<app-id>/{data,config}`) on Fedora, Arch, Bazzite, SteamOS.
    let flatpak_apps = h.join(".var/app");
    if let Ok(rd) = fs::read_dir(&flatpak_apps) {
        for e in rd.flatten().take(rules.max_games) {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let app_id = e.file_name().to_string_lossy().to_lowercase();
            if app_id.starts_with("org.gnome.")
                || app_id.starts_with("org.kde.")
                || app_id.starts_with("org.freedesktop.")
                || matches!(
                    app_id.as_str(),
                    "com.valvesoftware.steam"
                        | "com.usebottles.bottles"
                        | "com.heroicgameslauncher.hgl"
                )
            {
                continue;
            }
            for sub in ["data", "config"] {
                push_if_dir(roots, seen, ExploreRoot::at(e.path().join(sub)));
            }
        }
    }

    // Steam libraries across Debian/Ubuntu, Arch, Fedora, SteamOS, Flatpak, and Snap.
    let steam_candidates = [
        h.join(".steam/steam"),
        h.join(".local/share/Steam"),
        h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        h.join(".var/app/com.valvesoftware.Steam/.steam/steam"),
        h.join("snap/steam/common/.local/share/Steam"),
    ];
    let mut steam_libs = Vec::new();
    for sb in &steam_candidates {
        if !sb.is_dir() {
            continue;
        }
        let ud = sb.join("userdata");
        if let Ok(rd) = fs::read_dir(&ud) {
            for e in rd.flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    push_if_dir(roots, seen, ExploreRoot::at(e.path()));
                }
            }
        }
        for lib in parse_steam_library_paths(&sb.join("steamapps/libraryfolders.vdf")) {
            if !steam_libs.contains(&lib) {
                steam_libs.push(lib);
            }
        }
        if !steam_libs.contains(sb) {
            steam_libs.push(sb.clone());
        }
    }

    for lib in steam_libs {
        let compat = lib.join("steamapps/compatdata");
        if let Ok(rd) = fs::read_dir(&compat) {
            for e in rd.flatten().take(rules.max_games) {
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                let aid = name.parse::<u64>().ok();
                add_wine_prefix_roots(&e.path().join("pfx"), aid, book, rules, roots, seen);
            }
        }
        let common = lib.join("steamapps/common");
        if let Ok(rd) = fs::read_dir(&common) {
            for e in rd.flatten().take(rules.max_games) {
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                let low = name.to_lowercase();
                if low.starts_with("proton")
                    || low.starts_with("steamlinuxruntime")
                    || low.contains("steamworks")
                {
                    continue;
                }
                let p = e.path();
                let meta = book.by_install_dir.get(&low).cloned();
                push_if_dir(roots, seen, ExploreRoot::install(p, meta));
            }
        }
    }
}

fn add_macos_home_roots(
    h: &Path,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    for (sub, dangerous) in [
        ("Saved Games", false),
        ("Documents/My Games", false),
        ("Library/Application Support", false),
        // Ren'Py keeps every game's saves here on macOS, outside Application Support.
        ("Library/RenPy", false),
        ("Documents", true),
    ] {
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                dangerous,
                ..ExploreRoot::at(h.join(sub))
            },
        );
    }

    // Sandboxed Mac App Store / indie containers (`~/Library/Containers/<bundle>/Data/Library/Application Support`).
    let containers = h.join("Library/Containers");
    if let Ok(rd) = fs::read_dir(&containers) {
        for e in rd.flatten().take(rules.max_games) {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let cname = e.file_name().to_string_lossy().to_lowercase();
            if cname.starts_with("com.apple.") {
                continue;
            }
            push_if_dir(
                roots,
                seen,
                ExploreRoot::at(e.path().join("Data/Library/Application Support")),
            );
        }
    }

    // Steam on macOS (`~/Library/Application Support/Steam/{userdata, steamapps/common}`).
    let steam = h.join("Library/Application Support/Steam");
    if steam.is_dir() {
        let ud = steam.join("userdata");
        if let Ok(rd) = fs::read_dir(&ud) {
            for e in rd.flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    push_if_dir(roots, seen, ExploreRoot::at(e.path()));
                }
            }
        }
        let common = steam.join("steamapps/common");
        if let Ok(rd) = fs::read_dir(&common) {
            for e in rd.flatten().take(rules.max_games) {
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                let low = name.to_lowercase();
                if low.starts_with("steamworks") || low.starts_with("proton") {
                    continue;
                }
                let p = e.path();
                let meta = book.by_install_dir.get(&low).cloned();
                push_if_dir(roots, seen, ExploreRoot::install(p, meta));
            }
        }
    }
}

fn add_wine_prefix_roots(
    prefix: &Path,
    appid: Option<u64>,
    book: &CatalogBook,
    rules: &Rules,
    roots: &mut Vec<ExploreRoot>,
    seen: &mut HashSet<PathBuf>,
) {
    let users_dir = prefix.join("drive_c/users");
    let Ok(rd) = fs::read_dir(&users_dir) else {
        return;
    };
    let meta = appid.and_then(|id| book.by_appid.get(&id).cloned());
    for programs in ["Program Files (x86)", "Program Files"] {
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                context_appid: appid,
                context_game: meta,
                ..ExploreRoot::at(
                    prefix
                        .join("drive_c")
                        .join(programs)
                        .join("Ubisoft/Ubisoft Game Launcher/savegames"),
                )
            },
        );
    }
    for ue in rd.flatten() {
        if !ue.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let uname = ue.file_name().to_string_lossy().to_string();
        let ulow = uname.to_lowercase();
        let upath = ue.path();
        if ulow == "public" {
            push_if_dir(
                roots,
                seen,
                ExploreRoot {
                    context_appid: appid,
                    context_game: meta,
                    ..ExploreRoot::at(upath.join("Documents/Steam"))
                },
            );
            continue;
        }
        for sub in [
            "Saved Games",
            "Documents/My Games",
            "AppData/Roaming",
            "AppData/Local",
            "AppData/LocalLow",
        ] {
            push_if_dir(
                roots,
                seen,
                ExploreRoot {
                    context_appid: appid,
                    context_game: meta,
                    ..ExploreRoot::at(upath.join(sub))
                },
            );
        }
        // Windows XP's names. Proton links them to the new ones, except where a game or an
        // old prefix made them as folders.
        for (old, new) in [
            ("Application Data", "<appdata>"),
            ("Local Settings/Application Data", "<localappdata>"),
        ] {
            push_if_dir(
                roots,
                seen,
                ExploreRoot {
                    context_appid: appid,
                    context_game: meta,
                    ..ExploreRoot::at(upath.join(old)).called(new)
                },
            );
        }
        // Proton makes this folder for the game alone, but plain Wine links it to the
        // person's own Documents.
        let documents = upath.join("Documents");
        let own = !documents.is_symlink();
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                dangerous: true,
                context_appid: appid,
                context_game: meta,
                listed_only: !own,
                ..ExploreRoot::at(documents)
            },
        );
        let bases = prefix_bases(prefix, &upath);
        add_ruled_places(rules, OS_WINDOWS, &bases, appid, book, roots, seen);
        push_if_dir(
            roots,
            seen,
            ExploreRoot {
                context_appid: appid,
                context_game: meta,
                ..ExploreRoot::listed_only(upath)
            },
        );
    }
}

// ---- file-header peek (effort level 3, ambiguous REVIEW only)

// ---- adaptive explorer (driven by model's native 4-way ExplorerAction + p_descend)

// Field for field what the hoard-ai explorer records, so the two copies diff
// cleanly; hoard reads only some of them.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct ExploreFinding {
    pub(crate) path: PathBuf,
    pub(crate) virtual_path: String,
    pub(crate) canonical_path: String,
    pub(crate) slug: String,
    pub(crate) from_catalog: bool,
    pub(crate) is_catalog_exact: bool,
    pub(crate) dangerous_zone: bool,
    pub(crate) leaf_is_save_named: bool,
    pub(crate) depth: usize,
    pub(crate) decision: Decision,
    pub(crate) p_route: f32,
    pub(crate) p_full: Option<f32>,
    pub(crate) hard_guard: Option<&'static str>,
    pub(crate) peek_tag: Option<String>,
    pub(crate) peek_names: Vec<String>,
    pub(crate) discard_reason: Option<&'static str>,
    pub(crate) files: usize,
    pub(crate) subdirs: usize,
    pub(crate) total_bytes: u64,
}

#[allow(dead_code)]
#[derive(Debug, Default)]
struct ExploreStats {
    visited_total: usize,
    /// Folders the catalogue knows, and the rest: each has its own budget.
    listed: usize,
    strangers: usize,
    visited_by_depth: [usize; 10],
    max_depth_reached: usize,
    depth1_pruned: usize,
    depth1_descended: usize,
    descend_containers: usize,
    rejected: usize,
    nested_tracks_deduped: usize,
    files_peeked: usize,
    dirs_peeked: usize,
    peek_changed_decision: usize,
    disk_us: f64,
    ai_cpu_us: f64,
    peek_us: f64,
}

fn should_skip_system_trap(name_low: &str) -> bool {
    matches!(
        name_low,
        ".git"
            | ".hg"
            | ".svn"
            | ".gitignore"
            | ".github"
            | ".vscode"
            | ".idea"
            | ".sentry-native"
            | "node_modules"
            | ".venv"
            | "__pycache__"
            | "$recycle.bin"
    )
}

fn is_emulator_path(cp: &CanonicalPath) -> bool {
    const EMU_PARENTS: &[&str] = &[
        "rpcs3",
        "pcsx2",
        "duckstation",
        "shadps4",
        "vita3k",
        "ppsspp",
        "dolphin-emu",
        "dolphin emulator",
        "cemu",
        "ryujinx",
        "yuzu",
        "eden",
        "suyu",
        "citron",
        "sudachi",
        "citra",
        "citra-emu",
        "azahar",
        "xemu",
        "flycast",
        "retroarch",
        "mgba",
        "melonds",
        "project64",
    ];
    cp.segments
        .iter()
        .any(|s| EMU_PARENTS.contains(&s.as_str()))
}

/// Open-world positive game proof gate: inside mixed OS folders (AppData, Documents, .config,
/// .local/share), require at least one concrete proof that a directory belongs to a game before
/// surfacing it as TRACK or REVIEW. Dedicated game roots (My Games, Saved Games, Steam Cloud,
/// game install dirs, Wine/Proton prefixes, emulators) already satisfy this.
fn has_positive_game_proof(
    cp: &CanonicalPath,
    cat_match: &CatalogMatch,
    disk: &DiskFeatures,
) -> bool {
    if matches!(
        cp.root_kind,
        ROOT_MYGAMES | ROOT_SAVEDGAMES | ROOT_STEAMCLOUD | ROOT_EMUCLOUD | ROOT_GAMEDIR
    ) || cp.is_wine_prefix
        || is_emulator_path(cp)
    {
        return true;
    }
    if cat_match.is_strong_catalog {
        return true;
    }
    if disk.leaf_is_save_named {
        return true;
    }
    // Path contains a save-named ancestor with files (e.g. `Saves/Career`, `Saved/SaveGames/slot0`).
    let has_save_parent = cp.segments.iter().any(|s| {
        matches!(
            s.as_str(),
            "save"
                | "saves"
                | "savegame"
                | "savegames"
                | "save games"
                | "savedata"
                | "savedarkslocal"
                | "save_games"
                | "partidas"
                | "sauvegardes"
                | "spielstaende"
        )
    });
    if has_save_parent {
        return true;
    }
    // Unmistakable save extensions, rotating saves, positive save peek, process correlation,
    // or Unity engine `Player.log` alongside game data.
    if disk.values[6] > 0.0
        || disk.values[7] > 0.5
        || disk.values[18] > 0.5
        || disk.values[15] > 0.0
        || disk.has_unity_log
    {
        return true;
    }
    false
}

/// `dir/name`, found even when the disk minds the case and the catalogue spells it
/// another way. `dir` itself when there is no name.
fn child_whatever_its_case(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for part in name.split('/').filter(|p| !p.is_empty()) {
        let exact = at.join(part);
        at = if exact.is_dir() {
            exact
        } else {
            fs::read_dir(&at)
                .ok()?
                .flatten()
                .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?
                .path()
        };
    }
    at.is_dir().then_some(at)
}

fn holds_file(dir: &Path, pattern: &str) -> bool {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .take(4096)
        .any(|e| {
            crate::pathexpand::glob_match(pattern, &e.file_name().to_string_lossy())
                && e.file_type().is_ok_and(|t| t.is_file())
        })
}

/// A folder with a program in it is a game and not its save, however it is asked about.
fn holds_a_program(dir: &Path) -> bool {
    ["*.exe", "*.dll", "*.so", "*.x86_64", "*.sh"]
        .iter()
        .any(|p| holds_file(dir, p))
}

fn is_install_child_plausible(name_low: &str) -> bool {
    // Inside a game install root, skip obvious multi-GB asset/binary subtrees.
    if matches!(
        name_low,
        "bin"
            | "binaries"
            | "engine"
            | "content"
            | "assets"
            | "audio"
            | "sound"
            | "sounds"
            | "music"
            | "movies"
            | "video"
            | "videos"
            | "textures"
            | "shaders"
            | "locales"
            | "localization"
            | "redist"
            | "_commonredist"
            | "directx"
            | "vcredist"
            | "dotnet"
            | "mono"
            | "monobleedingedge"
            | "easyanticheat"
            | "battleye"
            | "licenses"
            | "renpy"
            | "lib"
            | "plugins"
            | "mods"
            | "setup"
            | "editor"
            | "asseteditor"
            | "bepinex"
            | "fonts"
    ) || name_low.ends_with("_data")
        || name_low.ends_with(".app")
    {
        return false;
    }
    true
}

/// What a game's maker chose to keep in the store's cloud is a save nearly always, however
/// little it looks like one: Kind Words' `kindwords.json` scored 0.01 in Steam's, Palworld's
/// container 0.01 in Xbox's (Dec 2026). Settings alone are not worth a question.
fn is_kept_by_the_store(cp: &CanonicalPath, disk: &DiskFeatures) -> bool {
    let below = |parents: &[&str]| {
        let above = cp.raw_segments.len().saturating_sub(1);
        let from = above.saturating_sub(parents.len());
        cp.raw_segments[from..above]
            .iter()
            .map(|s| s.to_lowercase())
            .eq(parents.iter().map(|s| s.to_string()))
    };
    if below(&["systemappdata", "wgs"]) {
        return disk.subdirs > 0 && disk.files > 0;
    }
    // `config` and `gamerecordings` sit among the games there, and are Steam's.
    let games_folder = match cp.raw_segments.as_slice() {
        [_, appid] => appid.parse::<u64>().is_ok(),
        [_, appid, folder] => appid.parse::<u64>().is_ok() && folder == "remote",
        _ => false,
    };
    cp.root_kind == ROOT_STEAMCLOUD
        && games_folder
        && disk.names.iter().any(|(name, _)| {
            let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
            let ext = file.rsplit_once('.').map_or("", |(_, ext)| ext);
            !folder.split('/').any(|f| matches!(f, "local" | "cfg"))
                && !matches!(
                    ext,
                    "cfg" | "vcfg" | "ini" | "config" | "lst" | "vdf" | "log"
                )
        })
}

/// One of the copies a game or a mod tool makes of its saves, one folder per date, or
/// anything inside one: STALKER 2's `Backups/<steam id>/2026.10.03-09.35.51.457`, and
/// `save-backups/20261126-163151/save/<player>/slot_04`, 114 folders of one PC taken for
/// good because only the last name was read. The save it copies is what to keep.
fn is_dated_copy(cp: &CanonicalPath) -> bool {
    let dated = |name: &str| {
        let numbers: Vec<&str> = name
            .split(|c: char| !c.is_ascii_digit())
            .filter(|n| !n.is_empty())
            .collect();
        numbers.first().is_some_and(|n| {
            n.starts_with("20") && (n.len() == 4 && numbers.len() >= 3 || n.len() == 8)
        })
    };
    let names = &cp.raw_segments;
    (1..names.len()).any(|i| {
        dated(&names[i])
            && names[i.saturating_sub(2)..i]
                .iter()
                .any(|above| ends_with_backup_suffix(above))
    })
}

fn decide_descend(
    depth: usize,
    out: &TriageOutput,
    disk: &DiskFeatures,
    is_catalog_ancestor: bool,
    dangerous_zone: bool,
) -> bool {
    if depth >= SAFETY_MAX_DEPTH || disk.subdirs == 0 {
        return false;
    }
    // Catalog reference book says a known save path lives deeper inside this branch.
    if is_catalog_ancestor {
        return true;
    }
    // Inside a game install root, allow descending 1-2 steps to find game/saves or ShooterGame/Saved.
    if out.used_hard_guard == Some("install_or_prefix_folder") {
        return dangerous_zone && depth <= 2;
    }
    // Trust Model 3's learned ExplorerAction::Descend, with depth as a soft recommendation:
    // the deeper the branch, the higher `p_descend` must be unless an explicit save-subdir clue fired.
    if out.explorer_action == ExplorerAction::Descend {
        if disk.values[16] > 0.5
            || matches!(
                out.used_hard_guard,
                Some(
                    "has_more_specific_save_subdir"
                        | "wrapper_container_root"
                        | "emulator_container_root"
                )
            )
        {
            return true;
        }
        let pd = out.p_descend.unwrap_or(0.0);
        return match depth {
            1..=2 => true,
            3..=4 => pd >= 0.45,
            _ => pd >= 0.72,
        };
    }
    // Never zero-effort on uncertain depth-1 leaves with subdirs: allow a level-2 look if `p_descend` is non-trivial.
    if depth == 1
        && out.explorer_action == ExplorerAction::Review
        && out.p_descend.unwrap_or(0.0) >= 0.20
    {
        return true;
    }
    false
}

/// The excluded folders under `root`, spelled as the walk will meet them: a root
/// can be reached through a link (`~/.steam/steam`) and the folder picked by its
/// real path. `None` when the whole root is inside one. `excluded` is resolved.
fn excluded_under(root: &Path, excluded: &[PathBuf]) -> Option<Vec<PathBuf>> {
    if excluded.is_empty() {
        return Some(Vec::new());
    }
    let real = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if excluded.iter().any(|e| real.starts_with(e)) {
        return None;
    }
    Some(
        excluded
            .iter()
            .filter_map(|e| e.strip_prefix(&real).ok())
            .map(|rel| root.join(rel))
            .collect(),
    )
}

struct Explorer<'a> {
    model: &'a TriageModel,
    book: &'a CatalogBook,
    os_kind: u8,
    sandbox_root: Option<PathBuf>,
    /// The folders the user excluded, links resolved.
    excluded: Vec<PathBuf>,
    /// Those of them inside the root being walked ([`excluded_under`]).
    skip: Vec<PathBuf>,
    visited_paths: HashSet<PathBuf>,
    /// The Steam appid each Unreal project's log names, read once per project.
    unreal_appids: HashMap<PathBuf, Option<u64>>,
    /// Their saves are the emulator rules' to find (`crate::retrobat`).
    retrobats: Vec<RetroBat>,
    findings: Vec<ExploreFinding>,
    discarded: Vec<ExploreFinding>,
    /// Every folder the walk evaluated, only with `--all`.
    visited_log: Option<Vec<VisitedRowJson>>,
    stats: ExploreStats,
}

impl<'a> Explorer<'a> {
    fn virtual_path(&self, path: &Path, root: &ExploreRoot) -> String {
        if let Some(alias) = root.alias {
            if let Ok(rel) = path.strip_prefix(&root.path) {
                return format!("{alias}/{}", rel.to_string_lossy().replace('\\', "/"));
            }
        }
        if let Some(ref sb) = self.sandbox_root {
            if let Ok(rel) = path.strip_prefix(sb) {
                let rel_s = rel.to_string_lossy();
                return if self.os_kind == OS_WINDOWS {
                    format!("C:\\{}", rel_s.replace('/', "\\"))
                } else {
                    format!("/{}", rel_s.replace('\\', "/"))
                };
            }
        }
        path.to_string_lossy().to_string()
    }

    fn walk_root(&mut self, root: &ExploreRoot) {
        let Some(skip) = excluded_under(&root.path, &self.excluded) else {
            return;
        };
        self.skip = skip;
        self.walk_children(&root.path, root, 1, root.listed_only);
        self.ask_about_loose_saves(root);
    }

    /// A save among the game's own files is always a question: keeping it means keeping
    /// the folder it is in, which can be the whole game. Only where the walk found nothing.
    fn ask_about_loose_saves(&mut self, root: &ExploreRoot) {
        let (Some(install), Some(game)) = (&root.install_root, root.context_game) else {
            return;
        };
        let Some(known) = self.book.loose_saves.get(game.slug) else {
            return;
        };
        if !self.model.rules.is_on(AMONG_GAME_FILES) {
            return;
        }
        for (dir, file) in known {
            let Some(path) = child_whatever_its_case(install, dir) else {
                continue;
            };
            let told = self
                .findings
                .iter()
                .any(|f| f.path.starts_with(&path) && !dir.is_empty() || path == f.path);
            let left_out = self.skip.iter().any(|s| path.starts_with(s));
            if told || left_out || !holds_file(&path, file) {
                continue;
            }
            let Some(disk) = scan_disk_features(&path, 0) else {
                continue;
            };
            let vpath = self.virtual_path(&path, root);
            let cp = canonicalize_path(&vpath);
            let mut ctx = CatalogContext::empty(self.os_kind);
            ctx.slug = Some(game.slug.to_string());
            ctx.in_dangerous_zone = 1.0;
            let out = self.model.triage(&cp, &ctx, Some(&disk));
            self.stats.listed += 1;
            self.stats.visited_total += 1;
            let guard = Some(AMONG_GAME_FILES);
            if let Some(log) = self.visited_log.as_mut() {
                log.push(VisitedRowJson {
                    path: path.clone(),
                    virtual_path: vpath.clone(),
                    canonical_path: cp.canonical_str.clone(),
                    depth: 0,
                    dangerous_zone: true,
                    decision: Decision::Review.as_str(),
                    explorer_action: "REVIEW".into(),
                    outcome: "listed",
                    p_route: out.p_route,
                    p_full: out.p_full,
                    p_descend: out.p_descend,
                    hard_guard: guard,
                    peek_tag: None,
                    slug: game.slug.to_string(),
                    from_catalog: true,
                    files: disk.files,
                    subdirs: disk.subdirs,
                    total_bytes: disk.total_bytes,
                });
            }
            self.findings.push(ExploreFinding {
                path: path.clone(),
                virtual_path: vpath,
                canonical_path: cp.canonical_str,
                slug: game.slug.to_string(),
                from_catalog: true,
                is_catalog_exact: false,
                dangerous_zone: true,
                leaf_is_save_named: disk.leaf_is_save_named,
                depth: 0,
                decision: Decision::Review,
                p_route: out.p_route,
                p_full: out.p_full,
                hard_guard: guard,
                peek_tag: None,
                peek_names: Vec::new(),
                discard_reason: None,
                files: disk.files,
                subdirs: disk.subdirs,
                total_bytes: disk.total_bytes,
            });
        }
    }

    /// The game Steam's appid gives a folder: the one the log of its Unreal project
    /// names, the one of the prefix it is in, or its own number in Steam's cloud. Without
    /// that last one 31 cloud saves of 10 PCs had no name, and what has none is never
    /// shown (Dec 2026).
    fn steam_owner(&mut self, dir: &Path, root: &ExploreRoot) -> Option<SteamOwner> {
        let logged = unreal_project_of(dir).and_then(|project| {
            *self
                .unreal_appids
                .entry(project.clone())
                .or_insert_with(|| unreal_log_appid(&project))
        });
        logged
            .and_then(steam_owner::by_log)
            .or_else(|| root.context_appid.and_then(steam_owner::by_prefix))
            .or_else(|| steam_owner::by_cloud(dir))
    }

    fn walk_children(&mut self, dir: &Path, root: &ExploreRoot, depth: usize, listed_only: bool) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let rules = &self.model.rules;
        let cap = if depth == 1 {
            rules.max_top
        } else {
            rules.max_deep
        };

        let mut strangers = 0;
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let name_os = entry.file_name();
            if depth == 1 && root.only.as_ref().is_some_and(|only| *only != name_os) {
                continue;
            }
            let name_low = name_os.to_string_lossy().to_lowercase();
            if should_skip_system_trap(&name_low) {
                continue;
            }
            // Inside Steam `userdata/<uid>/<appid>/`, skip `ac` (Steam Auto-Cloud internal staging mirror).
            if depth == 2
                && name_low == "ac"
                && dir
                    .parent()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.file_name())
                    .is_some_and(|n| n.eq_ignore_ascii_case("userdata"))
            {
                continue;
            }
            // In Documents (dangerous), skip My Games here since it has its own clean root.
            if root.dangerous && root.install_root.is_none() && depth == 1 && name_low == "my games"
            {
                continue;
            }
            // On macOS, Steam under Library/Application Support has its own dedicated roots.
            if self.os_kind == OS_MACOS
                && depth == 1
                && name_low == "steam"
                && dir
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("Application Support"))
            {
                continue;
            }

            let path = entry.path();
            if self.retrobats.iter().any(|r| r.owns(&path))
                || crate::anyps5::Game::at(&path).is_some()
            {
                continue;
            }
            if self.skip.contains(&path) || self.visited_paths.contains(&path) {
                continue;
            }

            let install_rel = root.install_root.as_ref().and_then(|ir| {
                path.strip_prefix(ir)
                    .ok()
                    .map(|rel| rel.to_string_lossy().replace('\\', "/").to_lowercase())
            });
            let vpath = self.virtual_path(&path, root);
            let cp = canonicalize_path(&vpath);
            let lookup_key = canonical_lookup_key(&cp, install_rel.as_deref());
            let game = root.context_game.as_ref();
            let is_anc = self.book.is_ancestor(&lookup_key, game);

            // A game's bulky folders are not looked into, but some games save there:
            // `Besiege_Data\SavedMachines`. Then only what the catalogue lists is.
            let bulky = root.install_root.is_some() && !is_install_child_plausible(&name_low);
            // Windows keeps dozens of its own folders here, one set per Proton prefix, and
            // a fifth of a Linux walk went to them.
            let system = matches!(cp.root_kind, ROOT_APPDATA | ROOT_LOCALAPPDATA)
                && cp.segments.first().is_some_and(|s| s == "microsoft");
            let listed = is_anc || !bulky && self.book.is_listed(&lookup_key, game);
            if !listed && rules.skips(&cp) {
                continue;
            }
            // Of the Store's packages, only the ones that hold a save container
            // (`SystemAppData\wgs`) or that the catalogue knows.
            let no_save_package = cp.root_kind == ROOT_LOCALAPPDATA
                && cp.segments.len() == 2
                && cp.segments[0] == "packages"
                && !path.join("SystemAppData").join("wgs").is_dir();
            if listed {
                if self.stats.listed >= rules.max_listed {
                    continue;
                }
                self.stats.listed += 1;
            } else {
                if listed_only
                    || bulky
                    || system
                    || no_save_package
                    || strangers >= cap
                    || self.stats.strangers >= rules.max_visits
                {
                    continue;
                }
                strangers += 1;
                self.stats.strangers += 1;
            }
            self.visited_paths.insert(path.clone());

            // Minimum effort (never zero): inspect disk features + evaluate model.
            let td0 = Instant::now();
            let Some(mut disk) = scan_disk_features(&path, 0) else {
                continue;
            };
            self.stats.disk_us += td0.elapsed().as_secs_f64() * 1e6;

            let tc0 = Instant::now();
            // Outside game install dirs, never treat source-code repositories as game save containers.
            if root.install_root.is_none() && disk.has_code_repo_marker {
                continue;
            }

            if cp.root_kind == ROOT_STEAMCLOUD
                && rules.is_on("steams_own")
                && cp
                    .raw_segments
                    .get(1)
                    .is_some_and(|id| STEAMS_OWN.contains(&id.as_str()))
            {
                continue;
            }
            let mut cat_match = self.book.lookup(
                &cp,
                &lookup_key,
                root.context_appid,
                root.context_game.as_ref(),
            );
            // An Unreal game keeps its saves under its project name, which is often not
            // its title: Age of Darkness writes `AppData\Local\Achilles\Saved`, and the
            // catalogue has another game called Achilles. It may even be the folder the
            // catalogue lists for another game (`steam_owner`). The appid says which
            // game it is, and that beats a name that only happens to match.
            let by_folder_name = !lookup_key.starts_with("<gamedir>/")
                && (cat_match.is_exact || !cat_match.is_strong_catalog);
            if by_folder_name {
                if let Some(owner) = self.steam_owner(&path, root) {
                    let lists_it_too = self
                        .book
                        .by_slug_templates
                        .get(owner.slug.as_str())
                        .is_some_and(|t| t.contains(&lookup_key));
                    if !cat_match.is_strong_catalog
                        || owner.outranks(&cat_match.slug) && !lists_it_too
                    {
                        cat_match = CatalogMatch {
                            slug: owner.slug,
                            // Still a folder the catalogue knows as a save, whoever's.
                            is_exact: cat_match.is_exact,
                            from_catalog: true,
                            is_strong_catalog: true,
                        };
                    }
                }
            }

            // The model never learned what an emulator calls its states, and the emulators'
            // own catalogue knows. An exact match also lifts the guards on system folders,
            // so it takes a state in there and not only the folder's name.
            cat_match.is_exact |= crate::filegroup::holds_states(&path);

            let mut ctx = CatalogContext::empty(self.os_kind);
            // Never fabricate `slug = folder_name` for unlisted folders; only pass a slug when
            // backed by a real catalog/install match so `slug_path_overlap` cannot be spoofed.
            ctx.slug = if cat_match.from_catalog {
                Some(cat_match.slug.clone())
            } else {
                None
            };
            ctx.in_dangerous_zone = if root.dangerous { 1.0 } else { 0.0 };
            if cat_match.is_exact {
                ctx.is_catalog_exact = 1.0;
                ctx.catalog_confidence = 1.0;
            } else {
                ctx.is_catalog_exact = 0.0;
            }

            let mut out = self.model.triage(&cp, &ctx, Some(&disk));
            self.stats.ai_cpu_us += tc0.elapsed().as_secs_f64() * 1e6;

            // Effort level 3: selective multi-file 4 KB peek across TRACK, REVIEW, and soft REJECT.
            // - REVIEW: always inspect up to 24 diverse files to resolve ambiguity.
            // - TRACK: verify risky uncataloged/non-save-named dirs (never demoting opaque binary saves).
            // - REJECT: rescue near-miss or game-root/catalog/save-named dirs when concrete save headers exist.
            let should_peek = disk.files > 0
                && !is_dangerous_root_canon(&cp)
                && (out.used_hard_guard.is_none()
                    || out.used_hard_guard == Some("dangerous_zone_tends_review"))
                && match out.explorer_action {
                    ExplorerAction::Review => true,
                    ExplorerAction::Track => {
                        !cat_match.is_exact
                            && (!disk.leaf_is_save_named
                                || root.dangerous
                                || !cat_match.from_catalog)
                    }
                    ExplorerAction::Reject => {
                        !disk.has_code_repo_marker
                            && ((out.p_full.unwrap_or(out.p_route) >= 0.03 && out.p_route >= 0.30)
                                || cat_match.from_catalog
                                || disk.leaf_is_save_named
                                || matches!(
                                    cp.root_kind,
                                    ROOT_SAVEDGAMES
                                        | ROOT_MYGAMES
                                        | ROOT_STEAMCLOUD
                                        | ROOT_EMUCLOUD
                                ))
                    }
                    ExplorerAction::Descend => false,
                };
            // An unlisted save-named TRACK is read only to name it (`launcher/<id>/saves`):
            // its own verdict stays, since a `saves` folder full of JSON reads like config.
            let identity_only = should_peek
                && out.explorer_action == ExplorerAction::Track
                && disk.leaf_is_save_named
                && !root.dangerous;
            let mut identity_strong = false;
            if should_peek {
                let before = identity_only.then(|| (disk.values, disk.summary_tags.clone()));
                let tp0 = Instant::now();
                let n_peeked = enrich_disk_with_peek(&path, &mut disk);
                if let Some((values, tags)) = before {
                    disk.values = values;
                    disk.summary_tags = tags;
                }
                self.stats.peek_us += tp0.elapsed().as_secs_f64() * 1e6;
                if n_peeked > 0 {
                    self.stats.dirs_peeked += 1;
                    self.stats.files_peeked += n_peeked;
                    let mut identity_changed = false;
                    if !cat_match.is_strong_catalog {
                        match self.book.resolve_identity(&disk.identity) {
                            PeekIdentityVerdict::Strong(meta) => {
                                ctx.slug = Some(meta.slug.to_string());
                                cat_match = CatalogMatch {
                                    slug: meta.slug.to_string(),
                                    is_exact: false,
                                    from_catalog: true,
                                    is_strong_catalog: true,
                                };
                                disk.values[18] = 1.0;
                                disk.summary_tags.retain(|t| !t.starts_with("peek:"));
                                disk.summary_tags.push("peek:game_identity".into());
                                identity_changed = true;
                                identity_strong = true;
                            }
                            PeekIdentityVerdict::Weak(meta) if !cat_match.from_catalog => {
                                ctx.slug = Some(meta.slug.to_string());
                                cat_match = CatalogMatch {
                                    slug: meta.slug.to_string(),
                                    is_exact: false,
                                    from_catalog: true,
                                    is_strong_catalog: false,
                                };
                                identity_changed = true;
                            }
                            PeekIdentityVerdict::Listing if !identity_only => {
                                disk.values[18] = -1.0;
                                disk.summary_tags.retain(|t| !t.starts_with("peek:"));
                                disk.summary_tags.push("peek:multi_game_listing".into());
                                identity_changed = true;
                            }
                            _ => {}
                        }
                    }
                    let prev_dec = out.decision;
                    let apply_recheck = identity_changed
                        || !identity_only
                            && match out.explorer_action {
                                ExplorerAction::Review => true,
                                // Only let concrete negative evidence (logs/code/license/exec) demote a TRACK;
                                // inconclusive opaque binary files stay untouched.
                                ExplorerAction::Track => {
                                    disk.values[18] < -0.5 || disk.values[11] > 0.5
                                }
                                // Only let concrete positive save evidence rescue a soft REJECT.
                                ExplorerAction::Reject => disk.values[18] > 0.5,
                                ExplorerAction::Descend => false,
                            };
                    if apply_recheck {
                        let tc1 = Instant::now();
                        out = self.model.triage(&cp, &ctx, Some(&disk));
                        self.stats.ai_cpu_us += tc1.elapsed().as_secs_f64() * 1e6;
                        if out.decision != prev_dec {
                            self.stats.peek_changed_decision += 1;
                        }
                    }
                }
            }

            self.stats.visited_total += 1;
            self.stats.visited_by_depth[depth.min(9)] += 1;
            if depth > self.stats.max_depth_reached {
                self.stats.max_depth_reached = depth;
            }

            // Steam Cloud syncs `<appid>/remote` as one unit: a subfolder of it is never the
            // save. A real PC tracked `550/remote/materials/vgui/logos` instead of `remote`.
            let cloud_unit = matches!(cp.root_kind, ROOT_STEAMCLOUD | ROOT_EMUCLOUD)
                && cp.segments.last().is_some_and(|s| s == "remote");
            let players = !cloud_unit
                && depth < SAFETY_MAX_DEPTH
                && matches!(
                    out.used_hard_guard,
                    None | Some("container_dir_without_own_files")
                )
                && holds_only_players(&path);
            // Unity keeps each game's saves at `<studio>/<game>` and below. HorizonWalker has
            // them three folders down, and the walk stopped at the game (a PC, Dec 2026).
            let unity_game = rules.is_on("unity_game")
                && cp.root_kind == ROOT_LOCALLOW
                && cp.segments.len() == 2
                && disk.subdirs > 0
                && out.decision == Decision::Reject
                && out.used_hard_guard.is_none();
            let descend = players
                || unity_game
                || !cloud_unit && decide_descend(depth, &out, &disk, is_anc, root.dangerous);
            if depth == 1 {
                if descend {
                    self.stats.depth1_descended += 1;
                } else {
                    self.stats.depth1_pruned += 1;
                }
            }

            let peek_tag = disk
                .summary_tags
                .iter()
                .rev()
                .find(|t| t.starts_with("peek:"))
                .cloned();

            // An opaque id folder named by a file inside, holding a save-named folder: the
            // launcher case the peek exists for. The model has no feature for "named by a
            // mapping file", so it lands just under the bar; the mapping itself is the proof.
            if identity_strong
                && rules.is_on("peek_game_identity")
                && out.decision == Decision::Review
                && out.used_hard_guard.is_none()
                && !root.dangerous
                && (disk.leaf_is_save_named || cp.segments.iter().any(|s| segment_is_save_named(s)))
            {
                out.decision = Decision::Track;
                out.explorer_action = ExplorerAction::Track;
                out.used_hard_guard = Some("peek_game_identity");
            }

            // Only surface leaf TRACK and plausible REVIEW findings backed by positive game proof;
            // pure DESCEND containers stay silent. Anything the model rated TRACK or REVIEW that
            // does not surface is kept as `discarded`, so the report shows it with its reason.
            let store_keeps_it = out.decision != Decision::Track
                && out.used_hard_guard.is_none()
                && rules.is_on("kept_by_the_store")
                && is_kept_by_the_store(&cp, &disk);
            if store_keeps_it {
                out.decision = Decision::Review;
                out.used_hard_guard = Some("kept_by_the_store");
            }
            // The model knows this one by its place and not by its looks.
            let model_asks = out.decision != Decision::Track
                && disk.files > 0
                && rules.asks_about(&cp, out.used_hard_guard)
                && !holds_a_program(&path);
            if model_asks {
                out.decision = Decision::Review;
                out.explorer_action = ExplorerAction::Review;
                out.used_hard_guard = Some("asked_by_the_model");
            }
            let mut proved = has_positive_game_proof(&cp, &cat_match, &disk);
            let p_now = out.p_full.unwrap_or(out.p_route);
            // Save vocabulary in the files is a reason to ask, never to TRACK alone.
            let words_only = disk.summary_tags.iter().any(|t| t == "peek:save_words");
            if out.decision == Decision::Track
                && !proved
                && words_only
                && rules.is_on("save_words_only")
            {
                out.decision = Decision::Review;
                out.used_hard_guard = Some("save_words_only");
            }
            // A folder the model tracks with nothing else to back it used to vanish: Hollow
            // Knight's saves scored 0.99 on a Windows PC and nobody was ever told (Dec 2026).
            // Unity keeps every game in `LocalLow/<studio>/<game>` and little else lives
            // there, so a sure score is enough. Anywhere else it asks.
            let mut unbacked = false;
            if out.decision == Decision::Track && !proved {
                if cp.root_kind == ROOT_LOCALLOW && cp.segments.len() >= 2 && p_now >= rules.sure {
                    proved = true;
                } else {
                    out.decision = Decision::Review;
                    unbacked = true;
                }
            }
            // In Documents the caution turns a sure yes into a question first, and with
            // nothing to back the question it was dropped too: Tomb Raider's saves at 0.99.
            if out.used_hard_guard == Some("dangerous_zone_tends_review")
                && !proved
                && p_now >= rules.sure
            {
                unbacked = true;
            }
            // A model that reads the names of the files is right often enough to ask on its
            // word alone: GTA V's profiles in Documents scored 0.57 and nobody was told. One
            // that does not would ask 200 times more for the same saves (23 PCs, Dec 2026).
            if out.decision == Decision::Review && self.model.names.is_some() && p_now >= rules.ask
            {
                unbacked = true;
            }
            let proved_for_review = proved || words_only || unbacked || store_keeps_it;
            // If selective multi-file peek confirmed negative file content (logs/code/license/exec)
            // on an uncataloged non-save-named folder, do not spam REVIEW.
            let peek_vetoed_review = rules.is_on("peek_negative_content")
                && !cat_match.is_exact
                && !disk.leaf_is_save_named
                && disk.values[18] < -0.5;
            // Being inside a game's install is no reason to ask by itself: Once Human left
            // its fonts, mouse cursors, a weapon video and patch caches in REVIEW, 13
            // folders at up to 0.975 (a Windows PC, Dec 2026).
            let save_sign = disk.leaf_is_save_named
                || disk.values[6] > 0.0
                || disk.values[7] > 0.5
                || disk.values[18] > 0.5;
            let install_data = rules.is_on("install_data")
                && !cat_match.is_exact
                && !save_sign
                && install_rel
                    .as_deref()
                    .is_some_and(|rel| !rel.split('/').any(segment_is_save_named));
            let review_plausible = cat_match.is_exact
                || store_keeps_it
                || out.used_hard_guard == Some("empty_folder_wait")
                || out.p_full.unwrap_or(out.p_route) >= rules.faint;
            let own_copy = rules.is_on("dated_copy") && !cat_match.is_exact && is_dated_copy(&cp);
            let keep_finding = match out.decision {
                _ if model_asks => true,
                _ if own_copy => false,
                Decision::Track => proved,
                Decision::Review => {
                    proved_for_review && !peek_vetoed_review && !install_data && review_plausible
                }
                Decision::Reject => false,
            };
            let discard_reason = match out.decision {
                Decision::Reject => None,
                _ if keep_finding => None,
                _ if own_copy => Some("dated_copy"),
                Decision::Track => Some("no_game_proof"),
                Decision::Review if !proved_for_review => Some("no_game_proof"),
                Decision::Review if peek_vetoed_review => Some("peek_negative_content"),
                Decision::Review if install_data => Some("install_data"),
                Decision::Review => Some("low_probability"),
            };
            let is_container = out.explorer_action == ExplorerAction::Descend && descend;
            let outcome = if is_container {
                "descend"
            } else if keep_finding {
                "listed"
            } else if discard_reason.is_some() {
                "discarded"
            } else {
                "rejected"
            };
            if let Some(log) = self.visited_log.as_mut() {
                log.push(VisitedRowJson {
                    path: path.clone(),
                    virtual_path: vpath.clone(),
                    canonical_path: cp.canonical_str.clone(),
                    depth,
                    dangerous_zone: root.dangerous,
                    decision: out.decision.as_str(),
                    explorer_action: format!("{:?}", out.explorer_action).to_uppercase(),
                    outcome,
                    p_route: out.p_route,
                    p_full: out.p_full,
                    p_descend: out.p_descend,
                    hard_guard: out.used_hard_guard,
                    peek_tag: peek_tag.clone(),
                    slug: cat_match.slug.clone(),
                    from_catalog: cat_match.from_catalog,
                    files: disk.files,
                    subdirs: disk.subdirs,
                    total_bytes: disk.total_bytes,
                });
            }
            if outcome == "rejected" {
                self.stats.rejected += 1;
            }
            // A folder the walk goes into may be the save itself, split in folders that mean
            // nothing on their own. When nothing inside is one, the folder is offered.
            let as_unit = is_container
                && keep_finding
                && disk.files > 0
                && p_now >= rules.ask
                && !is_dangerous_root_canon(&cp);
            if is_container {
                self.stats.descend_containers += 1;
            }
            let mut unit = None;
            if as_unit || !is_container && (keep_finding || discard_reason.is_some()) {
                let mut peek_names: Vec<String> = disk
                    .identity
                    .mapped
                    .iter()
                    .chain(disk.identity.fields.iter())
                    .take(6)
                    .cloned()
                    .collect();
                peek_names.extend(
                    disk.identity
                        .appids
                        .iter()
                        .take(3)
                        .map(|a| format!("appid:{a}")),
                );
                let finding = ExploreFinding {
                    path: path.clone(),
                    virtual_path: vpath,
                    canonical_path: cp.canonical_str.clone(),
                    slug: cat_match.slug,
                    from_catalog: cat_match.from_catalog,
                    is_catalog_exact: cat_match.is_exact,
                    dangerous_zone: root.dangerous,
                    leaf_is_save_named: disk.leaf_is_save_named,
                    depth,
                    decision: out.decision,
                    p_route: out.p_route,
                    p_full: out.p_full,
                    hard_guard: out.used_hard_guard,
                    peek_tag,
                    peek_names,
                    discard_reason,
                    files: disk.files,
                    subdirs: disk.subdirs,
                    total_bytes: disk.total_bytes,
                };
                if as_unit {
                    unit = Some(finding);
                } else if keep_finding {
                    self.findings.push(finding);
                } else {
                    self.discarded.push(finding);
                }
            }

            if descend {
                let before = self.findings.len();
                self.walk_children(&path, root, depth + 1, listed_only || bulky);
                if self.findings.len() == before {
                    self.findings.extend(unit);
                }
            }
        }
    }
}

// ---- unreal project logs

/// The Unreal project folder a folder sits in: the parent of the `Saved` at or above
/// it, at most three levels up (`<Project>\Saved\SaveGames\<id>`).
fn unreal_project_of(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .take(4)
        .find(|a| {
            a.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Saved"))
        })
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

/// How much of a log is read. The online subsystem says its appid during startup:
/// 6 KB in on Age of Darkness, 143 KB on Satisfactory, after its plugin list.
const UNREAL_LOG_HEAD: u64 = 512 * 1024;

/// The Steam appid of the Unreal project `dir` is in, read from its log.
pub(crate) fn unreal_app_id_of(dir: &Path) -> Option<u64> {
    unreal_log_appid(&unreal_project_of(dir)?)
}

/// The Steam appid an Unreal project's log names (`LogOnline: STEAM: [AppId: 1426450]`).
/// The project's own log first, then any other one but the embedded browser's.
fn unreal_log_appid(project: &Path) -> Option<u64> {
    use std::io::Read;
    let logs = project.join("Saved").join("Logs");
    let name = project.file_name()?.to_string_lossy().to_string();
    let mut files = vec![logs.join(format!("{name}.log"))];
    if let Ok(rd) = fs::read_dir(&logs) {
        let mut others: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                n.ends_with(".log") && !n.starts_with("cef") && *p != files[0]
            })
            .take(8)
            .collect();
        others.sort();
        files.extend(others);
    }
    for f in files {
        let Ok(file) = fs::File::open(&f) else {
            continue;
        };
        let mut head = Vec::new();
        if file.take(UNREAL_LOG_HEAD).read_to_end(&mut head).is_err() {
            continue;
        }
        if let Some(id) = appid_in_log(&String::from_utf8_lossy(&head)) {
            return Some(id);
        }
    }
    None
}

/// The first `AppId: <n>` in a log. 480 is Valve's shared test app, which a build
/// still in development reports for every game.
fn appid_in_log(text: &str) -> Option<u64> {
    let mut rest = text;
    while let Some(at) = rest.find("AppId") {
        rest = &rest[at + "AppId".len()..];
        let digits: String = rest
            .trim_start_matches([':', ' ', '=', '['])
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if (3..=9).contains(&digits.len()) {
            if let Ok(id) = digits.parse::<u64>() {
                if id != 480 {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn norm_cmp_path(p: &Path) -> String {
    let s = fs::canonicalize(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");
    let stripped = s.strip_prefix("//?/").unwrap_or(&s);
    stripped.trim_end_matches('/').to_lowercase()
}

/// Leaves no TRACK inside another TRACK: one folder is one save, and a save inside a
/// save would upload the same files twice and restore them from two places.
///
/// Within one game it keeps the folder named for saves (`GameDir` against
/// `GameDir/Saves`). Between two games it keeps the outer folder, which already
/// carries the inner one's files: `Call of Duty\players\<id>` (Modern Warfare) holds
/// `SteamCloud` (Warzone), and the user's hoardd keeps only the outer one too. An
/// outer folder holding two or more other games is a shared place rather than a save,
/// and it goes instead.
fn dedupe_nested_tracks(findings: &mut Vec<ExploreFinding>) -> usize {
    let track_indices: Vec<(usize, String)> = findings
        .iter()
        .enumerate()
        .filter(|(_, f)| f.decision == Decision::Track)
        .map(|(i, f)| (i, norm_cmp_path(&f.path)))
        .collect();

    let other_games_inside = |pi: usize, p_norm: &str| -> usize {
        let prefix = format!("{p_norm}/");
        track_indices
            .iter()
            .filter(|(ci, c_norm)| {
                *ci != pi && c_norm.starts_with(&prefix) && findings[*ci].slug != findings[pi].slug
            })
            .map(|(ci, _)| findings[*ci].slug.as_str())
            .collect::<HashSet<_>>()
            .len()
    };

    let inside: Vec<(usize, usize, bool)> = track_indices
        .iter()
        .flat_map(|(pi, p_norm)| {
            let prefix = format!("{p_norm}/");
            track_indices
                .iter()
                .filter(move |(ci, c_norm)| ci != pi && c_norm.starts_with(&prefix))
                .map(|(ci, _)| {
                    let (parent, child) = (&findings[*pi], &findings[*ci]);
                    let outer_goes = if parent.slug != child.slug && child.from_catalog {
                        other_games_inside(*pi, p_norm) >= 2
                    } else {
                        // `GameDir` -> `GameDir/Saves`, but not `Saves` -> `Saves/SaveList`.
                        !parent.leaf_is_save_named && child.leaf_is_save_named
                    };
                    (*pi, *ci, outer_goes)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut drop_set: HashSet<usize> = inside.iter().filter(|x| x.2).map(|x| x.0).collect();
    // Only an outer folder that stays covers what is in it. Forza Horizon 6 keeps two saves
    // side by side: one of them sent the outer folder away, and the outer folder the other.
    let covered: Vec<usize> = inside
        .iter()
        .filter(|(outer, _, _)| !drop_set.contains(outer))
        .map(|(_, inner, _)| *inner)
        .collect();
    drop_set.extend(covered);

    if drop_set.is_empty() {
        return 0;
    }
    let removed = drop_set.len();
    let mut idx = 0usize;
    findings.retain(|_| {
        let keep = !drop_set.contains(&idx);
        idx += 1;
        keep
    });
    removed
}

/// Prunes redundant REVIEW entries without ever removing a TRACK:
/// 1) Any REVIEW that is a strict parent directory of a more specific TRACK or REVIEW,
///    unless the catalogue knows of a save right in it.
/// 2) Any REVIEW inside a TRACK of the same game: that folder is being kept already.
/// 3) Empty/stub REVIEW folders (`empty_folder_wait` / `catalog_exact_no_silent_reject`) for
///    a catalog game that already has a live TRACK folder elsewhere.
fn prune_redundant_reviews(findings: &mut Vec<ExploreFinding>) -> usize {
    let norm_paths: Vec<String> = findings.iter().map(|f| norm_cmp_path(&f.path)).collect();
    let tracked_slugs: HashSet<&str> = findings
        .iter()
        .filter(|f| {
            f.decision == Decision::Track
                && f.from_catalog
                && (f.is_catalog_exact || f.leaf_is_save_named)
        })
        .map(|f| f.slug.as_str())
        .collect();

    let mut drop_set: HashSet<usize> = HashSet::new();
    for (i, f) in findings.iter().enumerate() {
        if f.decision != Decision::Review {
            continue;
        }
        let prefix = format!("{}/", norm_paths[i]);
        let has_specific_child = f.hard_guard != Some(AMONG_GAME_FILES)
            && norm_paths
                .iter()
                .enumerate()
                .any(|(j, np)| j != i && np.starts_with(&prefix));
        let kept_already = findings.iter().enumerate().any(|(j, outer)| {
            outer.decision == Decision::Track
                && (outer.slug == f.slug || !f.from_catalog)
                && norm_paths[i].starts_with(&format!("{}/", norm_paths[j]))
        });
        if has_specific_child || kept_already {
            drop_set.insert(i);
            continue;
        }
        if f.from_catalog
            && tracked_slugs.contains(f.slug.as_str())
            && matches!(
                f.hard_guard,
                Some("empty_folder_wait" | "catalog_exact_no_silent_reject")
            )
        {
            drop_set.insert(i);
        }
    }

    if drop_set.is_empty() {
        return 0;
    }
    let removed = drop_set.len();
    let mut idx = 0usize;
    findings.retain(|_| {
        let keep = !drop_set.contains(&idx);
        idx += 1;
        keep
    });
    removed
}

#[derive(Debug, Serialize)]
struct VisitedRowJson {
    /// The folder on this disk; `virtual_path` is how the model reads it (inside a
    /// Wine prefix, the Windows path the game sees).
    #[serde(skip)]
    path: PathBuf,
    virtual_path: String,
    canonical_path: String,
    depth: usize,
    dangerous_zone: bool,
    decision: &'static str,
    explorer_action: String,
    /// `listed`, `discarded`, `descend` or `rejected`.
    outcome: &'static str,
    p_route: f32,
    p_full: Option<f32>,
    p_descend: Option<f32>,
    hard_guard: Option<&'static str>,
    peek_tag: Option<String>,
    slug: String,
    from_catalog: bool,
    files: usize,
    subdirs: usize,
    total_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(
        path: &Path,
        slug: &str,
        from_catalog: bool,
        decision: Decision,
        p: f32,
    ) -> ExploreFinding {
        let virtual_path = path.to_string_lossy().to_string();
        ExploreFinding {
            path: path.to_path_buf(),
            canonical_path: canonicalize_path(&virtual_path).canonical_str,
            virtual_path,
            slug: slug.to_string(),
            from_catalog,
            is_catalog_exact: from_catalog,
            dangerous_zone: false,
            leaf_is_save_named: false,
            depth: 3,
            decision,
            p_route: p,
            p_full: Some(p),
            hard_guard: None,
            peek_tag: None,
            peek_names: Vec::new(),
            discard_reason: None,
            files: 1,
            subdirs: 0,
            total_bytes: 1,
        }
    }

    fn slug_of(path: &str) -> String {
        derive_slug_from_canon(&canonicalize_path(path))
    }

    /// Walks a made-up Windows disk and returns what would be offered.
    fn offered(disk: &Path, root: &str, installed: bool) -> Vec<(String, Decision)> {
        let model = super::super::store::embedded_model();
        static BOOK: std::sync::OnceLock<CatalogBook> = std::sync::OnceLock::new();
        let mut explorer = Explorer {
            model: &model,
            book: BOOK.get_or_init(|| CatalogBook::from_catalog(OS_WINDOWS)),
            os_kind: OS_WINDOWS,
            sandbox_root: Some(disk.to_path_buf()),
            excluded: Vec::new(),
            skip: Vec::new(),
            visited_paths: HashSet::new(),
            unreal_appids: HashMap::new(),
            retrobats: Vec::new(),
            findings: Vec::new(),
            discarded: Vec::new(),
            visited_log: Some(Vec::new()),
            stats: ExploreStats::default(),
        };
        let path = disk.join(root);
        explorer.walk_root(&if installed {
            ExploreRoot::install(path.clone(), None)
        } else {
            ExploreRoot::at(path.clone())
        });
        settle_unlisted(&mut explorer.findings);
        lift_out_of_profiles(&mut explorer.findings);
        let _ = dedupe_nested_tracks(&mut explorer.findings);
        let _ = prune_redundant_reviews(&mut explorer.findings);
        let mut out: Vec<(String, Decision)> = explorer
            .findings
            .iter()
            .map(|f| {
                let rel = f.path.strip_prefix(&path).unwrap();
                (rel.to_string_lossy().replace('\\', "/"), f.decision)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn write(disk: &Path, file: &str, head: &[u8], len: usize) {
        let path = disk.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut body = head.to_vec();
        let mut x = 0x9e37_79b9_u32;
        while body.len() < len {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            body.push(x as u8);
        }
        fs::write(path, body).unwrap();
    }

    #[test]
    fn a_games_own_data_is_not_offered_from_its_install() {
        // Not under the system temp folder: the walk never keeps a save from there.
        let disk = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let game = "Program Files (x86)/Steam/steamapps/common/Once Human";
        let put = |file: &str, head: &[u8], len: usize| {
            write(disk.path(), &format!("{game}/{file}"), head, len)
        };
        put("ccmini/db/common/000009.log", b"", 80);
        put("ccmini/res/res_db/CURRENT", b"MANIFEST-000004\n", 16);
        put("Documents/baking_ppk/6b2984fbe74926201bb9d1c0", b"", 8828);
        put(
            "Documents/CloudGame/cloud_game_init_finish",
            b"1797880207.3761349",
            18,
        );
        put("Documents/db_py32/id_buck", b"", 42_000);
        put("Documents/db_py32/user_data_stor", b"", 26_000);
        for f in ["new_0", "new_pkg", "old_0", "old_pkg"] {
            put(
                &format!("Documents/patch_download/patch_data_v2/{f}"),
                b"",
                3230,
            );
        }
        put(
            "res/effect/weapon/gun/sg/a.mp4",
            b"\0\0\0\x18ftypmp42",
            90_000,
        );
        put(
            "res/font/droidsansfallback.ttf",
            b"\0\x01\0\0\0\x0f",
            90_000,
        );
        put("res/ui/font/h73bold.ttf", b"\0\x01\0\0\0\x0f", 90_000);
        put("res/ui/font/h73light.ttf", b"\0\x01\0\0\0\x0f", 90_000);
        put(
            "res/ui/cursor/hud_icon_mouse.cur",
            b"\0\0\x02\0\x01\0",
            4286,
        );
        assert_eq!(offered(disk.path(), game, true), []);

        // A folder that says what it is still gets through.
        put("SaveGames/slot_1.sav", b"", 60_000);
        put("SaveGames/slot_2.sav", b"", 60_000);
        let found = offered(disk.path(), game, true);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "SaveGames");
    }

    #[test]
    fn a_save_kept_one_steam_id_down_is_kept_from_the_games_folder() {
        // Not under the system temp folder: the walk never keeps a save from there.
        let disk = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = "Users/u/Saved Games";
        let game = "Surviving Mars Relaunched";
        let play = |player: &str| {
            for (f, len) in [("account.dat", 5782), ("6464.savegame.sav", 2_000_000)] {
                let path = disk.path().join(root).join(game).join(player).join(f);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::File::create(path).unwrap().set_len(len).unwrap();
            }
        };
        play("76561197960271872");
        for day in ["2026.10.03-09.35.51.457", "2026.10.13-14.32.02.267"] {
            let copy = format!("{root}/Stalker2/Backups/76561197960271872/{day}/a.sav");
            write(disk.path(), &copy, b"", 60_000);
        }
        let kept = [(game.to_string(), Decision::Track)];
        assert_eq!(offered(disk.path(), root, false), kept);
        // A second account on the same PC is covered by the same folder.
        play("76561197960287930");
        assert_eq!(offered(disk.path(), root, false), kept);
    }

    #[test]
    fn a_sure_save_nothing_else_backs_is_never_dropped_in_silence() {
        let disk = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let put = |f: String| {
            write(
                disk.path(),
                &f,
                b"\x00\x01\x00\x00\xff\xff\xff\xff\x01",
                40_000,
            )
        };
        // Unity's own folder: kept.
        let low = "Users/u/AppData/LocalLow";
        let store = "Moon Studios/NoRestForTheWicked/DataStore";
        for f in ["Account_76561197960271872.dat", "57c2a5273_Slot_0.dat"] {
            put(format!("{low}/{store}/{f}"));
        }
        assert_eq!(
            offered(disk.path(), low, false),
            [(store.to_string(), Decision::Track)]
        );
        // Anywhere else it is kept or asked about, as sure as the model is, and once.
        let docs = "Users/u/Documents";
        let profiles = "Rockstar Games/Red Dead Redemption 2/Profiles";
        for f in ["SRDR30000", "SRDR30001", "Player", "ProfileSettings"] {
            put(format!("{docs}/{profiles}/AE5E2B3F/{f}"));
        }
        let asked = offered(disk.path(), docs, false);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].0.starts_with(profiles));
    }

    /// A sure yes in Documents is asked about first, and with nothing to back the question
    /// nobody was asked: Call of Duty at 0.98, Tomb Raider at 0.96 (Windows PCs, Dec 2026).
    #[test]
    fn a_sure_save_in_documents_is_asked_about() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let save = "Users/u/Documents/Call of Duty/players/76561197960271872";
        for (file, len) in [
            ("favoritesettings.2.cdb", 519),
            ("g.1.0.b0", 10_462),
            ("g.1.0.b1", 10_457),
            ("g.1.0.l.m", 2),
            ("g.1.0.l.txt", 7_723),
            ("g.1.0.l.txt0", 7_723),
            ("g.1.0.m", 2),
            ("g.cod24.1.0.b0", 231),
        ] {
            write(
                disk,
                &format!("{save}/{file}"),
                b"\x00\x01\x00\xff\xff",
                len,
            );
        }
        let at = WindowsPlaces {
            home: Some(disk.join("Users/u")),
            ..WindowsPlaces::default()
        };
        let (asked, _) = windows_tour(disk, &at);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].ends_with(save), "{asked:?}");
    }

    #[test]
    fn a_folder_is_named_by_its_title_never_by_a_version_an_id_or_a_place() {
        let larp = r"C:\Users\u\AppData\Local\larp\data\7952987A\saves\0009000000000001\00000000-0000-0000-0000-00007952987a";
        assert_eq!(
            slug_of(&format!(r"{larp}\Player~333dc56ddffd8ea0\v7")),
            "larp"
        );
        assert_eq!(
            slug_of(&format!(r"{larp}\SARC0015~f3ad35e1a05a7da0\v110")),
            "larp"
        );
        assert_eq!(
            slug_of(r"C:\Users\u\AppData\Roaming\Goldberg UplayEmu Saves\4553"),
            UNNAMED
        );
        assert_eq!(
            slug_of(r"C:\Users\u\AppData\Local\HumanitZ\Saved\SaveGames"),
            "humanitz"
        );
        assert_eq!(
            slug_of(r"C:\Users\u\Documents\Anno 1800\accounts"),
            "anno 1800"
        );
        assert_eq!(
            slug_of(r"C:\Users\u\AppData\LocalLow\Studio\Spacefarer\user_1234\1.0.3"),
            "spacefarer"
        );
        assert_eq!(
            slug_of("/home/u/.local/share/Planet S/saves/v2"),
            "planet s"
        );

        for v in ["v7", "v110", "r2", "1.0.3", "version3"] {
            assert!(is_version_name(v), "{v}");
        }
        for not in ["4553", "rune", "v", "valheim", "ver", "2048"] {
            assert!(!is_version_name(not), "{not}");
        }
    }

    #[test]
    fn the_pieces_of_one_unlisted_game_become_one_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp
            .path()
            .join("larp/data/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a");
        let pieces = [
            ("Player~333dc56ddffd8ea0/v7", Decision::Track, 0.916),
            ("SARC0000~f3a9b4e1a0576c96/v1", Decision::Track, 0.879),
            ("SARC0015~f3ad35e1a05a7da0/v110", Decision::Track, 0.879),
            (
                "SettingsProfileSettings~0b4e25fca06268d0/v6",
                Decision::Review,
                0.546,
            ),
        ];
        let mut findings = Vec::new();
        for (rel, decision, p) in pieces {
            let dir = user.join(rel);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("manifest"), b"x").unwrap();
            let f = finding(&dir, "", false, decision, p);
            let slug = derive_slug_from_canon(&canonicalize_path(&f.virtual_path));
            findings.push(ExploreFinding { slug, ..f });
        }
        let nameless = tmp.path().join("Goldberg UplayEmu Saves/4553");
        std::fs::create_dir_all(&nameless).unwrap();
        findings.push(finding(&nameless, UNNAMED, false, Decision::Track, 0.928));

        settle_unlisted(&mut findings);

        let larp: Vec<_> = findings.iter().filter(|f| f.slug == "larp").collect();
        assert_eq!(larp.len(), 1, "one game, one folder: {findings:#?}");
        assert_eq!(larp[0].path, user);
        assert_eq!(larp[0].decision, Decision::Track);
        assert_eq!(larp[0].files, 4);
        assert_eq!(title_of(larp[0]).as_deref(), Some("larp"));

        let n = findings.iter().find(|f| f.path == nameless).unwrap();
        assert_eq!(
            n.decision,
            Decision::Review,
            "nothing names it, so it never tracks alone"
        );
    }

    #[test]
    fn a_save_kept_per_profile_is_kept_from_its_save_folder() {
        // Not under the system temp folder: the walk never keeps a save from there.
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let saves = tmp.path().join("larp/data/7952987A/saves");
        let user = saves.join("0009000000000001/00000000-0000-0000-0000-00007952987a");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("manifest"), b"x").unwrap();
        // A console emulator keys saves by title and user numbers: `save` there holds
        // every game, so it is never where one of them is kept from.
        let emu = tmp.path().join("Ryujinx/bis/user/save/0000000000000001/0");
        std::fs::create_dir_all(&emu).unwrap();
        let mars = tmp.path().join("Saved Games/Surviving Mars Relaunched");
        let player = mars.join("76561197960271872");
        std::fs::create_dir_all(&player).unwrap();
        let mut findings = vec![
            finding(&user, "larp", false, Decision::Track, 0.916),
            finding(&emu, "ryujinx", false, Decision::Track, 0.9),
            finding(&mars, "surviving mars", false, Decision::Review, 0.866),
            finding(&player, "surviving mars", false, Decision::Track, 0.983),
        ];

        lift_out_of_profiles(&mut findings);

        let kept: Vec<_> = findings
            .iter()
            .filter(|f| f.path.starts_with(&mars))
            .map(|f| (f.path.clone(), f.decision))
            .collect();
        assert_eq!(kept, [(mars, Decision::Track)], "one folder, one finding");

        let larp = findings.iter().find(|f| f.slug == "larp").unwrap();
        assert_eq!(larp.path, saves, "the next profile lands beside the first");
        assert_eq!(larp.decision, Decision::Track);
        assert!(findings.iter().any(|f| f.path == emu));
        assert!(is_profile_key("76561197960287930"));
        assert!(is_profile_key("{00000000-0000-0000-0000-00007952987a}"));
        assert!(!is_profile_key("0009000000000001"));
    }

    #[test]
    fn an_unreal_project_is_named_by_the_appid_its_log_gives() {
        assert_eq!(
            appid_in_log("LogOnline: STEAM: [AppId: 1426450] Client API initialized 1"),
            Some(1426450)
        );
        assert_eq!(appid_in_log("LogSteamShared: AppId=526870"), Some(526870));
        assert_eq!(
            appid_in_log("LogOnline: STEAM: [AppId: 480] then nothing"),
            None
        );
        assert_eq!(appid_in_log("no id here, AppId: x"), None);

        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("Achilles");
        let saves = project.join("Saved/SaveGames");
        let logs = project.join("Saved/Logs");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("cef3.log"), "AppId: 999999").unwrap();
        let mut log = "LogInit: plugin line\n".repeat(400);
        log.push_str("LogOnline: STEAM: [AppId: 1426450] Client API initialized 1\n");
        std::fs::write(logs.join("Achilles.log"), log).unwrap();

        assert_eq!(
            unreal_project_of(&saves).as_deref(),
            Some(project.as_path())
        );
        assert_eq!(unreal_log_appid(&project), Some(1426450));
        assert_eq!(unreal_project_of(&tmp.path().join("Achilles/Config")), None);
    }

    /// Walks one save root of a made-up machine with the model that ships. `disk` is
    /// that machine's `C:\` or `/`.
    fn walk_made_up(
        os_kind: u8,
        disk: &Path,
        root: &Path,
        appid: Option<u64>,
        retrobats: Vec<RetroBat>,
    ) -> Vec<(String, String, Decision)> {
        let model = crate::ai_triage::active_model();
        let book = CatalogBook::from_catalog(os_kind);
        let mut explorer = Explorer {
            model: &model,
            book: &book,
            os_kind,
            sandbox_root: Some(disk.to_path_buf()),
            excluded: Vec::new(),
            skip: Vec::new(),
            visited_paths: HashSet::new(),
            unreal_appids: HashMap::new(),
            retrobats,
            findings: Vec::new(),
            discarded: Vec::new(),
            visited_log: None,
            stats: ExploreStats::default(),
        };
        explorer.walk_root(&ExploreRoot {
            context_appid: appid,
            ..ExploreRoot::at(root.to_path_buf())
        });
        prune_redundant_reviews(&mut explorer.findings);
        explorer
            .findings
            .iter()
            .map(|f| {
                let rel = f.path.strip_prefix(root).unwrap();
                let rel = rel.to_string_lossy().replace('\\', "/");
                (f.slug.clone(), rel, f.decision)
            })
            .collect()
    }

    /// Two games keep their saves in `Lollipop\Saved`: Lollipop Chainsaw RePOP, which
    /// is the one the catalogue lists there, and Vampire: The Masquerade - Justice.
    #[test]
    fn the_appid_tells_apart_two_games_that_share_a_folder() {
        let lollipop = hoard_manifest::ludusavi::find_by_slug("lollipop-chainsaw-repop")
            .and_then(|e| e.steam_app_id)
            .expect("in the catalogue");
        let make = |local: &Path, appid: Option<u64>| {
            let saved = local.join("Lollipop/Saved");
            fs::create_dir_all(saved.join("SaveGames")).unwrap();
            let mut save = b"GVAS".to_vec();
            save.extend((0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
            fs::write(saved.join("SaveGames/SaveSlot0.sav"), save).unwrap();
            if let Some(id) = appid {
                fs::create_dir_all(saved.join("Logs")).unwrap();
                let line = format!("LogOnline: STEAM: [AppId: {id}] Client API initialized 1\n");
                fs::write(saved.join("Logs/Lollipop.log"), line).unwrap();
            }
        };
        let found = |slug: &str| {
            let saves = "Lollipop/Saved/SaveGames".to_string();
            vec![(slug.to_string(), saves, Decision::Track)]
        };

        for (appid, slug) in [
            (Some(2_431_700), "vampire-the-masquerade-justice"),
            (Some(lollipop), "lollipop-chainsaw-repop"),
            (None, "lollipop-chainsaw-repop"),
        ] {
            let disk = tempfile::tempdir().unwrap();
            let local = disk.path().join("Users/me/AppData/Local");
            make(&local, appid);
            let got = walk_made_up(OS_WINDOWS, disk.path(), &local, None, Vec::new());
            assert_eq!(got, found(slug), "Windows, log says {appid:?}");

            let Some(id) = appid else { continue };
            let disk = tempfile::tempdir().unwrap();
            let local = disk.path().join(format!(
                "home/deck/.local/share/Steam/steamapps/compatdata/{id}/pfx/drive_c/users/steamuser/AppData/Local"
            ));
            make(&local, None);
            let got = walk_made_up(OS_LINUX, disk.path(), &local, Some(id), Vec::new());
            assert_eq!(got, found(slug), "Proton prefix {id}");
        }
    }

    #[test]
    fn a_retrobat_is_left_to_the_emulator_rules() {
        let disk = tempfile::tempdir().unwrap();
        let games = disk.path().join("Games");
        let dir = games.join("RetroBat");
        fs::create_dir_all(dir.join("emulationstation")).unwrap();
        let cfg = dir.join("emulationstation/emulatorLauncher.cfg");
        fs::write(cfg, "saves=.\\..\\saves\n").unwrap();
        for save in ["snes/Chrono Trigger.srm", "gba/Emerald.srm"] {
            let save = dir.join("saves").join(save);
            fs::create_dir_all(save.parent().unwrap()).unwrap();
            fs::write(save, vec![7u8; 8192]).unwrap();
        }
        let walk = |retrobats| walk_made_up(OS_WINDOWS, disk.path(), &games, None, retrobats);
        assert!(
            !walk(Vec::new()).is_empty(),
            "the model takes the tree for a save, which is why it is kept out"
        );
        assert_eq!(walk(vec![RetroBat::at(&dir).unwrap()]), Vec::new());
    }

    /// With the built-in model, which has never seen a `.ppst` and rejects them all.
    #[test]
    fn an_emulators_states_are_a_save_once_there_is_one() {
        let of = |dir: &str, files: &[(&str, &[u8])]| {
            let disk = tempfile::tempdir().unwrap();
            let docs = disk.path().join("Users/ana/Documents");
            fs::create_dir_all(docs.join(dir)).unwrap();
            for (file, head) in files {
                write(&docs, &format!("{dir}/{file}"), head, 300_000);
            }
            let found = offered(disk.path(), "Users/ana/Documents", false);
            found.into_iter().find(|(at, _)| at == dir).map(|(_, d)| d)
        };
        let (psp, ps2) = ("PPSSPP/PSP/PPSSPP_STATE", "PCSX2/sstates");
        let state = ("ULUS10160_1.03_0.ppst", &b"\x05\0\0\0\x02\0\0\0"[..]);
        let picture = ("ULUS10160_1.03_0.jpg", &b"\xff\xd8\xff\xe0"[..]);
        assert_eq!(of(psp, &[state]), Some(Decision::Track));
        assert_eq!(of(psp, &[state, picture]), Some(Decision::Track));
        // A zip, which is what it doubts.
        let zipped = ("SLUS-20312 (5B2C1F4A).01.p2s", &b"PK\x03\x04"[..]);
        assert!(of(ps2, &[zipped]).is_some());

        for (dir, files) in [
            (psp, vec![]),
            (psp, vec![picture]),
            (psp, vec![("load_undo.ppst", state.1)]),
            (psp, vec![("log.txt", &b"Loading"[..])]),
            ("Old/PPSSPP_STATE", vec![state, picture]),
        ] {
            assert_eq!(of(dir, &files), None, "{dir} {files:?}");
        }
    }

    #[test]
    fn a_lone_version_folder_is_kept_by_the_folder_that_outlives_it() {
        let tmp = tempfile::tempdir().unwrap();
        let slot = tmp.path().join("Spacegame/profiles/Player~333dc56d");
        let piece = slot.join("v7");
        std::fs::create_dir_all(&piece).unwrap();
        let mut findings = vec![finding(&piece, "spacegame", false, Decision::Track, 0.9)];
        settle_unlisted(&mut findings);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].path, slot);

        // Pieces whose only shared folder is the title folder are not joined there:
        // inside an install folder that would be the whole install. Each one still
        // leaves its version folder.
        let game = tmp.path().join("Othergame");
        let (a, b) = (game.join("0001/v1"), game.join("0002/v2"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut findings = vec![
            finding(&a, "othergame", false, Decision::Track, 0.9),
            finding(&b, "othergame", false, Decision::Track, 0.9),
        ];
        settle_unlisted(&mut findings);
        let mut paths: Vec<_> = findings.iter().map(|f| f.path.clone()).collect();
        paths.sort();
        assert_eq!(paths, vec![game.join("0001"), game.join("0002")]);
    }

    #[test]
    fn a_save_is_never_kept_inside_another() {
        let tmp = tempfile::tempdir().unwrap();
        let cod = tmp.path().join("Call of Duty/players/76561197960287930");
        let warzone = cod.join("SteamCloud");
        std::fs::create_dir_all(&warzone).unwrap();
        let mut findings = vec![
            finding(
                &cod,
                "call-of-duty-modern-warfare-4",
                true,
                Decision::Track,
                0.991,
            ),
            finding(
                &warzone,
                "call-of-duty-warzone-2-0",
                true,
                Decision::Track,
                0.991,
            ),
        ];
        dedupe_nested_tracks(&mut findings);
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].path, cod,
            "the outer folder already carries the inner one"
        );

        // A folder holding two other games is a shared place, not a save.
        let shared = tmp.path().join("Publisher");
        let (one, two) = (shared.join("One/Saves"), shared.join("Two/Saves"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let mut findings = vec![
            finding(&shared, "publisher-game", true, Decision::Track, 0.9),
            finding(&one, "one", true, Decision::Track, 0.99),
            finding(&two, "two", true, Decision::Track, 0.99),
        ];
        dedupe_nested_tracks(&mut findings);
        let mut slugs: Vec<_> = findings.iter().map(|f| f.slug.as_str()).collect();
        slugs.sort();
        assert_eq!(slugs, vec!["one", "two"]);
    }

    /// A tree with a game in it twice, one of them in a folder the user excluded.
    fn visited(root: &Path, excluded: &[PathBuf]) -> Vec<PathBuf> {
        let model = super::super::active_model();
        let book = CatalogBook::from_catalog(OS_LINUX);
        let mut explorer = Explorer {
            model: &model,
            book: &book,
            os_kind: OS_LINUX,
            sandbox_root: None,
            excluded: excluded
                .iter()
                .filter_map(|p| p.canonicalize().ok())
                .collect(),
            skip: Vec::new(),
            visited_paths: HashSet::new(),
            unreal_appids: HashMap::new(),
            retrobats: Vec::new(),
            findings: Vec::new(),
            discarded: Vec::new(),
            visited_log: Some(Vec::new()),
            stats: ExploreStats::default(),
        };
        explorer.walk_root(&ExploreRoot::at(root.to_path_buf()));
        let found = explorer.findings.into_iter().map(|f| f.path);
        let log = explorer.visited_log.unwrap_or_default();
        log.into_iter().map(|v| v.path).chain(found).collect()
    }

    #[test]
    fn an_excluded_folder_is_neither_read_nor_judged() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("share");
        for dir in ["Hades/Saves", "Old/Hades/Saves"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("Profile1.sav"), [7u8; 4096]).unwrap();
        }
        let inside = |seen: &[PathBuf], dir: &Path| seen.iter().any(|p| p.starts_with(dir));
        let old = root.join("Old");

        let all = visited(&root, &[]);
        assert!(inside(&all, &old) && inside(&all, &root.join("Hades")));

        let seen = visited(&root, std::slice::from_ref(&old));
        assert!(!inside(&seen, &old), "{seen:?}");
        assert!(inside(&seen, &root.join("Hades")));

        assert!(visited(&root, &[tmp.path().to_path_buf()]).is_empty());
        // Gone from the disk, it keeps nothing out.
        assert_eq!(visited(&root, &[root.join("Gone")]).len(), all.len());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_excluded_by_its_real_path_is_met_through_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        fs::create_dir_all(real.join("Old/Saves")).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let excluded = [real.join("Old").canonicalize().unwrap()];
        assert_eq!(
            excluded_under(&link, &excluded),
            Some(vec![link.join("Old")])
        );
        assert_eq!(excluded_under(&link.join("Old/Saves"), &excluded), None);
    }

    // ---- where the walk looks

    /// Walks `roots` with the PC's disk at `disk`. Returns what it tracks or asks
    /// about, as `game folder`, and every folder it looked at.
    fn tour(disk: &Path, os_kind: u8, roots: &[ExploreRoot]) -> (Vec<String>, Vec<String>) {
        tour_by(Rules::default(), disk, os_kind, roots)
    }

    /// The same with the built-in model saying `rules` too.
    fn tour_by(
        rules: Rules,
        disk: &Path,
        os_kind: u8,
        roots: &[ExploreRoot],
    ) -> (Vec<String>, Vec<String>) {
        let mut model = super::super::store::embedded_model();
        model.rules = rules;
        let book = CatalogBook::from_catalog(os_kind);
        let mut explorer = Explorer {
            model: &model,
            book: &book,
            os_kind,
            sandbox_root: Some(disk.to_path_buf()),
            excluded: Vec::new(),
            skip: Vec::new(),
            visited_paths: HashSet::new(),
            unreal_appids: HashMap::new(),
            retrobats: Vec::new(),
            findings: Vec::new(),
            discarded: Vec::new(),
            visited_log: Some(Vec::new()),
            stats: ExploreStats::default(),
        };
        for r in roots {
            explorer.walk_root(r);
        }
        let rel = |p: &Path| {
            let rel = p.strip_prefix(disk).unwrap().to_string_lossy();
            rel.replace('\\', "/")
        };
        let found = explorer
            .findings
            .iter()
            .map(|f| format!("{} {}", f.slug, rel(&f.path)))
            .collect();
        let log = explorer.visited_log.unwrap_or_default();
        (found, log.iter().map(|v| rel(&v.path)).collect())
    }

    fn windows_tour(disk: &Path, at: &WindowsPlaces) -> (Vec<String>, Vec<String>) {
        windows_tour_by("{}", disk, at)
    }

    fn windows_tour_by(rules: &str, disk: &Path, at: &WindowsPlaces) -> (Vec<String>, Vec<String>) {
        let rules = Rules::from_json(rules.as_bytes()).unwrap();
        let book = CatalogBook::from_catalog(OS_WINDOWS);
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        add_windows_roots(at, &book, &rules, &mut roots, &mut seen);
        tour_by(rules, disk, OS_WINDOWS, &roots)
    }

    fn save_in(disk: &Path, folder: &str) {
        write(disk, &format!("{folder}/slot1.sav"), b"SAVE", 40_000);
    }

    /// On 90 Windows PCs, two thirds of the games Hoard had and the walk did not were in
    /// folders it never opened: `Documents` in OneDrive or on another disk, Steam outside
    /// `Program Files`, the Ubisoft launcher, a game's own folder in the home (Dec 2026).
    #[test]
    fn the_walk_looks_where_this_pc_really_keeps_things() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        for folder in [
            "Papers/My Games/Skyrim/Saves",
            "Papers/Klei/DoNotStarve/save",
            "Play/Steam/userdata/1234567/367520/remote",
            "Play/Steam/steamapps/common/Besiege/Besiege_Data/SavedMachines",
            "Shops/Ubisoft Game Launcher/savegames/6f8fb7ee-8a5e-4f1f-9f61-3f5d3b7ad8a1/2052",
            "Shops/Ubisoft Game Launcher/savegames/6f8fb7ee-8a5e-4f1f-9f61-3f5d3b7ad8a1/66088",
            "Users/ana/Zomboid/Saves",
            "Users/Public/Documents/Steam/RUNE/427520/remote",
        ] {
            save_in(disk, folder);
        }
        save_in(disk, "Users/ana/Taxes/Saves");
        let (found, visited) = windows_tour(
            disk,
            &WindowsPlaces {
                home: Some(disk.join("Users/ana")),
                documents: vec![disk.join("Papers")],
                steam: vec![disk.join("Play/Steam")],
                ubisoft: vec![disk.join("Shops/Ubisoft Game Launcher")],
                shared: vec![disk.join("Users/Public/Documents")],
                disks: vec![disk.to_path_buf()],
                ..WindowsPlaces::default()
            },
        );
        for game in [
            "the-elder-scrolls-v-skyrim Papers/My Games/Skyrim/Saves",
            "don-t-starve Papers/Klei/DoNotStarve/save",
            "besiege Play/Steam/steamapps/common/Besiege/Besiege_Data/SavedMachines",
            "anno-2205 Shops/Ubisoft Game Launcher/savegames/6f8fb7ee-8a5e-4f1f-9f61-3f5d3b7ad8a1/2052",
            "assassin-s-creed-black-flag-resynced Shops/Ubisoft Game Launcher/savegames/6f8fb7ee-8a5e-4f1f-9f61-3f5d3b7ad8a1/66088",
            "project-zomboid Users/ana/Zomboid/Saves",
            "factorio Users/Public/Documents/Steam/RUNE/427520/remote",
        ] {
            assert!(found.iter().any(|f| f == game), "{game}: {found:#?}");
        }
        let cloud = "hollow-knight Play/Steam/userdata/1234567/367520";
        assert!(found.iter().any(|f| f.starts_with(cloud)), "{found:#?}");
        // The rest of a home is nobody's business.
        assert!(!visited.iter().any(|v| v.contains("Taxes")), "{visited:#?}");
    }

    /// A whole disk or an office server as `Documents`: the games the catalogue knows are
    /// still found, the rest is left alone.
    #[test]
    fn documents_that_are_a_whole_disk_are_not_wandered_through() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        save_in(disk, "Klei/DoNotStarve/save");
        save_in(disk, "Invoices/Saves");
        for disks in [vec![disk.to_path_buf()], Vec::new()] {
            let at = WindowsPlaces {
                documents: vec![disk.to_path_buf()],
                disks,
                ..WindowsPlaces::default()
            };
            let (found, visited) = windows_tour(disk, &at);
            assert_eq!(found, ["don-t-starve Klei/DoNotStarve/save"]);
            assert!(!visited.iter().any(|v| v.contains("Invoices")));
        }
    }

    /// The catalogue spells it `<home>/AppData/LocalLow/...` for five thousand games.
    #[test]
    fn a_folder_listed_from_the_home_is_the_one_in_app_data() {
        for (listed, read) in [
            (
                "<home>/AppData/LocalLow/Team Cherry/Hollow Knight Silksong",
                "<locallow>/team cherry/hollow knight silksong",
            ),
            (
                "<home>/AppData/Local/Studio/Game",
                "<localappdata>/studio/game",
            ),
            ("<home>/.local/share/Game/saves", "<xdgdata>/game/saves"),
            ("<home>/Documents/My Games/Game", "<mygames>/game"),
            ("<home>/Saved Games/Game", "<savedgames>/game"),
            ("<home>/Zomboid/Saves", "<home>/zomboid/saves"),
            (
                "<root>/savegames/<storeUserId>/66088",
                "<ubisoft>/savegames/<guid>/66088",
            ),
        ] {
            let (canon, _) = normalize_catalog_template(listed).unwrap();
            assert_eq!(canon, read, "{listed}");
        }
    }

    /// `D:\Celeste`: no store and no games folder says it is one.
    #[test]
    fn a_game_right_at_the_root_of_a_disk_is_told_by_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        save_in(disk, "Celeste/Saves");
        save_in(disk, "Invoices/Saves");
        let book = CatalogBook::from_catalog(OS_WINDOWS);
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        add_named_installs(disk, &book, &mut roots, &mut seen);
        let (found, visited) = tour(disk, OS_WINDOWS, &roots);
        assert_eq!(found, ["celeste Celeste/Saves"]);
        assert_eq!(visited, ["Celeste/Saves"]);
    }

    #[test]
    fn a_folder_many_games_save_in_is_nobodys_save() {
        let book = CatalogBook::from_catalog(OS_LINUX);
        for shared in ["<xdgconfig>/unity3d", "<appdata>/godot", "<appdata>/renpy"] {
            assert!(!book.is_listed(shared, None), "{shared}");
            assert!(book.is_ancestor(shared, None), "{shared}");
        }
        assert!(book.is_listed("<locallow>/team cherry/hollow knight silksong", None));
    }

    /// Past 350 folders in one place the rest was never read, and disks list by name: a
    /// PC with a big library lost every game from S on (Dec 2026).
    #[test]
    fn a_crowded_folder_never_hides_a_save_the_catalogue_knows() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let low = disk.join("Users/ana/AppData/LocalLow");
        for i in 0..Rules::default().max_top + 50 {
            fs::create_dir_all(low.join(format!("Studio {i:03}"))).unwrap();
        }
        save_in(
            disk,
            "Users/ana/AppData/LocalLow/Team Cherry/Hollow Knight Silksong",
        );
        let (found, visited) = tour(disk, OS_WINDOWS, &[ExploreRoot::at(low)]);
        assert!(
            found
                .iter()
                .any(|f| f.starts_with("hollow-knight-silksong ")),
            "{found:#?}"
        );
        assert!(
            visited.len() <= Rules::default().max_top + 2,
            "{}",
            visited.len()
        );
    }

    /// `Microsoft` in AppData is Windows' own, except for the games it publishes.
    #[test]
    fn windows_own_folders_cost_no_visits() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let local = "Users/ana/AppData/Local/Microsoft";
        save_in(disk, &format!("{local}/Halo 2/Saved Games"));
        for own in ["Windows/Themes", "Edge/User Data", "Vault/4BF4"] {
            write(disk, &format!("{local}/{own}/data.bin"), b"\0\x01", 9_000);
        }
        let root = ExploreRoot::at(disk.join("Users/ana/AppData/Local"));
        let (found, visited) = tour(disk, OS_WINDOWS, &[root]);
        assert!(found.iter().any(|f| f.starts_with("halo-2")), "{found:#?}");
        assert_eq!(
            visited.iter().filter(|v| !v.contains("Halo")).count(),
            1,
            "{visited:#?}"
        );
    }

    /// Proton gives each game a `Documents`, and the walk only looked in its `My Games`:
    /// 122 saves on 18 Linux machines (Dec 2026).
    #[test]
    fn a_proton_prefix_is_searched_in_its_documents_too() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let user = "compatdata/219740/pfx/drive_c/users/steamuser";
        save_in(disk, &format!("{user}/Documents/Klei/DoNotStarve/save"));
        let book = CatalogBook::from_catalog(OS_LINUX);
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        let prefix = disk.join("compatdata/219740/pfx");
        add_wine_prefix_roots(
            &prefix,
            Some(219740),
            &book,
            &Rules::default(),
            &mut roots,
            &mut seen,
        );
        let (found, _) = tour(disk, OS_LINUX, &roots);
        let save = format!("don-t-starve {user}/Documents/Klei/DoNotStarve/save");
        assert!(found.contains(&save), "{found:#?}");
    }

    /// Forza Horizon 6 keeps two saves side by side. The one with a save's name sent the
    /// folder above away, and the folder above took the other with it (a PC, Dec 2026).
    #[test]
    fn a_folder_that_is_not_kept_takes_no_save_with_it() {
        let game = Path::new("/games/ForzaHorizon6");
        let save = |rel: &str, save_named: bool| ExploreFinding {
            leaf_is_save_named: save_named,
            ..finding(
                &game.join(rel),
                "forza-horizon-6",
                false,
                Decision::Track,
                0.99,
            )
        };
        let mut found = vec![
            save("", false),
            save("User_1", false),
            save("SaveGames", true),
            save("SaveGames/old", false),
        ];
        dedupe_nested_tracks(&mut found);
        let left: Vec<_> = found.iter().map(|f| f.path.clone()).collect();
        assert_eq!(left, [game.join("User_1"), game.join("SaveGames")]);
    }

    /// Red Dead Redemption 2: `Profiles` was kept and `Profiles/AE5E2B3F` still asked about.
    #[test]
    fn nobody_is_asked_about_what_is_kept_already() {
        let profiles = Path::new("/docs/Red Dead Redemption 2/Profiles");
        let game = |path: &Path, slug: &str, decision| finding(path, slug, true, decision, 0.9);
        let mut found = vec![
            game(profiles, "red-dead-redemption-2", Decision::Track),
            game(
                &profiles.join("AE5E2B3F"),
                "red-dead-redemption-2",
                Decision::Review,
            ),
            // Another game's save in there is a question of its own.
            game(
                &profiles.join("Undead"),
                "undead-nightmare",
                Decision::Review,
            ),
        ];
        prune_redundant_reviews(&mut found);
        let left: Vec<_> = found.iter().map(|f| f.path.clone()).collect();
        assert_eq!(left, [profiles.to_path_buf(), profiles.join("Undead")]);
    }

    /// Two thousand games write their save next to their own files, and the walk looked
    /// neither at a game's whole folder nor at its data.
    #[test]
    fn a_save_among_the_games_own_files_is_asked_about() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let common = "Steam/steamapps/common";
        let games = [
            (format!("{common}/Tallowmere"), "Settings.csharp.tallowmere"),
            (format!("{common}/Lunacid/LUNACID_Data"), "SAVE_0.MIDNIGHT"),
            (format!("{common}/Duke Nukem 3D/gameroot"), "game0.sav"),
        ];
        for (folder, save) in &games {
            write(disk, &format!("{folder}/level0"), b"\0\x01", 9_000);
            write(disk, &format!("{folder}/{save}"), b"\0\x02", 5_000);
        }
        // Installed and never played: nothing to ask.
        write(
            disk,
            &format!("{common}/Inscryption/level0"),
            b"\0\x01",
            9_000,
        );
        let at = WindowsPlaces {
            steam: vec![disk.join("Steam")],
            ..WindowsPlaces::default()
        };
        let (found, _) = windows_tour(disk, &at);
        for (folder, _) in &games {
            assert_eq!(
                found
                    .iter()
                    .filter(|f| f.ends_with(folder.as_str()))
                    .count(),
                1,
                "{folder}: {found:#?}"
            );
        }
        assert!(
            !found.iter().any(|f| f.contains("Inscryption")),
            "{found:#?}"
        );
    }

    #[test]
    fn a_loose_save_is_one_the_catalogue_names_as_a_save() {
        let item = |path, tags| hoard_manifest::ludusavi::LudusaviSavePath {
            path,
            tags,
            constraints: &[],
        };
        let loose = |path| loose_save(&item(path, &["save"]));
        let at = |dir: &str, file: &str| Some((dir.to_string(), file.to_string()));
        assert_eq!(loose("<base>/SaveFile.gwsave"), at("", "SaveFile.gwsave"));
        assert_eq!(loose("<base>/**/*.tallowmere"), at("", "*.tallowmere"));
        assert_eq!(loose("<base>/a/b/S_*.sav"), at("a/b", "S_*.sav"));
        // These would match a game's own files, or are not in its folder.
        for path in ["<base>/*", "<base>/*.*", "<base>/*/a.sav", "<home>/a.sav"] {
            assert_eq!(loose(path), None, "{path}");
        }
        assert_eq!(loose_save(&item("<base>/options.ini", &["config"])), None);
    }

    /// STALKER 2's copies of its own saves, and what only looks like one.
    #[test]
    fn a_games_dated_copies_are_not_its_save() {
        let copy = |p: &str| is_dated_copy(&canonicalize_path(p));
        let local = r"C:\Users\u\AppData\Local\Game";
        for dated in [
            r"Backups\76561197960271872\2026.10.03-09.35.51.457",
            r"Backup\20261003",
            r"SaveBackups\2026-10-03",
            r"save-backups\20261126-163151\save\76561197960271872\slot_04",
        ] {
            assert!(copy(&format!(r"{local}\{dated}")), "{dated}");
        }
        for save in [
            r"Backups",
            r"Saves\2026-10-03",
            r"Backups\76561197960271872",
            r"Backups\2077",
        ] {
            assert!(!copy(&format!(r"{local}\{save}")), "{save}");
        }
    }

    /// A PC with 206 Proton folders: the last six were never looked at (Dec 2026).
    #[test]
    fn every_game_of_a_big_library_is_searched() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join(".local/share/Steam");
        for id in 0..300 {
            let user = format!("steamapps/compatdata/{id}/pfx/drive_c/users/steamuser");
            fs::create_dir_all(lib.join(user).join("AppData/LocalLow")).unwrap();
        }
        let book = CatalogBook::default();
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        let home = tmp.path();
        let (data, config) = (home.join(".local/share"), home.join(".config"));
        add_linux_home_roots(
            home,
            data,
            config,
            &book,
            &Rules::default(),
            &mut roots,
            &mut seen,
        );
        let searched: HashSet<_> = roots.iter().filter_map(|r| r.context_appid).collect();
        assert_eq!(searched.len(), 300);
    }

    /// An old prefix keeps Windows XP's folders as folders, and Proton links them.
    #[test]
    fn a_prefix_with_windows_xp_folders_is_searched_once() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let user = "compatdata/736190/pfx/drive_c/users/steamuser";
        save_in(
            disk,
            &format!("{user}/Local Settings/Application Data/Lollipop/Saved/SaveGames"),
        );
        let roaming = disk.join(user).join("AppData/Roaming");
        fs::create_dir_all(&roaming).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&roaming, disk.join(user).join("Application Data")).unwrap();
        let book = CatalogBook::from_catalog(OS_LINUX);
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        let prefix = disk.join("compatdata/736190/pfx");
        add_wine_prefix_roots(
            &prefix,
            None,
            &book,
            &Rules::default(),
            &mut roots,
            &mut seen,
        );
        assert!(!roots
            .iter()
            .any(|r| r.path.ends_with("steamuser/Application Data")));
        let (found, _) = tour(disk, OS_LINUX, &roots);
        assert!(
            found.iter().any(|f| f.contains("Lollipop/Saved")),
            "{found:#?}"
        );
    }

    /// Three saves the model gave 0.01, on three PCs (Dec 2026).
    #[test]
    fn what_a_store_keeps_in_its_cloud_is_asked_about() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let steam = "Program Files (x86)/Steam/userdata/52079950";
        let xbox = "Users/ana/AppData/Local/Packages/PocketpairInc.Palworld_ad4psfrxyesvt";
        let container = format!("{xbox}/SystemAppData/wgs/000901F70625EBE8_6B210A9C");
        write(
            disk,
            &format!("{steam}/1070710/remote/kindwords.json"),
            b"{}",
            900,
        );
        write(disk, &format!("{container}/containers.index"), b"\x0e", 200);
        fs::create_dir_all(
            disk.join(&container)
                .join("26D8CEFE093A40C589FFE249092A2372"),
        )
        .unwrap();
        let roots = [steam, "Users/ana/AppData/Local"].map(|r| ExploreRoot::at(disk.join(r)));
        let (found, _) = tour(disk, OS_WINDOWS, &roots);
        for save in [format!("{steam}/1070710/remote"), container] {
            assert!(
                found.iter().any(|f| f.ends_with(&save)),
                "{save}: {found:#?}"
            );
        }

        // Settings are not worth a question, nor is what Steam keeps on this PC alone.
        for own in [
            "730/remote/cfg/config.cfg",
            "550/remote/keys.vcfg",
            "730/local/save.dat",
            "gamerecordings/gamerecording.pb",
        ] {
            write(disk, &format!("{steam}/{own}"), b"bind", 900);
        }
        for (folder, asked) in [
            ("1070710", true),
            ("1070710/remote", true),
            ("730", false),
            ("730/remote", false),
            ("550/remote", false),
            ("gamerecordings", false),
        ] {
            let path = disk.join(steam).join(folder);
            let cp = canonicalize_path(&format!(r"C:\{steam}\{folder}"));
            let held = scan_disk_features(&path, 0).unwrap();
            assert_eq!(is_kept_by_the_store(&cp, &held), asked, "{folder}");
        }
    }

    /// Steam names the folders of its cloud by number. A game the catalogue has no folder
    /// for had no name there, so nobody ever heard of its save.
    #[test]
    fn a_save_in_steams_cloud_goes_by_its_games_title() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let steam = "Program Files (x86)/Steam/userdata/52079950";
        save_in(disk, &format!("{steam}/2431700/remote"));
        save_in(disk, &format!("{steam}/250820/remote"));
        let (found, visited) = tour(disk, OS_WINDOWS, &[ExploreRoot::at(disk.join(steam))]);
        let save = format!("vampire-the-masquerade-justice {steam}/2431700/remote");
        assert_eq!(found.last(), Some(&save), "{found:#?}");
        assert!(!visited.iter().any(|v| v.contains("250820")));
    }

    // ---- what a model adds to the walk

    /// A PC with one disk, `C`, and Ana's home on it.
    fn anas_pc(disk: &Path) -> WindowsPlaces {
        let home = disk.join("Users/ana");
        fs::create_dir_all(home.join("AppData/Roaming")).unwrap();
        WindowsPlaces {
            roaming: Some(home.join("AppData/Roaming")),
            documents: vec![home.join("Documents")],
            home: Some(home),
            disks: vec![disk.to_path_buf()],
            ..WindowsPlaces::default()
        }
    }

    /// A launcher that keeps its saves where nobody did before used to wait for a Hoard
    /// release. The model names the place, on Windows and inside the Proton prefixes.
    #[test]
    fn a_model_can_name_a_new_place() {
        let place = r#"{"places":[{"at":"<home>/NewLauncher/*/profiles","os":["windows"]}]}"#;
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        let save = "Users/ana/NewLauncher/v2/profiles/Celeste/Saves";
        save_in(disk, save);
        let took = |(found, _): (Vec<String>, _)| found.iter().any(|f| f.ends_with(save));
        assert!(!took(windows_tour(disk, &at)));
        assert!(took(windows_tour_by(place, disk, &at)));

        let rules = Rules::from_json(place.as_bytes()).unwrap();
        let book = CatalogBook::from_catalog(OS_LINUX);
        let prefix = disk.join("compatdata/219740/pfx");
        let user = prefix.join("drive_c/users/steamuser");
        fs::create_dir_all(user.join("NewLauncher/v2/profiles")).unwrap();
        let (mut roots, mut seen) = (Vec::new(), HashSet::new());
        add_wine_prefix_roots(&prefix, Some(219740), &book, &rules, &mut roots, &mut seen);
        let named = user.join("NewLauncher/v2/profiles");
        let root = roots.iter().find(|r| r.path == named).unwrap();
        assert_eq!(root.context_appid, Some(219740));
    }

    /// A launcher with a folder per game and the save in it: the place is the save, not
    /// something that holds saves.
    #[test]
    fn a_model_can_name_the_very_folder_of_a_save() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        let save = "Users/ana/NewLauncher/Moon/saves";
        save_in(disk, save);
        save_in(disk, "Users/ana/NewLauncher/Moon/mods");
        save_in(disk, "Users/ana/OneMoon");
        // Next to each, one that would pass for a save too, and nobody named.
        save_in(disk, "Users/ana/OtherMoon");
        save_in(disk, "Users/ana/NewLauncher/Moon/savegames");
        let rule =
            |at: &str, holds: &str| format!(r#"{{"places":[{{"at":"{at}","holds":"{holds}"}}]}}"#);
        let per_game = "<home>/NewLauncher/*/saves";
        let found = |rules: &str| windows_tour_by(rules, disk, &at).0;
        assert!(found(&rule(per_game, "saves")).is_empty());
        assert_eq!(found(&rule(per_game, "one_game")), [format!("moon {save}")]);
        // Right below the home, which is walked too and only for what is known.
        let right_there = found(&rule("<home>/OneMoon", "one_game"));
        assert_eq!(right_there, ["onemoon Users/ana/OneMoon"]);
    }

    /// A slip that names the home, a disk or `Users` must not send the walk through a
    /// person's own folders.
    #[test]
    fn a_place_as_wide_as_the_home_is_only_searched_for_what_is_known() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        fs::create_dir_all(disk.join("Users/ana/Projects/thesis")).unwrap();
        let book = CatalogBook::from_catalog(OS_WINDOWS);
        let wandered = |rules: &str| {
            let rules = Rules::from_json(rules.as_bytes()).unwrap();
            let (mut roots, mut seen) = (Vec::new(), HashSet::new());
            add_windows_roots(&at, &book, &rules, &mut roots, &mut seen);
            roots.retain(|r| !r.listed_only);
            roots.into_iter().map(|r| r.path).collect::<Vec<_>>()
        };
        let plain = wandered("{}");
        for wide in ["<home>", "<drive>", "<drive>/Users"] {
            for holds in [
                "saves",
                "one_game",
                "games",
                "known_games",
                "listed",
                "prefixes",
            ] {
                let rule = format!(r#"{{"places":[{{"at":"{wide}","holds":"{holds}"}}]}}"#);
                assert_eq!(wandered(&rule), plain, "{rule}");
            }
        }
        let narrow = wandered(r#"{"places":[{"at":"<home>/Projects"}]}"#);
        assert_eq!(narrow.len(), plain.len() + 1);
    }

    #[test]
    fn a_model_can_leave_a_folder_alone_but_not_a_known_save() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        let roaming = "Users/ana/AppData/Roaming";
        let (known, other) = ("StardewValley/Saves/Ana_1", "Launcher");
        write(
            disk,
            &format!("{roaming}/{known}/Ana_1"),
            b"<SaveGame>",
            90_000,
        );
        save_in(disk, &format!("{roaming}/{other}/saves"));
        let visits = |rules: &str, folder: &str| {
            let (_, visited) = windows_tour_by(rules, disk, &at);
            visited.iter().any(|v| v.ends_with(folder))
        };
        let skip = r#"{"skip":["<appdata>/launcher/**","<appdata>/stardewvalley/**"]}"#;
        assert!(visits("{}", other) && visits("{}", "StardewValley/Saves"));
        assert!(!visits(skip, other));
        assert!(visits(skip, "StardewValley/Saves"));
    }

    /// Asked about by its place, whatever its looks: `stats` is never a save anywhere else.
    /// The folders that hold everything stay out of it.
    #[test]
    fn a_model_can_ask_about_a_folder_by_its_place() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        let game = "Users/ana/AppData/Roaming/Some Game";
        write(disk, &format!("{game}/stats/readme.txt"), b"hello", 900);
        let ask = r#"{"ask":["<appdata>/some game/stats"]}"#;
        let told = |rules: &str| windows_tour_by(rules, disk, &at).0;
        assert_eq!(told("{}"), [""; 0]);
        assert_eq!(told(ask).len(), 1);
        assert!(told(ask)[0].ends_with("Some Game/stats"));

        let install = "Program Files (x86)/Steam/steamapps/common/Celeste";
        write(disk, &format!("{install}/Celeste.exe"), b"MZ", 90_000);
        write(disk, &format!("{install}/Celeste.app/Contents/x"), b"x", 9);
        let all = Rules::from_json(br#"{"ask":["<any>/**/celeste/**"]}"#).unwrap();
        let common = ExploreRoot::at(disk.join(install).parent().unwrap().to_path_buf());
        let (found, visited) = tour_by(all, disk, OS_WINDOWS, &[common]);
        assert!(visited.iter().any(|v| v == install));
        assert!(!found.iter().any(|f| f.ends_with(install)), "{found:?}");
    }

    #[test]
    fn a_model_can_turn_off_a_rule_that_turned_out_wrong() {
        let tmp = tempfile::tempdir().unwrap();
        let disk = tmp.path();
        let at = anas_pc(disk);
        let copy = "Users/ana/AppData/Roaming/Game/Backups/2026-10-03/Saves";
        save_in(disk, copy);
        let told = |rules: &str| {
            let (found, _) = windows_tour_by(rules, disk, &at);
            found.iter().any(|f| f.contains("2026-10-03"))
        };
        assert!(!told("{}"));
        assert!(told(r#"{"off":["dated_copy"]}"#));
    }
}
