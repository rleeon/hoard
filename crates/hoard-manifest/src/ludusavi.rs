//! Embedded Ludusavi catalog with optional runtime refresh.
//!
//! The desktop app needs to know save-path templates for ~20k games to
//! detect installed games offline (no server round-trips). Hand-curating
//! that many entries is impossible; the [Ludusavi][1] community manifest
//! already does the work and is the de-facto standard for save-sync data.
//!
//! ## Two datasets
//!
//! - [`catalog`]: the games we can back up, with save paths plus what it takes
//!   to resolve them (`install_dirs` for `<base>`) and to recognise the game
//!   while it runs (`launch_exes`).
//! - [`titles`]: the two thirds of the manifest with **no** save path. They
//!   can't be tracked, so keeping them in the catalog would only slow every
//!   scan down; they exist to put a name on a process or an appid.
//!
//! ## How they get loaded
//!
//! Two sources, in priority order:
//!
//! 1. **Runtime override** at `<cache_dir>/hoard/ludusavi-{catalog,titles}.json`,
//!    written by [`save_runtime_override`] after a successful update.
//!    This lets the desktop refresh without a re-install. An override written
//!    before `launch:`/`installDir:` existed is detected by shape and ignored,
//!    so an old file can't silently switch those features off.
//! 2. **Compile-time embedded** blobs (~1.7 MB of zstd for ~11.6 MB of JSON).
//!    Always available, always works offline.
//!
//! In memory the catalogue is not the JSON's shape: the files hold a
//! [`GameRecord`] per game, with its own strings, and loading packs them into
//! [`LudusaviEntry`], which borrows from one block of text shared by every game
//! ([`pack`]). It stays for the life of the process in a service that never exits,
//! and as loose strings it was 60 MB in 650,000 allocations for 4 MB of text.
//!
//! Both resolve lazily on first call and cache in a `OnceLock`. After
//! [`save_runtime_override`] writes a new file, the next *process* picks it
//! up; we deliberately don't hot-swap the cached slice mid-run because that
//! would make detection results inconsistent across concurrent scans.
//!
//! ## Refreshing
//!
//! The desktop downloads the upstream YAML and hands it to
//! [`save_runtime_override`], which runs [`convert_yaml`] and writes both
//! files to the cache dir. That is the entry point both for the "Update
//! catalog" button and for the background refresh on app startup, and it is
//! the *same* conversion the embedded blobs are generated with (see
//! `data/README.md`), so shipped and refreshed data can't drift apart.
//!
//! ## Path syntax
//!
//! Ludusavi templates use angle-bracket placeholders (`<winAppData>`,
//! `<xdgData>`, `<home>`, `<storeUserId>` and so on). These are expanded by
//! `hoard-agent::pathexpand`, **not** by [`crate::placeholders`]: the
//! placeholder vocabulary is different.
//!
//! ## Licensing
//!
//! The manifest data is sourced from [PCGamingWiki][2] and is licensed
//! **CC BY-NC-SA 3.0**. Three obligations come with it and all three are
//! ours: attribution (see `NOTICE`, the Terms page and the app's About
//! screen), share-alike on anything derived from it, and **NonCommercial**.
//!
//! That last one is the load-bearing part. "Primarily intended for or
//! directed toward commercial advantage" is not obviously satisfied by a
//! build distributed next to a paid subscription, whoever is doing the
//! distributing. The old note here told *other* distributors to strip the
//! JSON, which quietly assumed this one wasn't commercial.
//!
//! The `bundled-catalog` feature (on by default) is the lever: turn it off
//! and the binary ships with no catalogue at all, fetching one at first run
//! into the user's own cache via [`save_runtime_override`]. That is the
//! honest build to ship the day the NC clause has to be respected rather
//! than argued about.
//!
//! [1]: https://github.com/mtkennerly/ludusavi-manifest
//! [2]: https://www.pcgamingwiki.com/

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::pack::{read_each, Index, Pack};

/// Compact JSON produced by the `regenerate_embedded_catalog` generator,
/// zstd-compressed: ~10 MB of JSON becomes ~1 MB of binary. Decompressed
/// once, lazily, on the first [`catalog`] call.
#[cfg(feature = "bundled-catalog")]
const CATALOG_ZST: &[u8] = include_bytes!("../data/ludusavi-catalog.json.zst");

/// Default upstream URL the desktop fetches before calling
/// [`save_runtime_override`].
pub const DEFAULT_UPSTREAM_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";

/// Sub-path inside the OS cache dir where we persist runtime catalog
/// overrides. Used by [`runtime_override_path`] / [`save_runtime_override`].
const RUNTIME_OVERRIDE_REL: &str = "hoard/ludusavi-catalog.json";

/// Same idea for the title-only index, kept in a sibling file so a refresh
/// updates both together.
const TITLES_OVERRIDE_REL: &str = "hoard/ludusavi-titles.json";

/// Compact `name / appid / exes` index for the manifest games that carry no
/// save path. Names processes and appids; never used to detect a save.
#[cfg(feature = "bundled-catalog")]
const TITLES_ZST: &[u8] = include_bytes!("../data/ludusavi-titles.json.zst");

/// The two data files, tied to the same generation. See [`manifest_data`] for why
/// they are not two loose `OnceLock`s.
static MANIFEST_DATA: OnceLock<(Vec<LudusaviEntry>, Vec<TitleEntry>)> = OnceLock::new();

/// One game from the Ludusavi catalog, as every lookup hands it out.
///
/// Its text and lists live in the catalogue's shared block, so copying an entry
/// copies pointers. [`GameRecord`] is the same game with its own strings, which is
/// what the files and the YAML conversion use.
#[derive(Debug, Clone)]
pub struct LudusaviEntry {
    /// Stable slug derived from `display_name`. Used as the catalog key.
    pub slug: &'static str,
    /// The pretty title (the YAML's top-level key).
    pub display_name: &'static str,
    /// Steam application id, if known.
    pub steam_app_id: Option<u64>,
    /// Per-OS save-path templates.
    pub paths: LudusaviPaths,
    /// Windows registry locations where the game stores save data. Each
    /// entry is a `HKEY_*` key (and optionally a value name); expansion to
    /// a filesystem path happens at detection time and is a no-op on
    /// non-Windows hosts. See ADR 0011.
    pub registry: &'static [RegistryPath],
    /// Folder names the game installs into, from the manifest's
    /// `installDir:` block. These are what `<base>` and `<game>` in a save
    /// template resolve to: `<base>/saves` means "the `saves` folder inside
    /// wherever this game is installed". Without them, ~15.7k templates in
    /// the manifest expand to nothing at all.
    pub install_dirs: &'static [&'static str],
    /// Executable **basenames** (lowercased) taken from the manifest's
    /// `launch:` block, so `<base>/Binaries/Win64/EYE.exe` contributes
    /// `eye.exe`. This is the community-maintained answer to "which process
    /// means the user is playing this game", which the agent otherwise has
    /// to guess from the slug. Ambiguous names shared by several games are
    /// vetoed at lookup time, not here (see [`Indexes::exe_claims`]).
    pub launch_exes: &'static [&'static str],
    /// Executable paths relative to `<base>` (lowercased, forward slashes), so
    /// the launcher disambiguates binaries that share a filename across folders.
    pub launch_paths: &'static [&'static str],
    /// Additional Steam appids the same game ships under: regional SKUs,
    /// demos, dev builds (`id.steamExtra` upstream). An installed app whose
    /// id only matches here is still this game, and without them the appid
    /// cross-reference silently misses it.
    pub steam_extra_ids: &'static [u64],
    /// Lutris game slug (`id.lutris` upstream). Lutris names its prefix
    /// directory after this, so it resolves a prefix to a game exactly
    /// instead of by slugifying the folder name and hoping.
    pub lutris_slug: Option<&'static str>,
    /// The game declares Steam Cloud support (`cloud.steam` upstream).
    /// Purely informational, surfaced to the user as "Steam already syncs
    /// this one". It must **never** change detection confidence, ordering,
    /// or auto-track priority.
    pub cloud_steam: bool,
}

/// A manifest game we know the **name** of but not where it saves.
///
/// Two thirds of the upstream manifest is like this: a title, usually a
/// Steam appid, and a `launch:` block, but no save path. They can't be
/// tracked, so they don't belong in [`LudusaviEntry`], but they answer
/// "what game is this process / appid?", which is what phase-4 attribution
/// and the untracked-process notice need in order to stop naming a save
/// after whatever happened to be running.
#[derive(Debug, Clone)]
pub struct TitleEntry {
    pub display_name: &'static str,
    pub steam_app_id: Option<u64>,
    pub launch_exes: &'static [&'static str],
}

/// A single Windows registry location from the Ludusavi catalog.
///
/// `key` is the full key path including the hive prefix
/// (`HKEY_CURRENT_USER/Software/Foo/Bar`). `value` is the optional named
/// value inside that key; `None` means the consumer should read the
/// subkey's default value (Ludusavi's convention).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RegistryPath {
    pub key: &'static str,
    pub value: Option<&'static str>,
}

/// Per-OS bundle of save paths in the Ludusavi catalog.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct LudusaviPaths {
    pub windows: &'static [LudusaviSavePath],
    pub linux: &'static [LudusaviSavePath],
    pub mac: &'static [LudusaviSavePath],
}

/// One save-path template inside [`LudusaviPaths`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub struct LudusaviSavePath {
    /// Template using Ludusavi placeholders: `<winAppData>/Game/Saves`,
    /// `<home>/.config/...`, etc. Expand with `hoard-agent::pathexpand`.
    pub path: &'static str,
    /// `when` clauses from Ludusavi: which storefront(s) the path applies to.
    pub constraints: &'static [LudusaviConstraint],
    /// Ludusavi tags (`save`, `config`, `screenshots`, …). The conversion
    /// script keeps only entries tagged `save` (or untagged), so this is
    /// almost always `["save"]` in the embedded catalog.
    pub tags: &'static [&'static str],
}

