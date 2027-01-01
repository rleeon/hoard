//! The Tauri bridge for adding emulators by hand.
//!
//! The catalogue, path resolution and the two probes (a portable install on
//! another drive, splitting per title) live in [`hoard_agent::emulators`]: they are
//! detection, and detection is shared by both frontends. What is left here are the
//! `#[tauri::command]`s that serve that data to the UI, plus the live process
//! picker.

use std::path::Path;

use hoard_agent::correlation::CorrelationStore;
use hoard_agent::{anyps5, emulators};
use serde::Serialize;

use hoard_agent::proclist::RunningProcess;

/// One catalogue entry, with its paths already resolved for this machine.
#[derive(Debug, Clone, Serialize)]
pub struct EmulatorPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub system: &'static str,
    pub processes: Vec<&'static str>,
    /// Native save folders that exist on this machine; the first is the best
    /// default. It can come back empty (a portable emulator, an install off the
    /// beaten path), and then the UI asks the user for the folder.
    pub save_paths: Vec<String>,
    /// True when this emulator's save root can be split into one folder per game.
    /// The UI then offers picking titles instead of adding the whole tree.
    pub splits_per_title: bool,
    /// See [`emulators::shares_executable`].
    pub shares_executable: bool,
}

/// The emulator catalogue with its folders resolved against the host. It feeds the
/// "Add emulator" dialog. Cheap (a handful of `stat`s) except when drives have to be
/// probed, hence the `spawn_blocking`.
#[tauri::command]
pub async fn list_emulator_presets() -> Result<Vec<EmulatorPreset>, String> {
    tokio::task::spawn_blocking(|| {
        let retrobat: Vec<_> = hoard_agent::retrobat::installs()
            .iter()
            .flat_map(|r| r.save_folders())
            .filter(|f| f.system.is_none())
            .collect();
        let ps5 = anyps5_folders();
        emulators::CATALOG
            .iter()
            .map(|def| {
                // Installed first, portable second: when somebody has both, the
                // installed copy is the one their emulator opens by default and it
                // should be the default here too.
                let mut save_paths = emulators::resolve_save_paths(def);
                let in_retrobat = retrobat
                    .iter()
                    .filter(|f| f.def.id == def.id)
                    .map(|f| f.path.clone());
                for p in emulators::portable_save_paths(def)
                    .into_iter()
                    .chain(in_retrobat)
                {
                    let s = p.to_string_lossy().into_owned();
                    if !save_paths.contains(&s) {
                        save_paths.push(s);
                    }
                }
                if def.title_layout == Some(emulators::TitleLayout::AnyPs5) {
                    save_paths.extend(ps5.iter().cloned());
                }
                // The best guess is only for when there is nothing to show.
                if save_paths.iter().any(|p| Path::new(p).is_dir()) {
                    save_paths.retain(|p| Path::new(p).is_dir());
                }
                EmulatorPreset {
                    id: def.id,
                    display_name: def.display_name,
                    system: def.system,
                    processes: def.processes.to_vec(),
                    save_paths,
                    splits_per_title: def.title_layout.is_some(),
                    shares_executable: emulators::shares_executable(def),
                }
            })
            .collect()
    })
    .await
    .map_err(|e| format!("Couldn't read the emulator catalogue: {e}"))
}

/// The folders that hold games AnyPS5 converted, the one with most of them first.
fn anyps5_folders() -> Vec<String> {
    let seen = CorrelationStore::default_path()
        .map(|p| CorrelationStore::load(&p))
        .unwrap_or_default();
    let mut folders: Vec<(String, usize)> = Vec::new();
    for game in anyps5::installs(seen.launched_exes()) {
        let Some(place) = game.dir.parent().map(|p| p.to_string_lossy().into_owned()) else {
            continue;
        };
        match folders.iter_mut().find(|(p, _)| *p == place) {
            Some((_, games)) => *games += 1,
            None => folders.push((place, 1)),
        }
    }
    folders.sort_by_key(|(_, games)| std::cmp::Reverse(*games));
    folders.into_iter().map(|(place, _)| place).collect()
}

/// A game found inside a console's save tree.
#[derive(Debug, Clone, Serialize)]
pub struct EmulatorTitle {
    /// The title's id exactly as the folder names it. It is the only thing two
    /// different installs call the same.
    pub title_id: String,
    pub path: String,
    /// For the ones that say what they are: the game's name, and the slug detection
    /// gives it. The others only have an id, and the user names them.
    pub name: Option<String>,
    pub slug: Option<String>,
}

/// The games inside an emulator's save folder.
///
/// It returns empty when the tree does not have the expected shape, and that is
/// **not an error**: it means the caller should keep offering the root as it is. A
/// layout guess that misses would leave the user with no detection at all, which is
/// worse than the problem this solves.
#[tauri::command]
pub async fn list_emulator_titles(
    emulator_id: String,
    root: String,
) -> Result<Vec<EmulatorTitle>, String> {
    let Some(def) = emulators::find(&emulator_id) else {
        return Ok(Vec::new());
    };
    let Some(layout) = def.title_layout else {
        return Ok(Vec::new());
    };
    let has_slug = layout == emulators::TitleLayout::States;
    let found =
        tokio::task::spawn_blocking(move || emulators::split_per_title(Path::new(&root), layout))
            .await
            .map_err(|e| format!("Couldn't read the emulator's games: {e}"))?;

    Ok(found
        .into_iter()
        .map(|t| {
            let ps5 = anyps5::Game::of_save(&t.path);
            let states = has_slug.then(|| emulators::title_slug(def, &t.title_id));
            EmulatorTitle {
                title_id: t.title_id,
                path: t.path.to_string_lossy().into_owned(),
                name: ps5.as_ref().map(|g| g.title.clone()),
                slug: ps5.map(|g| g.slug).or(states),
            }
        })
        .collect())
}

/// A live snapshot of the game-looking processes, for the picker that saves typing
/// the executable's name. The CPU sample blocks for a moment, so it runs off the
/// async runtime.
#[tauri::command]
pub async fn list_running_processes() -> Result<Vec<RunningProcess>, String> {
    tokio::task::spawn_blocking(hoard_agent::proclist::list_game_like_processes)
        .await
        .map_err(|e| format!("Couldn't sample processes: {e}"))
}