/// One `when` clause from a Ludusavi save-path entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub struct LudusaviConstraint {
    /// Ludusavi storefront (`steam`, `gog`, `epic`, `microsoft`, …).
    /// `None` means the path applies to every store.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<&'static str>,
}

// ---- the shape on disk

/// A [`LudusaviEntry`] with its own strings: one element of
/// `ludusavi-catalog.json`, and what [`convert_yaml`] makes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameRecord {
    pub slug: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
    pub paths: PathsRecord,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registry: Vec<RegistryRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_dirs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch_exes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steam_extra_ids: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lutris_slug: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cloud_steam: bool,
}

/// One element of `ludusavi-titles.json`. The keys are one letter because there
/// are 31,000 of them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleRecord {
    #[serde(rename = "n")]
    pub display_name: String,
    #[serde(default, rename = "s", skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<u64>,
    #[serde(default, rename = "e", skip_serializing_if = "Vec::is_empty")]
    pub launch_exes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegistryRecord {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PathsRecord {
    #[serde(default)]
    pub windows: Vec<SavePathRecord>,
    #[serde(default)]
    pub linux: Vec<SavePathRecord>,
    #[serde(default)]
    pub mac: Vec<SavePathRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavePathRecord {
    pub path: String,
    #[serde(default)]
    pub constraints: Vec<ConstraintRecord>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConstraintRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

/// The arenas a catalogue is packed into, one per kind of thing.
#[derive(Default)]
struct Packer {
    text: Pack<u8>,
    names: Pack<&'static str>,
    ids: Pack<u64>,
    registry: Pack<RegistryPath>,
    paths: Pack<LudusaviSavePath>,
    constraints: Pack<LudusaviConstraint>,
}

impl Packer {
    fn list(&mut self, of: &[String]) -> &'static [&'static str] {
        let names: Vec<&'static str> = of.iter().map(|s| self.text.text(s)).collect();
        self.names.keep(&names)
    }

    fn constraints(&mut self, of: &[ConstraintRecord]) -> &'static [LudusaviConstraint] {
        let constraints: Vec<LudusaviConstraint> = of
            .iter()
            .map(|c| LudusaviConstraint {
                store: c.store.as_deref().map(|s| self.text.text(s)),
            })
            .collect();
        self.constraints.keep(&constraints)
    }

    fn save_paths(&mut self, of: &[SavePathRecord]) -> &'static [LudusaviSavePath] {
        let paths: Vec<LudusaviSavePath> = of
            .iter()
            .map(|p| LudusaviSavePath {
                path: self.text.text(&p.path),
                constraints: self.constraints(&p.constraints),
                tags: self.list(&p.tags),
            })
            .collect();
        self.paths.keep(&paths)
    }

    fn game(&mut self, r: &GameRecord) -> LudusaviEntry {
        let registry: Vec<RegistryPath> = r
            .registry
            .iter()
            .map(|k| RegistryPath {
                key: self.text.text(&k.key),
                value: k.value.as_deref().map(|v| self.text.text(v)),
            })
            .collect();
        LudusaviEntry {
            slug: self.text.text(&r.slug),
            display_name: self.text.text(&r.display_name),
            steam_app_id: r.steam_app_id,
            paths: LudusaviPaths {
                windows: self.save_paths(&r.paths.windows),
                linux: self.save_paths(&r.paths.linux),
                mac: self.save_paths(&r.paths.mac),
            },
            registry: self.registry.keep(&registry),
            install_dirs: self.list(&r.install_dirs),
            launch_exes: self.list(&r.launch_exes),
            launch_paths: self.list(&r.launch_paths),
            steam_extra_ids: self.ids.keep(&r.steam_extra_ids),
            lutris_slug: r.lutris_slug.as_deref().map(|l| self.text.text(l)),
            cloud_steam: r.cloud_steam,
        }
    }

    fn title(&mut self, r: &TitleRecord) -> TitleEntry {
        TitleEntry {
            display_name: self.text.text(&r.display_name),
            steam_app_id: r.steam_app_id,
            launch_exes: self.list(&r.launch_exes),
        }
    }
}

impl GameRecord {
    /// This game on its own as an entry, never freed. For tests that need one the
    /// catalogue does not have.
    pub fn leak(&self) -> LudusaviEntry {
        Packer::default().game(self)
    }
}

/// Errors from runtime override / refresh operations.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("could not determine the OS cache directory")]
    NoCacheDir,
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse Ludusavi YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("could not serialize JSON catalog: {0}")]
    Json(#[from] serde_json::Error),
}

/// Path where runtime catalog overrides are written. `None` if we can't
/// determine the OS cache dir on this system (extremely rare).
pub fn runtime_override_path() -> Option<PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(dirs.cache_dir().join(RUNTIME_OVERRIDE_REL))
}

/// `true` when an override carries no `launch:`/`installDir:` data at all, which
/// for a real manifest is impossible (~18k of ~21k entries have one or the other)
/// and therefore means the file was written by a build from before those fields
/// existed. A key is only written when its list has something, so the text says it
/// without parsing a game.
fn is_outdated_override(json: &str) -> bool {
    let has = |key: &str| json.contains(key);
    has("\"slug\"")
        && (!(has("\"launch_exes\"") || has("\"install_dirs\"")) || !has("\"launch_paths\""))
}

/// Sibling of [`runtime_override_path`] for the title-only index.
pub fn titles_override_path() -> Option<PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(dirs.cache_dir().join(TITLES_OVERRIDE_REL))
}

/// Load the title index override, or `None` to fall back to the embedded
/// one. A missing file is normal: an override written by an older build
/// updated the catalog only.
fn load_titles_override(packer: &mut Packer) -> Option<Vec<TitleEntry>> {
    let path = titles_override_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    match pack_titles(text.as_bytes(), packer) {
        Ok(entries) => Some(entries),
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e,
                "runtime title index malformed; falling back to embedded");
            None
        }
    }
}

fn pack_titles(json: &[u8], packer: &mut Packer) -> serde_json::Result<Vec<TitleEntry>> {
    let mut out = Vec::new();
    read_each(json, |r: TitleRecord| out.push(packer.title(&r)))?;
    out.shrink_to_fit();
    Ok(out)
}

fn pack_games(json: &[u8], packer: &mut Packer) -> serde_json::Result<Vec<LudusaviEntry>> {
    let mut out = Vec::new();
    read_each(json, |mut r: GameRecord| {
        add_missing_paths(&mut r);
        if drop_shared_paths(&mut r) {
            out.push(packer.game(&r));
        }
    })?;
    out.shrink_to_fit();
    Ok(out)
}

/// Try to load a runtime override from the cache dir. Returns `None` if
/// the file is absent, unreadable, or doesn't parse, in which case the
/// caller falls back to the embedded catalog.
fn load_runtime_override(packer: &mut Packer) -> Option<Vec<LudusaviEntry>> {
    let path = runtime_override_path()?;
    if !path.exists() {
        return None;
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e,
                "runtime catalog override unreadable; falling back to embedded");
            return None;
        }
    };
    // An override written before the catalog grew `launch_exes` /
    // `install_dirs` still deserializes cleanly (every new field has a
    // default) and would silently switch off process matching and every
    // `<base>` template until the next refresh. Detect it by shape and
    // ignore it: the embedded catalog is complete, and the daily refresh
    // rewrites the override in the new form.
    if is_outdated_override(&text) {
        tracing::info!(
            path = %path.display(),
            "catalog override predates launch/installDir data; using the embedded catalog until the next refresh"
        );
        return None;
    }
    match pack_games(text.as_bytes(), packer) {
        Ok(entries) => {
            tracing::info!(
                path = %path.display(),
                count = entries.len(),
                "loaded Ludusavi catalog runtime override"
            );
            Some(entries)
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e,
                "runtime catalog override malformed; falling back to embedded");
            None
        }
    }
}

/// Parse the embedded catalog on first call, then return the cached slice.
///
/// Resolves the *runtime override* (cache dir) first; falls back to the
/// embedded JSON. The choice is sticky for the lifetime of the process; updates
/// take effect on the next launch.
pub fn catalog() -> &'static [LudusaviEntry] {
    &manifest_data().0
}

/// Whether something in this process already paid for the catalog. For callers
/// that would use it if it is there but must not be the ones to load it.
pub fn is_loaded() -> bool {
    MANIFEST_DATA.get().is_some()
}

/// The catalog and the titles **at once**, from the same generation of data.
///
/// These used to be two loose `OnceLock`s, and there was a real mixed state there:
/// each resolves the first time anybody touches it, and between those two moments
/// the override file can appear ([`save_runtime_override`] writes it with the
/// process alive) or the `XDG_CACHE_HOME` that locates it can change. The result was
/// a catalog from one generation with titles from another, and with them indexes
/// that say things neither of the two says: a `mars.exe` that two games claim in the
/// old catalog and only one claims in the new titles starts resolving to that one,
/// and a save ends up named after a different game.
///
/// Resolving them in the same `get_or_init` ties them to a single instant. The
/// override still lands on the next process, which is the contract above; what it
/// can no longer do is land halfway.
fn manifest_data() -> &'static (Vec<LudusaviEntry>, Vec<TitleEntry>) {
    MANIFEST_DATA.get_or_init(|| {
        let mut packer = Packer::default();
        let data = (load_catalog(&mut packer), load_titles(&mut packer));
        // Worth a line of its own: it is the biggest thing the process holds, and
        // which process pays for it is the thing to check. It should be the
        // service, never the window.
        tracing::info!(
            games = data.0.len(),
            titles = data.1.len(),
            "Ludusavi catalogue loaded"
        );
        data
    })
}

fn load_catalog(packer: &mut Packer) -> Vec<LudusaviEntry> {
    load_runtime_override(packer).unwrap_or_else(|| embedded_catalog(packer))
}

// ---- paths that are not one game's

/// Save paths the manifest gives one game that other games write too, so a
/// folder there names no game at all. `~/.insomniac/InsomniacEngine` is made by
/// Insomniac's engine on PC, the Spider-Man games and Ratchet & Clank among
/// them, yet the manifest lists it for Edge of Nowhere alone, a VR game: 30
/// people were offered it, 11 of them with a Spider-Man or Ratchet save and
/// none with one of Edge of Nowhere (Dec 2026).
const SHARED_PATHS: &[(&str, &str)] = &[("edge-of-nowhere", "<home>/.insomniac/InsomniacEngine")];

/// Take the [`SHARED_PATHS`] out of the game they were given to. Done on load,
/// so a downloaded catalogue is corrected the same as the embedded one. `false`
/// for a game left with no save path at all, which leaves the catalogue: it only
/// holds games with one (its title stays in the titles list).
fn drop_shared_paths(game: &mut GameRecord) -> bool {
    let mut touched = false;
    for (slug, path) in SHARED_PATHS {
        if game.slug != *slug {
            continue;
        }
        touched = true;
        let paths = &mut game.paths;
        for list in [&mut paths.windows, &mut paths.linux, &mut paths.mac] {
            list.retain(|p| p.path != *path);
        }
    }
    let paths = &game.paths;
    let left = paths.windows.len() + paths.linux.len() + paths.mac.len() + game.registry.len();
    !touched || left > 0
}

// ---- paths the manifest does not have

/// Save folders the manifest leaves out, for every system. Unturned keeps its
/// worlds inside the installation, which is also what Steam syncs, and the
/// manifest names only Unity's folder, with its logs, and Steam's `userdata`.
const MISSING_PATHS: &[(&str, &str)] = &[("unturned", "<base>/Worlds")];

/// Add the [`MISSING_PATHS`], on load for the same reason as
/// [`drop_shared_paths`]. Once the manifest has the folder, this does nothing.
fn add_missing_paths(game: &mut GameRecord) {
    for (slug, path) in MISSING_PATHS {
        if game.slug != *slug {
            continue;
        }
        let paths = &mut game.paths;
        for list in [&mut paths.windows, &mut paths.linux, &mut paths.mac] {
            if !list.iter().any(|p| p.path == *path) {
                list.push(SavePathRecord {
                    path: (*path).into(),
                    constraints: Vec::new(),
                    tags: vec!["save".into()],
                });
            }
        }
    }
}

#[cfg(feature = "bundled-catalog")]
fn embedded_catalog(packer: &mut Packer) -> Vec<LudusaviEntry> {
    // The embedded blob was emitted by our own generator; a decode
    // failure is a build-time invariant violation, not user-facing.
    let json = zstd::decode_all(CATALOG_ZST)
        .unwrap_or_else(|e| panic!("embedded ludusavi catalog must decompress: {e}"));
    pack_games(&json, packer).unwrap_or_else(|e| {
        tracing::error!("embedded Ludusavi catalog parse failed: {e}");
        panic!("embedded ludusavi-catalog.json must parse: {e}");
    })
}

/// With no embedded catalog there is nothing to load until somebody downloads one:
/// it returns empty and does **not** panic. An empty catalog degrades detection to
/// what the system can deduce on its own (Steam, processes, folders pointed at by
/// hand), which is little but works; aborting the start would turn a licensing
/// decision into an app that does not open.
#[cfg(not(feature = "bundled-catalog"))]
fn embedded_catalog(_: &mut Packer) -> Vec<LudusaviEntry> {
    tracing::warn!(
        "built without the bundled catalogue: detection stays thin until one is downloaded"
    );
    Vec::new()
}

fn load_titles(packer: &mut Packer) -> Vec<TitleEntry> {
    load_titles_override(packer).unwrap_or_else(|| embedded_titles(packer))
}

#[cfg(feature = "bundled-catalog")]
fn embedded_titles(packer: &mut Packer) -> Vec<TitleEntry> {
    // Softer failure than the catalog: without the title index we
    // fall back to naming things after the process, which is worse
    // but not broken.
    zstd::decode_all(TITLES_ZST)
        .ok()
        .and_then(|json| pack_titles(&json, packer).ok())
        .unwrap_or_else(|| {
            tracing::error!("embedded Ludusavi title index unreadable");
            Vec::new()
        })
}

#[cfg(not(feature = "bundled-catalog"))]
fn embedded_titles(_: &mut Packer) -> Vec<TitleEntry> {
    Vec::new()
}

/// Number of games in the (currently-loaded) catalog. Useful for progress
/// bars.
pub fn catalog_size() -> usize {
    catalog().len()
}

/// The title-only index: manifest games with a name but no save path.
pub fn titles() -> &'static [TitleEntry] {
    &manifest_data().1
}

/// Lazily-built lookup tables over [`catalog`] and [`titles`], which they number
/// one after the other: a position past the catalogue is a title.
///
/// An [`Index`] keeps no names, only hashes, so a lookup checks the entry it lands
/// on. The key a table is built with and the check at its lookup have to agree.
struct Indexes {
    /// Primary appids of the catalogue, then its secondary ones, then the titles'.
    /// In that order because the first match wins: a primary `steam.id` must
    /// always beat another game's `steamExtra` listing the same number.
    by_app_id: Index,
    by_slug: Index,
    title_by_slug: Index,
    /// Lutris game slug, for naming a Lutris prefix.
    by_lutris: Index,
    /// Canonical name (letters+digits only). Recognises the same game across the
    /// spellings a *folder* uses: `StardewValley`, `stardew-valley` and
    /// `Stardew Valley` all collapse to one key, which `slugify` alone can't do
    /// (it never splits CamelCase).
    by_canon: Index,
    /// Executable basename, one per game that claims it. See
    /// [`Indexes::exe_claims`].
    by_exe: Index,
}

static INDEXES: OnceLock<Indexes> = OnceLock::new();

/// What a position in [`Indexes`] stands for.
fn at(position: usize) -> (&'static str, Option<u64>, &'static [&'static str]) {
    let games = catalog();
    match games.get(position) {
        Some(e) => (e.display_name, e.steam_app_id, e.launch_exes),
        None => {
            let t = &titles()[position - games.len()];
            (t.display_name, t.steam_app_id, t.launch_exes)
        }
    }
}

fn indexes() -> &'static Indexes {
    INDEXES.get_or_init(|| {
        let games = catalog();
        let all = 0..games.len() + titles().len();

        let mut by_app_id = Index::builder();
        for (i, e) in games.iter().enumerate() {
            if let Some(id) = e.steam_app_id {
                by_app_id.add(&id, i);
            }
        }
        for (i, e) in games.iter().enumerate() {
            for id in e.steam_extra_ids {
                by_app_id.add(id, i);
            }
        }
        for i in games.len()..all.end {
            if let Some(id) = at(i).1 {
                by_app_id.add(&id, i);
            }
        }

        let mut by_slug = Index::builder();
        let mut by_lutris = Index::builder();
        for (i, e) in games.iter().enumerate() {
            by_slug.add(e.slug, i);
            if let Some(l) = e.lutris_slug {
                by_lutris.add(l, i);
            }
        }
        let mut title_by_slug = Index::builder();
        for (i, t) in titles().iter().enumerate() {
            let slug = slugify(t.display_name);
            if !slug.is_empty() {
                title_by_slug.add(slug.as_str(), i);
            }
        }

        let mut by_canon = Index::builder();
        let mut by_exe = Index::builder();
        for i in all {
            let (name, _, exes) = at(i);
            let canon = hoard_core::ids::canon_token(name);
            // Too short and it collides with any folder ("go", "if").
            if canon.len() >= hoard_core::ids::MIN_IDENTITY_TOKEN_LEN {
                by_canon.add(canon.as_str(), i);
            }
            for x in exes {
                by_exe.add(*x, i);
            }
        }

        Indexes {
            by_app_id: by_app_id.build(),
            by_slug: by_slug.build(),
            title_by_slug: title_by_slug.build(),
            by_lutris: by_lutris.build(),
            by_canon: by_canon.build(),
            by_exe: by_exe.build(),
        }
    })
}

impl Indexes {
    /// The games claiming the executable `leaf`, catalogue first, then titles.
    ///
    /// Whoever asks resolves a name only when exactly one game claims it, and that
    /// rule is load-bearing: 692 names in the manifest (`game.exe` ×730,
    /// `launcher.exe`, `nw.exe`, `dosbox.exe`, `scummvm.exe` and friends) are
    /// shared by several games, and treating one of those as "you are playing X"
    /// would attribute sessions, playtime and save folders to an arbitrary title.
    /// It is the same rule the agent's correlation filter already applies.
    fn exe_claims<'a>(&'a self, leaf: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.by_exe
            .candidates(leaf)
            .filter(move |i| at(*i).2.contains(&leaf))
    }
}

/// A runtime or launcher names the program that runs a game, never the game, even
/// when the catalogue lists it for one title only (`steam` for Stygian: Reign of
/// the Old Ones put that name on folders written by anything launched from Steam
/// on a Deck).
fn is_runtime(leaf: &str) -> bool {
    RUNTIME_EXES.contains(&leaf)
}

/// The only item of `claims`, or `None` when there is none or more than one.
fn only(mut claims: impl Iterator<Item = usize>) -> Option<usize> {
    let first = claims.next()?;
    claims.next().is_none().then_some(first)
}

/// Look up a catalog entry by a **folder-ish** name: case, spacing and
/// punctuation are ignored, so `StardewValley` finds "Stardew Valley".
///
/// Exact on the canonical form, never fuzzy: this names a folder that is
/// about to become a tracked game, and a near-miss would file someone's save
/// under the wrong title.
pub fn find_by_canon_name(name: &str) -> Option<&'static LudusaviEntry> {
    let canon = hoard_core::ids::canon_token(name);
    if canon.len() < hoard_core::ids::MIN_IDENTITY_TOKEN_LEN {
        return None;
    }
    let games = catalog();
    indexes()
        .by_canon
        .candidates(canon.as_str())
        .filter_map(|i| games.get(i))
        .find(|e| hoard_core::ids::canon_token(e.display_name) == canon)
}

/// Display name for a **folder-ish** name, from the catalog or the title-only
/// index. Wider than [`find_by_canon_name`]: it also names games we cannot track.
///
/// This is the one to use for *naming* a folder. `find_by_canon_name` returns a
/// catalog entry, with its paths, and therefore only sees games with a save path; a
/// folder named after a game with no path (a new edition, an online game) was left
/// without a title and ended up in the library under the raw name of the process or
/// the directory.
pub fn title_for_canon_name(name: &str) -> Option<&'static str> {
    let canon = hoard_core::ids::canon_token(name);
    if canon.len() < hoard_core::ids::MIN_IDENTITY_TOKEN_LEN {
        return None;
    }
    indexes()
        .by_canon
        .candidates(canon.as_str())
        .map(|i| at(i).0)
        .find(|name| hoard_core::ids::canon_token(name) == canon)
}

/// Look up a catalog entry by its Lutris slug (the prefix directory name
/// Lutris creates), so a Lutris prefix resolves to a game exactly.
pub fn find_by_lutris_slug(slug: &str) -> Option<&'static LudusaviEntry> {
    let slug = slug.to_ascii_lowercase();
    indexes()
        .by_lutris
        .candidates(slug.as_str())
        .map(|i| &catalog()[i])
        .find(|e| e.lutris_slug == Some(slug.as_str()))
}

/// Look up a Ludusavi entry by Steam app id.
pub fn find_by_steam_app_id(app_id: u64) -> Option<&'static LudusaviEntry> {
    let games = catalog();
    indexes()
        .by_app_id
        .candidates(&app_id)
        .filter_map(|i| games.get(i))
        .find(|e| e.steam_app_id == Some(app_id) || e.steam_extra_ids.contains(&app_id))
}

/// Look up a Ludusavi entry by its exact slug.
pub fn find_by_slug(slug: &str) -> Option<&'static LudusaviEntry> {
    indexes()
        .by_slug
        .candidates(slug)
        .map(|i| &catalog()[i])
        .find(|e| e.slug == slug)
}

/// Look up a title-only entry (games without save paths) by slug.
pub fn find_title_by_slug(slug: &str) -> Option<&'static TitleEntry> {
    indexes()
        .title_by_slug
        .candidates(slug)
        .map(|i| &titles()[i])
        .find(|t| slugify(t.display_name) == slug)
}

/// The catalog game this executable belongs to, when exactly one claims it.
///
/// `exe` is matched on the basename, case-insensitively (`"EldenRing.exe"`,
/// `"eldenring.exe"` and a full path ending in either all resolve the same).
///
/// Returns `None` for a name shared by several games. 692 names in the
/// manifest are (`game.exe` ×730, `launcher.exe`, `nw.exe`, `dosbox.exe`,
/// `scummvm.exe`, …) and resolving one of those to a guess would attribute a
/// session, its playtime and its save folder to an arbitrary title, so an
/// ambiguous name resolves to nothing at all.
pub fn find_by_exe(exe: &str) -> Option<&'static LudusaviEntry> {
    let leaf = exe_leaf(exe);
    if is_runtime(&leaf) {
        return None;
    }
    let games = catalog();
    let mine = indexes().exe_claims(&leaf).filter(|i| *i < games.len());
    only(mine).map(|i| &games[i])
}

/// `true` for runtimes (`java`, `steam`, `python3`, ...) and executable names
/// claimed by more than one game in the catalog or title index.
pub fn is_shared_exe(exe: &str) -> bool {
    let leaf = exe_leaf(exe);
    is_runtime(&leaf) || indexes().exe_claims(&leaf).nth(1).is_some()
}

/// Display name for an executable, from the catalog or the title-only
/// index. Wider than [`find_by_exe`]: it also names games we can't track.
pub fn title_for_exe(exe: &str) -> Option<&'static str> {
    let leaf = exe_leaf(exe);
    if is_runtime(&leaf) {
        return None;
    }
    only(indexes().exe_claims(&leaf)).map(|i| at(i).0)
}

/// Display name for a Steam appid, from the catalog or the title index.
pub fn title_for_app_id(app_id: u64) -> Option<&'static str> {
    indexes()
        .by_app_id
        .candidates(&app_id)
        .map(at)
        .find(|(_, id, _)| *id == Some(app_id))
        .map(|(name, ..)| name)
}

/// Normalise an executable reference to the lowercase basename the index
/// is keyed on. Accepts a bare name or a full path, either separator.
fn exe_leaf(exe: &str) -> String {
    exe.replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// Fuzzy lookup by display name using normalised Levenshtein over slugs.
///
/// Used as a last-resort fallback in detection when neither `find_by_steam_app_id`
/// nor an exact slug match against the catalog resolves a Steam app. Slugifies
/// `name` (so casing/punctuation differences don't count as edits), then scans
/// every catalog slug and keeps the entry with the lowest normalised distance,
/// `levenshtein / max(len_a, len_b)`, provided it stays strictly below
/// `threshold`. The recommended default is `0.15` (≈ one edit per 7 characters).
///
/// The threshold alone can't tell sequels apart: "civilization-v" vs
/// "civilization-vi" is ≈ 0.07, comfortably inside 0.15. A numeral veto
/// closes that hole: candidates whose numeric or roman tokens differ from the
/// query's are rejected outright (see [`numeral_signature`]), no matter how
/// small the edit distance.
///
/// Tie-break: when two entries share the lowest distance, the one with a
/// populated `steam_app_id` wins (the appid is a strictly stronger structural
/// signal). The implementation is O(N) per call, but the catalog is fixed at
/// ~20k entries and this only fires once per unmatched Steam app per scan, so
/// it stays well under the cost of the surrounding pipeline.
pub fn find_by_fuzzy_name(name: &str, threshold: f32) -> Option<&'static LudusaviEntry> {
    fuzzy_match_in(catalog(), name, threshold)
}

/// Look up a catalog entry whose slug is a **token prefix** of `name`, longest
/// first, so `"Surviving Mars Relaunched"` resolves to `Surviving Mars`.
///
/// This is the case neither exact nor fuzzy matching can reach. Save folders
/// routinely carry a qualifier the catalog title doesn't have (an edition like
/// `Relaunched` or `Definitive Edition`, a store suffix, a mod-loader tag) and
/// the extra word is far more than the ~1-edit-per-7-chars `find_by_fuzzy_name`
/// tolerates, so today the folder just becomes its own phantom game.
///
/// Two guards keep it honest:
///
/// * **Token boundary.** The query must continue with `-` after the match, so
///   `civilization-v` never claims `civilization-vi-saves`.
/// * **At least two tokens.** A one-word title is too generic to swallow a
///   longer name: `Fallout` must not claim `Fallout New Vegas`. With the
///   longest-match rule, a real two-token prefix still wins over a shorter one.
pub fn find_by_name_prefix(name: &str) -> Option<&'static LudusaviEntry> {
    let query = slugify(name);
    if query.is_empty() {
        return None;
    }
    let mut best: Option<&'static LudusaviEntry> = None;
    for entry in catalog() {
        if entry.slug.len() >= query.len() || !entry.slug.contains('-') {
            continue;
        }
        // `starts_with` FIRST: only then is `entry.slug.len()` known to be a
        // char boundary of `query`, and slicing at it safe.
        if !query.starts_with(entry.slug) || !query[entry.slug.len()..].starts_with('-') {
            continue;
        }
        if best.is_none_or(|b| entry.slug.len() > b.slug.len()) {
            best = Some(entry);
        }
    }
    best
}

/// Catalog-agnostic core of [`find_by_fuzzy_name`]. Exposed `pub(crate)` so the
/// unit tests can drive it against a fixed in-memory slice instead of the
/// embedded ~20k-entry global catalog, which keeps tie-break behaviour
/// deterministic and the test fast.
pub(crate) fn fuzzy_match_in<'a>(
    catalog: &'a [LudusaviEntry],
    name: &str,
    threshold: f32,
) -> Option<&'a LudusaviEntry> {
    let query = slugify(name);
    if query.is_empty() {
        return None;
    }
    let query_numerals = numeral_signature(&query);
    let mut best: Option<(&'a LudusaviEntry, f32)> = None;
    for entry in catalog {
        let max_len = query.len().max(entry.slug.len());
        if max_len == 0 {
            continue;
        }
        let distance = strsim::levenshtein(&query, entry.slug) as f32 / max_len as f32;
        if distance >= threshold {
            continue;
        }
        // Sequel veto: "dark-souls-ii" and "dark-souls-iii" are one edit
        // apart, far inside any useful threshold, but never the same game.
        // A numeral mismatch disqualifies the candidate outright.
        if numeral_signature(entry.slug) != query_numerals {
            continue;
        }
        match best {
            None => best = Some((entry, distance)),
            Some((current, current_dist)) => {
                if distance < current_dist {
                    best = Some((entry, distance));
                } else if (distance - current_dist).abs() < f32::EPSILON
                    && entry.steam_app_id.is_some()
                    && current.steam_app_id.is_none()
                {
                    // Tie: prefer the entry carrying a Steam appid.
                    best = Some((entry, distance));
                }
            }
        }
    }
    best.map(|(entry, _)| entry)
}

/// Ordered sequence of numeric tokens in a slug, arabic and roman unified:
/// `"final-fantasy-x-2"` gives `[10, 2]`, and `"hitman-2"` == `"hitman-ii"` gives
/// `[2]`. Roman numerals come from a fixed i to xx table: game sequels don't go
/// higher, and a full parser would happily read words like "mix" as numbers.
/// Single-letter tokens ("i", "v", "x") can also be genuine words; the veto
/// only fires when the *signatures* differ, and a same-game pair almost
/// always carries the same token on both sides, so the false-veto risk stays
/// negligible next to the cross-sequel mismatch it prevents.
fn numeral_signature(slug: &str) -> Vec<u64> {
    const ROMAN: &[(&str, u64)] = &[
        ("i", 1),
        ("ii", 2),
        ("iii", 3),
        ("iv", 4),
        ("v", 5),
        ("vi", 6),
        ("vii", 7),
        ("viii", 8),
        ("ix", 9),
        ("x", 10),
        ("xi", 11),
        ("xii", 12),
        ("xiii", 13),
        ("xiv", 14),
        ("xv", 15),
        ("xvi", 16),
        ("xvii", 17),
        ("xviii", 18),
        ("xix", 19),
        ("xx", 20),
    ];
    slug.split('-')
        .filter_map(|tok| {
            if !tok.is_empty() && tok.chars().all(|c| c.is_ascii_digit()) {
                tok.parse().ok()
            } else {
                ROMAN.iter().find(|(r, _)| *r == tok).map(|(_, n)| *n)
            }
        })
        .collect()
}

// ----- YAML → catalog conversion ----------------------------------------

/// Subset of the Ludusavi YAML schema we care about. Mirrors the
/// `hoard-admin manifest import` parser so behaviour stays in sync.
#[derive(Debug, Default, Deserialize)]
struct YamlEntry {
    #[serde(default)]
    alias: Option<String>,
    #[serde(default)]
    files: BTreeMap<String, YamlPath>,
    #[serde(default)]
    steam: Option<YamlSteamRef>,
    /// Ludusavi `registry:` block. Keys are full registry paths
    /// (`HKEY_CURRENT_USER/Software/...`); we ignore the per-entry
    /// `tags`/`when` payload here and just keep the key.
    #[serde(default)]
    registry: BTreeMap<String, serde::de::IgnoredAny>,
    /// `installDir:`, a map whose *keys* are the install folder names.
    #[serde(default, rename = "installDir")]
    install_dir: BTreeMap<String, serde::de::IgnoredAny>,
    /// `launch:`, a map whose *keys* are executable paths, usually
    /// `<base>`-relative. Only the basename is useful to us.
    #[serde(default)]
    launch: BTreeMap<String, serde::de::IgnoredAny>,
    #[serde(default)]
    cloud: Option<YamlCloud>,
    #[serde(default)]
    id: Option<YamlIds>,
}

/// `cloud:`, which storefronts' cloud sync the game supports. Only Steam
/// is actionable for us (it's the one that overlaps with what Hoard does).
#[derive(Debug, Default, Deserialize)]
struct YamlCloud {
    #[serde(default)]
    steam: bool,
}

/// `id:`, extra store identifiers beyond the primary `steam.id`.
#[derive(Debug, Default, Deserialize)]
struct YamlIds {
    #[serde(default, rename = "steamExtra")]
    steam_extra: Vec<u64>,
    #[serde(default)]
    lutris: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct YamlPath {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<YamlWhen>,
}

#[derive(Debug, Default, Deserialize)]
struct YamlWhen {
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    store: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YamlSteamRef {
    id: u64,
}

/// Parse Ludusavi YAML and emit our compact [`GameRecord`] catalog.
///
/// This is the in-Rust port of `data/convert-ludusavi.py` so the desktop
/// can refresh the catalog at runtime without shelling out to Python.
/// Behaviour matches the Python script byte-for-byte: same skip rules
/// (alias, no-paths, non-save tags), same OS expansion of empty
/// `when:` clauses, same slug rules.
pub fn convert_yaml_to_catalog(yaml_text: &str) -> Result<Vec<GameRecord>, CatalogError> {
    Ok(convert_yaml(yaml_text)?.0)
}

/// Full conversion: the save-path catalog **and** the title-only index.
///
/// The manifest describes ~53k games but only ~21k of them have a save path
/// we could ever back up; the rest are entries that carry nothing but a
/// title, a Steam appid and a `launch:` block. Those are useless for
/// detecting *saves*, which is why the catalog drops them, but they are
/// exactly what's needed to put a **name** on a running process or an appid
/// (see [`TitleEntry`]). Keeping them out of the catalog proper matters:
/// every detection pass iterates the catalog, so tripling its length to
/// carry names would slow down the scan for no detection benefit.
pub fn convert_yaml(yaml_text: &str) -> Result<(Vec<GameRecord>, Vec<TitleRecord>), CatalogError> {
    let games = match convert_by_entry(yaml_text) {
        Some(games) => games,
        None => serde_yaml::from_str::<BTreeMap<String, YamlEntry>>(yaml_text)?
            .into_iter()
            .filter_map(|(name, entry)| convert_entry(entry).map(|game| (name, game)))
            .collect(),
    };
    Ok(finish_conversion(games))
}

/// One manifest entry, already cut down to what the catalogue keeps. It is what
/// the conversion holds per game while it reads the rest, instead of the raw YAML.
struct Converted {
    paths: PathsRecord,
    registry: Vec<RegistryRecord>,
    launch_exes: Vec<String>,
    launch_paths: Vec<String>,
    steam_app_id: Option<u64>,
    install_dirs: Vec<String>,
    steam_extra_ids: Vec<u64>,
    lutris_slug: Option<String>,
    cloud_steam: bool,
}

/// `None` for an alias, which the catalogue skips.
fn convert_entry(entry: YamlEntry) -> Option<Converted> {
    if entry.alias.is_some() {
        return None;
    }
    Some(Converted {
        paths: transform_files(&entry.files),
        registry: transform_registry(&entry.registry),
        launch_exes: launch_basenames(&entry.launch),
        launch_paths: launch_rel_paths(&entry.launch),
        steam_app_id: entry.steam.as_ref().map(|s| s.id),
        install_dirs: entry.install_dir.keys().cloned().collect(),
        steam_extra_ids: entry
            .id
            .as_ref()
            .map(|i| i.steam_extra.clone())
            .unwrap_or_default(),
        lutris_slug: entry.id.as_ref().and_then(|i| i.lutris.clone()),
        cloud_steam: entry.cloud.as_ref().is_some_and(|c| c.steam),
    })
}

/// The manifest parsed one game at a time.
///
/// `serde_yaml` builds a whole document in memory before handing any of it over,
/// and for the 17.5 MB manifest that peaked at 488 MB, which glibc then kept: in
/// the service, which never exits, for good. Every game is a top-level key, and a
/// line that starts at column 0 can only be one (block content is always
/// indented), so the text splits there into small documents that parse on their
/// own and shrink to a [`Converted`] straight away.
///
/// `None` when the text does not have that shape: a directive, a second document,
/// a key repeated, or a chunk that does not parse alone (an alias pointing into
/// another game). The caller then parses it whole, which is always right, only
/// heavier. The manifest as published had none of those on 2026-09-13.
fn convert_by_entry(yaml_text: &str) -> Option<BTreeMap<String, Converted>> {
    let mut games = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut take = |chunk: &str| -> Option<()> {
        let parsed: BTreeMap<String, YamlEntry> = serde_yaml::from_str(chunk).ok()?;
        for (name, entry) in parsed {
            if !seen.insert(name.clone()) {
                return None;
            }
            if let Some(game) = convert_entry(entry) {
                games.insert(name, game);
            }
        }
        Some(())
    };

    let mut chunk_start: Option<usize> = None;
    let mut opened = false;
    let mut offset = 0;
    for line in yaml_text.split_inclusive('\n') {
        let at = offset;
        offset += line.len();
        let Some(&first) = line.as_bytes().first() else {
            continue;
        };
        if matches!(first, b' ' | b'\t' | b'#' | b'\n' | b'\r') {
            continue;
        }
        if line.starts_with("---") {
            // The marker the manifest opens with. Anywhere else it starts a second
            // document.
            if opened {
                return None;
            }
            opened = true;
            continue;
        }
        if matches!(first, b'%' | b'?' | b':' | b'-') || line.starts_with("...") {
            return None;
        }
        opened = true;
        if let Some(start) = chunk_start {
            take(&yaml_text[start..at])?;
        }
        chunk_start = Some(at);
    }
    if let Some(start) = chunk_start {
        take(&yaml_text[start..])?;
    }
    Some(games)
}

fn finish_conversion(games: BTreeMap<String, Converted>) -> (Vec<GameRecord>, Vec<TitleRecord>) {
    let mut out = Vec::with_capacity(games.len());
    let mut titles = Vec::new();
    let mut seen_slugs: HashSet<String> = HashSet::with_capacity(games.len());

    for (display_name, game) in games {
        let Converted {
            paths,
            registry,
            launch_exes,
            launch_paths,
            steam_app_id,
            install_dirs,
            steam_extra_ids,
            lutris_slug,
            cloud_steam,
        } = game;
        if paths.windows.is_empty()
            && paths.linux.is_empty()
            && paths.mac.is_empty()
            && registry.is_empty()
        {
            // No save path anywhere: keep the name only, and only when it
            // can actually be looked up by something.
            if steam_app_id.is_some() || !launch_exes.is_empty() {
                titles.push(TitleRecord {
                    display_name,
                    steam_app_id,
                    launch_exes,
                });
            }
            continue;
        }

        let mut slug = slugify(&display_name);
        if !seen_slugs.insert(slug.clone()) {
            // Disambiguate the rare collision so the catalog stays a
            // proper map keyed on slug.
            let mut i = 2u32;
            loop {
                let candidate = format!("{slug}-{i}");
                if seen_slugs.insert(candidate.clone()) {
                    slug = candidate;
                    break;
                }
                i += 1;
            }
        }

        out.push(GameRecord {
            slug,
            display_name,
            steam_app_id,
            paths,
            registry,
            install_dirs,
            launch_exes,
            launch_paths,
            steam_extra_ids,
            lutris_slug,
            cloud_steam,
        });
    }

    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    titles.sort_by(|a: &TitleRecord, b: &TitleRecord| a.display_name.cmp(&b.display_name));
    (out, titles)
}

/// Executable basenames from a `launch:` block, lowercased and deduped.
///
/// Keys look like `<base>/Binaries/Win64/Game.exe` or `<base>/run.sh`; only
/// the leaf identifies the process. Anything that isn't plausibly an
/// executable leaf is dropped: a launch key can carry a `<base>`-only entry
/// or a directory, and those would match every process in that folder.
/// Executables that run games rather than being one. See the exe index.
const RUNTIME_EXES: &[&str] = &[
    "steam",
    "steam.exe",
    "steam.sh",
    "java",
    "java.exe",
    "javaw",
    "javaw.exe",
    "mono",
    "mono.exe",
    "electron",
    "electron.exe",
    "node",
    "node.exe",
    "python",
    "python3",
    "python.exe",
    "wine",
    "wine64",
    "cmd.exe",
];

fn launch_rel_paths(launch: &BTreeMap<String, serde::de::IgnoredAny>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in launch.keys() {
        let norm = key.replace('\\', "/");
        let trimmed = norm.trim();
        let lower = trimmed.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("<base>/")
            .or_else(|| lower.strip_prefix("<game>/"))
            .unwrap_or(&lower)
            .trim_start_matches('/');
        let leaf = rest.rsplit('/').next().unwrap_or_default();
        if rest.is_empty() || rest.contains('<') || leaf.len() < 3 {
            continue;
        }
        let rel = rest.to_string();
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

fn launch_basenames(launch: &BTreeMap<String, serde::de::IgnoredAny>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in launch.keys() {
        let leaf = key
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        // A leftover placeholder or an empty leaf is not an executable.
        if leaf.is_empty() || leaf.contains('<') || leaf.len() < 3 {
            continue;
        }
        if !out.contains(&leaf) {
            out.push(leaf);
        }
    }
    out
}

/// Download upstream Ludusavi YAML, convert it, and persist as the runtime
/// override at [`runtime_override_path`]. Returns the count of games in
/// the new catalog so callers can show "Updated to N games" toasts.
///
/// `yaml_text` should be the full upstream manifest body; the desktop
/// command fetches it via `reqwest` so this crate doesn't grow an HTTP
/// dependency.
pub fn save_runtime_override(yaml_text: &str) -> Result<usize, CatalogError> {
    let (catalog, titles) = convert_yaml(yaml_text)?;
    let path = runtime_override_path().ok_or(CatalogError::NoCacheDir)?;
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| CatalogError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
    }
    write_atomic(&path, &serde_json::to_vec(&catalog)?)?;
    // Best-effort: a failure here costs nicer names on unknown processes,
    // never detection itself, so it must not fail the catalog update.
    if let Some(tp) = titles_override_path() {
        if let Err(e) = write_atomic(&tp, &serde_json::to_vec(&titles)?) {
            tracing::warn!(error = %e, "couldn't write the title index override");
        }
    }
    tracing::info!(
        path = %path.display(),
        count = catalog.len(),
        titles = titles.len(),
        "wrote Ludusavi catalog runtime override"
    );
    Ok(catalog.len())
}

/// Write `bytes` to `path` via a same-directory temp file + rename so a
/// crash mid-write can't corrupt the catalog.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CatalogError> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| CatalogError::Io {
        path: tmp.display().to_string(),
        source: e,
    })?;
    std::fs::rename(&tmp, path).map_err(|e| CatalogError::Io {
        path: path.display().to_string(),
        source: e,
    })
}

/// Convert a Ludusavi `files:` block into per-OS `SavePathRecord`s.
fn transform_files(files: &BTreeMap<String, YamlPath>) -> PathsRecord {
    let mut out = PathsRecord::default();

    for (path_template, p) in files {
        // Keep only save paths. Many entries have no tags at all -- we
        // keep those too (Ludusavi convention is "if no tags, it's a save").
        if !p.tags.is_empty() && !p.tags.iter().any(|t| t == "save") {
            continue;
        }

        let oses: Vec<&'static str> = if p.when.is_empty() {
            vec!["windows", "linux", "mac"]
        } else {
            let mut v: Vec<&'static str> = p
                .when
                .iter()
                .filter_map(|w| w.os.as_deref().and_then(normalise_os))
                .collect();
            v.sort();
            v.dedup();
            if v.is_empty() {
                v = vec!["windows", "linux", "mac"];
            }
            v
        };

        let constraints: Vec<ConstraintRecord> = if p.when.is_empty() {
            vec![ConstraintRecord { store: None }]
        } else {
            p.when
                .iter()
                .map(|w| ConstraintRecord {
                    store: w.store.clone(),
                })
                .collect()
        };

        let tags = if p.tags.is_empty() {
            vec!["save".into()]
        } else {
            p.tags.clone()
        };

        let entry = SavePathRecord {
            path: path_template.clone(),
            constraints,
            tags,
        };

        for os in oses {
            match os {
                "windows" => out.windows.push(entry.clone()),
                "linux" => out.linux.push(entry.clone()),
                "mac" => out.mac.push(entry.clone()),
                _ => {}
            }
        }
    }

    out
}

/// Convert a Ludusavi `registry:` block into a flat `Vec<RegistryRecord>`.
///
/// Each map key becomes the `RegistryRecord::key`. We never populate
/// `value` here: Ludusavi's upstream YAML doesn't carry per-value
/// metadata, so callers default to reading the subkey's default value
/// (handled by `pathexpand::expand_registry_path` on Windows). Order is
/// stable thanks to `BTreeMap`.
fn transform_registry(registry: &BTreeMap<String, serde::de::IgnoredAny>) -> Vec<RegistryRecord> {
    registry
        .keys()
        .map(|k| RegistryRecord {
            key: k.clone(),
            value: None,
        })
        .collect()
}

fn normalise_os(s: &str) -> Option<&'static str> {
    match s.to_ascii_lowercase().as_str() {
        "windows" | "win" => Some("windows"),
        "linux" => Some("linux"),
        "mac" | "macos" | "osx" | "darwin" => Some("mac"),
        _ => None,
    }
}

/// Lower-kebab slug. Mirrors `slugify` in `data/convert-ludusavi.py` and
/// in `hoard-admin::commands::manifest::slugify` so all three stay
/// byte-compatible, so the same input always produces the same slug.
///
/// Public so detection code can slugify a Steam app's display name and
/// fall back to a slug-based catalog lookup when the catalog entry lacks
/// `steam_app_id`. **Never duplicate this algorithm**: divergence here
/// silently breaks the cross-reference.
///
/// The implementation moved to `hoard_core::ids::slugify` with the newtype
/// gate (ADR 0021 C.3): `GameSlug::repair` re-derives a poisoned slug with
/// exactly this function, so the two must be the same code, not two copies
/// that agree today. This stays as the crate's public name.
pub use hoard_core::ids::slugify;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_several_games_write_names_none_of_them() {
        let mut entries: Vec<GameRecord> = serde_json::from_value(serde_json::json!([
            {"slug": "edge-of-nowhere", "display_name": "Edge of Nowhere", "paths": {"windows": [
                {"path": "<home>/.insomniac/InsomniacEngine"},
                {"path": "<winDocuments>/Edge of Nowhere"},
            ]}},
            {"slug": "other-game", "display_name": "Other Game", "paths": {"windows": [
                {"path": "<home>/.insomniac/InsomniacEngine"},
            ]}},
        ]))
        .unwrap();
        assert!(entries.iter_mut().all(drop_shared_paths));
        let paths = |i: usize| -> Vec<&str> {
            entries[i]
                .paths
                .windows
                .iter()
                .map(|p| p.path.as_str())
                .collect()
        };
        assert_eq!(paths(0), ["<winDocuments>/Edge of Nowhere"]);
        // Only the game it was wrongly given to loses it.
        assert_eq!(paths(1), ["<home>/.insomniac/InsomniacEngine"]);

        // With nothing else to look in, the game leaves the catalogue.
        let mut alone: Vec<GameRecord> = serde_json::from_value(serde_json::json!([
            {"slug": "edge-of-nowhere", "display_name": "Edge of Nowhere", "paths": {"windows": [
                {"path": "<home>/.insomniac/InsomniacEngine"},
            ]}},
        ]))
        .unwrap();
        assert!(!drop_shared_paths(&mut alone[0]));
    }

    #[test]
    fn a_save_folder_the_manifest_lacks_is_added_once() {
        let mut games: Vec<GameRecord> = serde_json::from_value(serde_json::json!([
            {"slug": "unturned", "display_name": "Unturned", "paths": {"windows": [
                {"path": "<base>/Worlds", "tags": ["save"]},
            ]}},
            {"slug": "other-game", "display_name": "Other Game", "paths": {}},
        ]))
        .unwrap();
        games.iter_mut().for_each(add_missing_paths);
        let paths = &games[0].paths;
        for list in [&paths.windows, &paths.linux, &paths.mac] {
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].path, "<base>/Worlds");
        }
        assert!(games[1].paths.windows.is_empty());
    }

    const SPLIT_SAMPLE: &str = r#"---
# a comment before the first game
"! Quoted: Title !":
  files:
    <base>/save:
      tags:
        - save
      when:
        - os: windows
  steam:
    id: 10
.hack//G.U. Last Recode:
  installDir:
    hack GU: {}
  launch:
    <base>/hackGU.exe:
      - when:
          - os: windows
  steam:
    id: 525480
# a comment between two games
Alias Game:
  alias: Zeta
Title Only:
  steam:
    id: 99
Zeta:
  files:
    <home>/.zeta/save.dat:
      tags:
        - save
  registry:
    HKEY_CURRENT_USER/Software/Zeta: {}
"#;

    fn whole(yaml: &str) -> (Vec<GameRecord>, Vec<TitleRecord>) {
        let parsed: BTreeMap<String, YamlEntry> = serde_yaml::from_str(yaml).unwrap();
        finish_conversion(
            parsed
                .into_iter()
                .filter_map(|(name, entry)| convert_entry(entry).map(|game| (name, game)))
                .collect(),
        )
    }

    #[test]
    fn one_game_at_a_time_converts_exactly_like_the_whole_document() {
        let split = finish_conversion(convert_by_entry(SPLIT_SAMPLE).expect("splits"));
        let whole = whole(SPLIT_SAMPLE);
        assert_eq!(
            serde_json::to_string(&split).unwrap(),
            serde_json::to_string(&whole).unwrap()
        );
        assert_eq!(
            split.0.len(),
            2,
            "the quoted title and Zeta have save paths"
        );
        assert_eq!(
            split.1.len(),
            2,
            "the .hack launcher and the title-only entry"
        );
    }

    #[test]
    fn an_alias_into_another_game_falls_back_to_the_whole_document() {
        let yaml = "A:\n  files: &shared\n    <home>/a:\n      tags:\n        - save\nB:\n  files: *shared\n";
        assert!(convert_by_entry(yaml).is_none());
        let (catalog, _) = convert_yaml(yaml).unwrap();
        assert_eq!(catalog.len(), 2);
    }

    /// The published manifest, which no sample stands in for. By hand:
    /// `HOARD_MANIFEST_YAML=manifest.yaml cargo test -p hoard-manifest -- --ignored real_manifest`
    #[test]
    #[ignore]
    fn the_real_manifest_converts_the_same_one_game_at_a_time() {
        let Ok(path) = std::env::var("HOARD_MANIFEST_YAML") else {
            return;
        };
        let yaml = std::fs::read_to_string(path).unwrap();
        let split = finish_conversion(convert_by_entry(&yaml).expect("the manifest splits"));
        assert_eq!(
            serde_json::to_string(&split).unwrap(),
            serde_json::to_string(&whole(&yaml)).unwrap()
        );
    }

    #[test]
    fn a_second_document_falls_back_to_the_whole_parse() {
        assert!(convert_by_entry("---\nA:\n  steam:\n    id: 1\n---\nB: {}\n").is_none());
    }

    #[test]
    fn catalog_parses_and_is_nonempty() {
        let cat = catalog();
        assert!(
            cat.len() > 1000,
            "expected the bundled Ludusavi catalog to have thousands of \
             entries; got {}",
            cat.len()
        );
    }

    #[test]
    fn catalog_entries_have_at_least_one_path() {
        // Mirror of the converter's skip rule: an entry earns its slot with
        // a save path on some OS **or** a registry key (registry-only
        // entries feed detection's registry-expand stage on Windows).
        for entry in catalog() {
            assert!(
                !entry.paths.windows.is_empty()
                    || !entry.paths.linux.is_empty()
                    || !entry.paths.mac.is_empty()
                    || !entry.registry.is_empty(),
                "{} has no paths on any OS and no registry keys",
                entry.slug
            );
        }
    }

    #[test]
    fn catalog_slugs_are_unique() {
        let cat = catalog();
        let mut seen = std::collections::HashSet::with_capacity(cat.len());
        for e in cat {
            assert!(seen.insert(e.slug), "duplicate slug in catalog: {}", e.slug);
        }
    }

    #[test]
    fn slugify_examples() {
        assert_eq!(slugify("Stardew Valley"), "stardew-valley");
        assert_eq!(
            slugify("The Witcher 3: Wild Hunt"),
            "the-witcher-3-wild-hunt"
        );
        assert_eq!(slugify("---"), "game");
        assert_eq!(slugify(""), "game");
        // Leading non-alnum: prefixed with `g`.
        assert_eq!(slugify("123"), "123");
    }

    #[test]
    fn convert_minimal_yaml_smoke() {
        let yaml = "Stardew Valley:\n  files:\n    \"<winAppData>/StardewValley/Saves\":\n      tags: [save]\n  steam:\n    id: 413150\n";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        assert_eq!(cat.len(), 1);
        assert_eq!(cat[0].slug, "stardew-valley");
        assert_eq!(cat[0].steam_app_id, Some(413150));
        // No `when:` → applies to every OS.
        assert_eq!(cat[0].paths.windows.len(), 1);
        assert_eq!(cat[0].paths.linux.len(), 1);
        assert_eq!(cat[0].paths.mac.len(), 1);
    }

    #[test]
    fn convert_skips_alias_and_no_paths() {
        let yaml = "\
Real Game:
  files:
    \"<winAppData>/X\":
      tags: [save]
Aliased:
  alias: Real Game
Empty Game:
  files: {}
";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        assert_eq!(cat.len(), 1);
        assert_eq!(cat[0].slug, "real-game");
    }

    #[test]
    fn convert_drops_non_save_tags() {
        let yaml = "\
Game X:
  files:
    \"<winAppData>/X\":
      tags: [config]
";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        // No paths kept → entry skipped.
        assert!(cat.is_empty());
    }

    /// Builds a minimal [`LudusaviEntry`] for fuzzy-match tests so the
    /// behaviour is deterministic (no dependency on the embedded ~20k catalog).
    fn entry(slug: &str, steam_app_id: Option<u64>) -> LudusaviEntry {
        GameRecord {
            slug: slug.to_string(),
            display_name: slug.to_string(),
            steam_app_id,
            ..Default::default()
        }
        .leak()
    }

    #[test]
    fn fuzzy_matches_minor_typo() {
        let cat = vec![
            entry("stardew-valley", Some(413150)),
            entry("celeste", Some(504230)),
        ];
        let hit = fuzzy_match_in(&cat, "stardew vally", 0.15).expect("fuzzy hit");
        assert_eq!(hit.slug, "stardew-valley");
    }

    #[test]
    fn fuzzy_rejects_distant_names() {
        let cat = vec![
            entry("civilization-v", Some(8930)),
            entry("destiny-2", Some(1085660)),
        ];
        // "civilization" sits within edit distance of "civilization-v"
        // (0.14 < 0.15) but carries no numeral, so the sequel veto rejects it
        // instead of guessing which entry in the series was meant.
        assert!(fuzzy_match_in(&cat, "civilization", 0.15).is_none());
        // And "destiny" must not match the unrelated "civilization-v".
        let hit = fuzzy_match_in(&cat, "destiny", 0.15);
        assert!(
            hit.is_none_or(|e| e.slug != "civilization-v"),
            "destiny should not collapse onto civilization-v: got {:?}",
            hit.map(|e| e.slug)
        );
    }

    #[test]
    fn fuzzy_prefers_steam_id() {
        // Two slugs at identical distance from the query; only one has a
        // steam_app_id, and that one must win. Iteration order: the no-id entry
        // comes first so the tie-break has to actively replace it.
        let cat = vec![entry("aaa", None), entry("aab", Some(42))];
        // "aac" is exactly 1 edit from each slug ⇒ same normalised distance.
        let hit = fuzzy_match_in(&cat, "aac", 0.5).expect("fuzzy hit");
        assert_eq!(hit.slug, "aab");
        assert_eq!(hit.steam_app_id, Some(42));
    }

    #[test]
    fn fuzzy_returns_none_below_threshold() {
        let cat = vec![entry("portal-2", Some(620))];
        // "minecraft" vs "portal-2": normalised distance ≈ 1.0, far above 0.15.
        assert!(fuzzy_match_in(&cat, "minecraft", 0.15).is_none());
    }

    #[test]
    fn fuzzy_vetoes_sequel_numeral_mismatch() {
        // "dark-souls-ii" vs "dark-souls-iii" is one edit over 14 chars
        // (about 0.071 < 0.15): inside the threshold, but a different game.
        let cat = vec![entry("dark-souls-iii", Some(374320))];
        assert!(fuzzy_match_in(&cat, "Dark Souls II", 0.15).is_none());
        // Extra numeral token: "final-fantasy-x-2" vs "final-fantasy-x"
        // (≈ 0.118 < 0.15) must also be vetoed.
        let cat = vec![entry("final-fantasy-x", Some(359870))];
        assert!(fuzzy_match_in(&cat, "Final Fantasy X-2", 0.15).is_none());
    }

    #[test]
    fn fuzzy_accepts_equivalent_numeral_spellings() {
        // Arabic vs roman spellings of the same number are the same
        // signature, so the veto must not fire and only the distance decides.
        let cat = vec![entry("hitman-2", Some(863550))];
        let hit = fuzzy_match_in(&cat, "Hitman II", 0.5).expect("fuzzy hit");
        assert_eq!(hit.slug, "hitman-2");
    }

    #[test]
    fn parses_registry_field_from_entry() {
        // Deserialise a synthetic catalog entry whose JSON includes the
        // new `registry` field. Verifies the schema accepts the field
        // and turns it into a `Vec<RegistryRecord>` with a single key and
        // `value: None` (the Ludusavi default).
        let json = r#"{
            "slug": "skyrim",
            "display_name": "Skyrim",
            "paths": { "windows": [], "linux": [], "mac": [] },
            "registry": [
                { "key": "HKEY_CURRENT_USER/Software/Bethesda Softworks/Skyrim" }
            ]
        }"#;
        let entry: GameRecord = serde_json::from_str(json).expect("entry parses");
        assert_eq!(entry.registry.len(), 1);
        assert_eq!(
            entry.registry[0].key,
            "HKEY_CURRENT_USER/Software/Bethesda Softworks/Skyrim"
        );
        assert!(entry.registry[0].value.is_none());
    }

    #[test]
    fn entry_without_registry_defaults_to_empty() {
        // Older catalog snapshots omit the field entirely; the `#[serde(default)]`
        // attribute must give us an empty vec instead of a parse error.
        let json = r#"{
            "slug": "stardew-valley",
            "display_name": "Stardew Valley",
            "paths": { "windows": [], "linux": [], "mac": [] }
        }"#;
        let entry: GameRecord = serde_json::from_str(json).expect("entry parses");
        assert!(entry.registry.is_empty());
    }

    #[test]
    fn convert_yaml_extracts_registry_keys() {
        // The upstream YAML's `registry:` block must surface as
        // `RegistryRecord`s on the resulting catalog entry, even when the
        // entry also has `files:`.
        let yaml = "\
Skyrim:
  files:
    \"<winDocuments>/My Games/Skyrim\":
      tags: [save]
  registry:
    \"HKEY_CURRENT_USER/Software/Bethesda Softworks/Skyrim\":
      tags: [save]
      when:
        - os: windows
";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        assert_eq!(cat.len(), 1);
        assert_eq!(cat[0].registry.len(), 1);
        assert_eq!(
            cat[0].registry[0].key,
            "HKEY_CURRENT_USER/Software/Bethesda Softworks/Skyrim"
        );
        assert!(cat[0].registry[0].value.is_none());
    }

    #[test]
    fn convert_yaml_keeps_registry_only_entries() {
        // A game with registry-only saves (no `files:`) must not be
        // discarded as "no paths on any OS"; the registry block is a
        // valid path source.
        let yaml = "\
Registry Only Game:
  registry:
    \"HKEY_CURRENT_USER/Software/Acme/RegOnly\":
      tags: [save]
";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        assert_eq!(cat.len(), 1);
        assert_eq!(cat[0].slug, "registry-only-game");
        assert_eq!(cat[0].registry.len(), 1);
    }

    #[test]
    fn convert_yaml_keeps_launch_installdir_flatpak_and_cloud() {
        let yaml = "\
Elden Ring:
  files:
    \"<winAppData>/EldenRing\":
      tags: [save]
  installDir:
    ELDEN RING: {}
  launch:
    \"<base>/Game/eldenring.exe\": []
    \"<base>/start_protected_game.exe\": []
  cloud:
    steam: true
  id:
    steamExtra: [1245621, 1245622]
    lutris: elden-ring
  steam:
    id: 1245620
";
        let cat = convert_yaml_to_catalog(yaml).unwrap();
        assert_eq!(cat.len(), 1);
        let e = &cat[0];
        assert_eq!(e.install_dirs, ["ELDEN RING"]);
        // Basenames only, lowercased, in key order.
        assert_eq!(e.launch_exes, ["eldenring.exe", "start_protected_game.exe"]);
        assert_eq!(
            e.launch_paths,
            ["game/eldenring.exe", "start_protected_game.exe"]
        );
        assert_eq!(e.steam_extra_ids, [1245621, 1245622]);
        assert_eq!(e.lutris_slug.as_deref(), Some("elden-ring"));
        assert!(e.cloud_steam);
    }

    #[test]
    fn a_game_without_save_paths_becomes_a_title_not_a_catalog_entry() {
        // Two thirds of the manifest looks like this. It must name a
        // process without ever being offered as something to back up.
        let yaml = "\
War Selection:
  launch:
    \"<base>/WarSelection.exe\": []
  steam:
    id: 1013740
Nameless:
  installDir:
    Nameless: {}
";
        let (cat, titles) = convert_yaml(yaml).unwrap();
        assert!(cat.is_empty(), "no save path ⇒ nothing to track");
        // "Nameless" has neither appid nor launch: nothing to look it up by.
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].display_name, "War Selection");
        assert_eq!(titles[0].launch_exes, ["warselection.exe"]);
        assert_eq!(titles[0].steam_app_id, Some(1013740));
    }

    #[test]
    fn launch_basenames_drops_placeholders_and_stubs() {
        let mut launch: BTreeMap<String, serde::de::IgnoredAny> = BTreeMap::new();
        for k in ["<base>", "<base>/", "<base>/a", "<base>/dir/Game.EXE"] {
            launch.insert(k.to_string(), serde_yaml::from_str("~").unwrap());
        }
        // Only the real executable survives: a bare `<base>`, a trailing
        // slash and a 1-char leaf would each match far too much.
        assert_eq!(launch_basenames(&launch), ["game.exe"]);
    }

    #[test]
    fn exe_index_resolves_a_unique_name_and_vetoes_a_shared_one() {
        // Against the real embedded catalog: an executable that belongs to
        // exactly one game resolves, and one shared by hundreds must not.
        assert_eq!(
            find_by_exe("factorio.exe").map(|e| e.slug),
            Some("factorio"),
            "a unique executable should resolve to its game"
        );
        // Path form and casing are normalised to the same key.
        assert_eq!(
            find_by_exe("/home/u/.factorio/bin/x64/Factorio.exe").map(|e| e.slug),
            Some("factorio"),
        );
        // `game.exe` is claimed by ~730 games; resolving it to any one of
        // them would hand a save folder (and its playtime) to a coin flip.
        assert!(
            find_by_exe("game.exe").is_none(),
            "ambiguous exe must be vetoed"
        );
        assert!(title_for_exe("game.exe").is_none());
        for shared in [
            "launcher.exe",
            "nw.exe",
            "dosbox.exe",
            "scummvm.exe",
            "steam",
            "java.exe",
            "mono",
        ] {
            assert!(
                find_by_exe(shared).is_none(),
                "{shared} should be ambiguous"
            );
        }
    }

    #[test]
    fn override_without_launch_paths_counts_as_outdated() {
        let mut old = GameRecord {
            slug: "elden-ring".into(),
            ..Default::default()
        };
        let json = |game: &GameRecord| serde_json::to_string(&[game]).unwrap();
        assert!(is_outdated_override(&json(&old)));
        old.launch_exes.push("eldenring.exe".into());
        assert!(is_outdated_override(&json(&old)));
        old.launch_paths.push("game/eldenring.exe".into());
        assert!(!is_outdated_override(&json(&old)));
        // An empty catalogue has nothing to be old.
        assert!(!is_outdated_override("[]"));
    }

    #[test]
    fn titles_name_games_that_have_no_save_path() {
        // The whole point of the title index: a game with no trackable save
        // still gets a name, and never shows up as something to back up.
        assert!(!titles().is_empty());
        assert!(
            title_for_app_id(1245620).is_some(),
            "appid should name a game"
        );
    }

    #[test]
    fn steam_extra_ids_resolve_to_the_same_game() {
        // A regional/demo appid must find the game rather than nothing. Pick
        // a real one from the catalog so the test tracks upstream data.
        let with_extra = catalog()
            .iter()
            .find(|e| !e.steam_extra_ids.is_empty())
            .expect("catalog should carry steamExtra ids");
        let extra = with_extra.steam_extra_ids[0];
        assert!(
            find_by_steam_app_id(extra).is_some(),
            "secondary appid {extra} should resolve"
        );
    }

    /// Regenerates the embedded catalog + title index from a manifest YAML.
    /// Not a test but a generator, skipped unless asked:
    ///
    /// ```sh
    /// GEN_CATALOG=/path/to/manifest.yaml cargo test -p hoard-manifest -- --ignored regenerate
    /// ```
    ///
    /// Using the real converter (instead of the Python script) is the point:
    /// what ships can't drift from what a runtime refresh would produce.
    #[test]
    #[ignore = "generator; set GEN_CATALOG=<manifest.yaml>"]
    fn regenerate_embedded_catalog() {
        let Ok(src) = std::env::var("GEN_CATALOG") else {
            panic!("set GEN_CATALOG=<path to manifest.yaml>");
        };
        let yaml = std::fs::read_to_string(&src).expect("reading manifest");
        let (cat, titles) = convert_yaml(&yaml).expect("converting manifest");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        for (name, bytes) in [
            (
                "ludusavi-catalog.json.zst",
                serde_json::to_vec(&cat).unwrap(),
            ),
            (
                "ludusavi-titles.json.zst",
                serde_json::to_vec(&titles).unwrap(),
            ),
        ] {
            let raw = bytes.len();
            let packed = zstd::encode_all(bytes.as_slice(), 12).unwrap();
            println!("{name}: {raw} → {} bytes", packed.len());
            std::fs::write(dir.join(name), packed).unwrap();
        }
        println!("catalog: {} entries, titles: {}", cat.len(), titles.len());
    }
}
