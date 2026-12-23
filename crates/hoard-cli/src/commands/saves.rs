use anyhow::{anyhow, Result};
use clap::Subcommand;
use serde::Serialize;

use hoard_agent::api::{ApiClient, ApiError, CloudManifestEntry};
use hoard_agent::cloud_account;
use hoard_agent::library;
use hoard_agent::session::{self, CloudEndpoint};
use hoard_agent::state::CliState;

use crate::commands::link;
use crate::output;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum BackupWhen {
    /// Each time the game saves
    Saving,
    /// Once the game closes
    Closing,
    /// As the global setting says
    Default,
}

/// The result of a local mutation, so an agent can confirm what it changed
/// instead of parsing a sentence.
#[derive(Serialize)]
pub struct MutationOut {
    pub save_id: String,
    /// Which mutation ran.
    pub action: &'static str,
    /// What the resident service said when told to reload.
    pub applied: String,
}

/// A save as the server knows it. Shared by `save list` and `save show`: the
/// same row, so an agent parses one shape.
#[derive(Serialize)]
pub struct SaveInfo {
    pub save_id: String,
    pub game_slug: String,
    pub label: String,
    pub latest_version_num: Option<i64>,
    pub snapshot_count: Option<i64>,
    pub total_size_bytes: Option<i64>,
    /// Cloud's manifest carries the newest version's size, not the sum over all
    /// versions that `total_size_bytes` means on self-hosted, so `save list` on
    /// Cloud fills this one instead.
    pub latest_size_bytes: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    /// Cloud only: `synced`, or why the save is not in the sync manifest
    /// (`backup_only`, `archived`). Those two carry no version or size in
    /// `save list`; `save show` fetches them.
    pub state: Option<&'static str>,
}

#[derive(Subcommand)]
pub enum SaveCommand {
    /// Create a new save for a game on the server
    Create {
        /// Game slug (use `hoard games search` to find one)
        #[arg(long)]
        game: String,
        /// Label for this save (e.g. "main", "speedrun"). Defaults to "main",
        /// like `hoard track` and the app
        #[arg(long, default_value = "main")]
        label: String,
    },
    /// List this account's saves on the server (`hoard saves` lists the ones
    /// this machine tracks)
    List {
        /// Filter by game slug
        #[arg(long)]
        game: Option<String>,
    },
    /// Show details for a save
    Show { id: String },
    /// Delete a save (and all its versions)
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Pause automatic tracking for a save (the sync service stops watching it
    /// right away). Local-only; no server needed.
    Pause {
        /// Save id (UUID), see `hoard saves`
        id: String,
    },
    /// Resume automatic tracking for a paused save. Local-only.
    Resume {
        /// Save id (UUID), see `hoard saves`
        id: String,
    },
    /// Pin (or clear) the sync preset for a save. Omit `--preset` to clear back
    /// to the global defaults. Local-only.
    Preset {
        /// Save id (UUID), see `hoard saves`
        id: String,
        /// Preset id (see `hoard save preset --help`); omit to clear the override.
        #[arg(long)]
        preset: Option<String>,
    },
    /// When a save backs up: each time the game saves, once the game closes,
    /// or as the global setting says (`hoard config set backup.when`).
    /// Local-only.
    BackupWhen {
        /// Save id (UUID), see `hoard saves`
        id: String,
        #[arg(value_enum)]
        when: BackupWhen,
    },
    /// Stop watching a save on THIS machine. The cloud copy and its whole
    /// version history stay untouched; this is not `delete`. Re-add it later from
    /// the Library or with `hoard track`. Local-only.
    Untrack {
        /// Save id (UUID), see `hoard saves`
        id: String,
    },
    /// Which file types of the save's folder this machine backs up and syncs
    /// (the History "File types" panel). With no flag it lists them. A ticked
    /// type syncs between the machines that have it ticked. Local-only.
    Files {
        /// Save id (UUID), see `hoard saves`
        id: String,
        /// Tick a type: back it up, and write it where it comes from a machine
        /// that ticked it too (`--include ini`)
        #[arg(long, value_name = "EXT")]
        include: Vec<String>,
        /// Untick a type: leave it out of the backup and never write it
        #[arg(long, value_name = "EXT")]
        exclude: Vec<String>,
        /// Hand a type back to the automatic rules
        #[arg(long, value_name = "EXT")]
        auto: Vec<String>,
        /// Leave one file out, by its path inside the folder
        /// (`--skip replays/long.sav`). A restore never touches it here
        #[arg(long, value_name = "FILE")]
        skip: Vec<String>,
        /// Take a skipped file back in
        #[arg(long, value_name = "FILE")]
        unskip: Vec<String>,
        /// List the files of one type instead of the types
        #[arg(long, value_name = "EXT")]
        of: Option<String>,
        /// Hand every type and file back to the automatic rules
        #[arg(long)]
        reset: bool,
    },
    /// Change the local save folder for a save (moved install, new drive). The
    /// folder is created if missing. Local-only.
    Path {
        /// Save id (UUID), see `hoard saves`
        id: String,
        /// New save folder on this machine
        path: String,
    },
    /// The save's second folders on this machine: the same save written by
    /// another program, like one game played in two emulators. They are kept
    /// equal to the save's own folder by copying locally. With no flag it lists
    /// them. Local-only.
    Folders {
        /// Save id (UUID), see `hoard saves`
        id: String,
        /// Keep this folder equal to the save
        #[arg(long, value_name = "PATH", conflicts_with_all = ["remove", "resolve"])]
        add: Option<String>,
        /// Stop keeping this folder equal. Its files stay where they are
        #[arg(long, value_name = "PATH", conflicts_with = "resolve")]
        remove: Option<String>,
        /// Settle a conflict on this second folder; say which side with --keep
        #[arg(long, value_name = "PATH", requires = "keep")]
        resolve: Option<String>,
        /// Whose content wins: the save's own folder (`main`) or the second
        /// one (`second`). What it replaces is saved with the conflicts
        #[arg(long, value_enum, requires = "resolve")]
        keep: Option<KeepSide>,
    },
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum KeepSide {
    Main,
    Second,
}

pub async fn run(cmd: SaveCommand) -> Result<()> {
    // Local-only commands mutate `state.json` and need no server session (a Cloud
    // user has no self-host token). Handle them before building a client.
    //
    // All four change *what the engine watches*, so since Slice 4c they tell the
    // service (`Request::Reload`) instead of asking the user to restart `hoard
    // sync`, which would no longer restart any engine anyway, because the engine
    // stopped living in this process.
    //
    // They read `state.json`, so the account's context is pinned first: left
    // unset it falls back to the self-hosted URL in `config.toml`, and a Cloud
    // user would be editing a file nobody syncs.
    session::set_context_offline();
    match &cmd {
        SaveCommand::Pause { id } => {
            library::set_paused(id, true)?;
            let applied = link::notify_reload().await;
            println!("paused {id} ({applied})");
            return Ok(());
        }
        SaveCommand::Resume { id } => {
            library::set_paused(id, false)?;
            let applied = link::notify_reload().await;
            println!("resumed {id} ({applied})");
            return Ok(());
        }
        SaveCommand::Preset { id, preset } => {
            library::set_preset(id, preset.clone())?;
            let applied = link::notify_reload().await;
            match preset {
                Some(p) => println!("preset for {id} set to '{p}' ({applied})"),
                None => println!("preset for {id} cleared (standard) ({applied})"),
            }
            return Ok(());
        }
        SaveCommand::BackupWhen { id, when } => {
            let on_close = match when {
                BackupWhen::Saving => Some(false),
                BackupWhen::Closing => Some(true),
                BackupWhen::Default => None,
            };
            library::set_backup_on_close(id, on_close)?;
            let applied = link::notify_reload().await;
            let said = match when {
                BackupWhen::Saving => "backs up each time the game saves",
                BackupWhen::Closing => "backs up once the game closes",
                BackupWhen::Default => "backs up as the global setting says",
            };
            println!("{id} {said} ({applied})");
            return Ok(());
        }
        SaveCommand::Files {
            id,
            include,
            exclude,
            auto,
            skip,
            unskip,
            of,
            reset,
        } => {
            let edit = FilesEdit {
                include,
                exclude,
                auto,
                skip,
                unskip,
                reset: *reset,
            };
            return files(id, &edit, of.as_deref()).await;
        }
        SaveCommand::Path { id, path } => {
            let path = std::path::absolute(path.trim())?;
            let path = path.to_string_lossy();
            library::set_local_path(id, &path)?;
            let applied = link::notify_reload().await;
            println!("path for {id} set to {path} ({applied})");
            return Ok(());
        }
        SaveCommand::Folders {
            id,
            add,
            remove,
            resolve,
            keep,
        } => {
            return folders(
                id,
                add.as_deref(),
                remove.as_deref(),
                resolve.as_deref(),
                *keep,
            )
        }
        SaveCommand::Untrack { id } => {
            // `library::untrack` drops the row whether or not it was there. For
            // a person that is harmless; for a caller that got the id wrong, a
            // silent Ok reads as "stopped tracking" while the real save goes on
            // being watched.
            let (state, _) = CliState::load_default()?;
            if !state.saves.contains_key(id) {
                return Err(output::err(
                    "not_tracked",
                    format!(
                        "no save with id {id} is tracked on this machine — \
                         see `hoard saves --json`"
                    ),
                ));
            }
            library::untrack(id)?;
            let applied = link::notify_reload().await;
            let out = MutationOut {
                save_id: id.clone(),
                action: "untrack",
                applied: applied.to_string(),
            };
            return output::emit(&out, |o| {
                println!(
                    "stopped tracking {} here ({}). The cloud copy is untouched.",
                    o.save_id, o.applied
                );
            });
        }
        _ => {}
    }

    // Cloud has no `/v1/saves`: its saves live under `/v1/cloud/*`, and a
    // self-hosted token in `config.toml` is not the only session there is.
    let active = link::resolve_session().await?;
    let cloud = active.cloud;
    let client = active.client;

    match cmd {
        SaveCommand::Create { game, label } => {
            if cloud.is_some() {
                return Err(output::err(
                    "unsupported",
                    "Hoard One creates a save with its first backup: track the folder \
                     with `hoard track` instead",
                ));
            }
            let s = client.create_save(&game, &label).await?;
            println!("created save {} ({}/{})", s.id, s.game_slug, s.label);
        }
        SaveCommand::List { game } => {
            let rows: Vec<SaveInfo> = if let Some(cloud) = &cloud {
                cloud_saves(&client, cloud)
                    .await?
                    .into_iter()
                    .filter(|s| game.as_deref().is_none_or(|g| s.game_slug == g))
                    .collect()
            } else {
                client
                    .list_saves(game.as_deref())
                    .await?
                    .into_iter()
                    .map(|s| SaveInfo {
                        save_id: s.id.to_string(),
                        game_slug: s.game_slug.to_string(),
                        label: s.label,
                        latest_version_num: s.latest_version_num,
                        snapshot_count: None,
                        total_size_bytes: s.total_size_bytes,
                        latest_size_bytes: None,
                        created_at: None,
                        updated_at: None,
                        state: None,
                    })
                    .collect()
            };
            output::emit(&rows, |rows| {
                if rows.is_empty() {
                    println!("(no saves)");
                    return;
                }
                let with_state = rows.iter().any(|s| s.state.is_some());
                let state_col = |state: &str| {
                    if with_state {
                        format!(" {state}")
                    } else {
                        String::new()
                    }
                };
                println!(
                    "{:<38} {:<24} {:<16} {:>5} {:>10}{}",
                    "ID",
                    "GAME",
                    "LABEL",
                    "VERS",
                    "SIZE",
                    state_col("STATE")
                );
                for s in rows {
                    println!(
                        "{:<38} {:<24} {:<16} {:>5} {:>10}{}",
                        s.save_id,
                        s.game_slug,
                        s.label,
                        s.latest_version_num
                            .map_or_else(|| "—".to_string(), |v| v.to_string()),
                        s.total_size_bytes
                            .or(s.latest_size_bytes)
                            .map_or_else(|| "—".to_string(), fmt_size),
                        state_col(s.state.unwrap_or(""))
                    );
                }
            })?;
        }
        SaveCommand::Show { id } => {
            let info = if let Some(cloud) = &cloud {
                let row = cloud_saves(&client, cloud)
                    .await?
                    .into_iter()
                    .find(|s| s.save_id == id)
                    .ok_or_else(|| {
                        anyhow::Error::new(ApiError::NotFound)
                            .context(format!("no save {id} on Hoard One"))
                    })?;
                let versions = client.cloud_list_versions(&id, false).await?;
                SaveInfo {
                    latest_version_num: row
                        .latest_version_num
                        .or(versions.iter().map(|v| v.version_num).max()),
                    snapshot_count: Some(versions.len() as i64),
                    total_size_bytes: Some(versions.iter().map(|v| v.total_size_bytes).sum()),
                    ..row
                }
            } else {
                let s = client.get_save(&id).await?;
                SaveInfo {
                    save_id: s.id.to_string(),
                    game_slug: s.game_slug.to_string(),
                    label: s.label,
                    latest_version_num: s.latest_version_num,
                    snapshot_count: s.snapshot_count,
                    total_size_bytes: s.total_size_bytes,
                    latest_size_bytes: None,
                    created_at: Some(s.created_at.to_string()),
                    updated_at: Some(s.updated_at.to_string()),
                    state: None,
                }
            };
            output::emit(&info, |s| {
                println!("id:        {}", s.save_id);
                println!("game:      {}", s.game_slug);
                println!("label:     {}", s.label);
                if let Some(state) = s.state {
                    println!("state:     {state}");
                }
                println!("versions:  {}", s.snapshot_count.unwrap_or(0));
                match s.latest_version_num {
                    Some(v) => println!("latest:    v{v}"),
                    None => println!("latest:    —"),
                }
                println!("size:      {}", fmt_size(s.total_size_bytes.unwrap_or(0)));
                println!("created:   {}", s.created_at.as_deref().unwrap_or("—"));
                println!("updated:   {}", s.updated_at.as_deref().unwrap_or("—"));
            })?;
        }
        SaveCommand::Delete { id, yes } => {
            if !yes && !output::interactive() {
                return Err(output::err(
                    "needs_confirmation",
                    format!(
                        "deleting save {id} destroys it and ALL its stored versions, \
                         and there is no terminal to confirm it. Pass --yes if you \
                         mean it. To stop watching the folder while keeping every \
                         version, use `hoard save untrack {id}` instead."
                    ),
                ));
            }
            if !yes {
                use std::io::Write;
                print!("delete save {} and ALL its versions? [y/N] ", id);
                std::io::stdout().flush()?;
                let mut buf = String::new();
                std::io::stdin().read_line(&mut buf)?;
                if !matches!(buf.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    println!("aborted");
                    return Ok(());
                }
            }
            client.delete_save(&id).await?;
            println!("deleted save {}", id);
        }
        // Local-only variants are handled above with an early return.
        SaveCommand::Pause { .. }
        | SaveCommand::Resume { .. }
        | SaveCommand::Preset { .. }
        | SaveCommand::BackupWhen { .. }
        | SaveCommand::Untrack { .. }
        | SaveCommand::Files { .. }
        | SaveCommand::Folders { .. }
        | SaveCommand::Path { .. } => unreachable!("handled before the client is built"),
    }
    Ok(())
}

/// `hoard save folders`. Nothing is told to the service: it reads the store's
/// date on every tick and picks the change up by itself.
fn folders(
    id: &str,
    add: Option<&str>,
    remove: Option<&str>,
    resolve: Option<&str>,
    keep: Option<KeepSide>,
) -> Result<()> {
    use hoard_agent::mirror::{self, Keep, Status};
    use std::path::Path;

    let list = if let Some(path) = add {
        mirror::add(id, Path::new(path.trim()))?
    } else if let Some(path) = remove {
        mirror::remove(id, Path::new(path.trim()))?
    } else if let (Some(path), Some(side)) = (resolve, keep) {
        let side = match side {
            KeepSide::Main => Keep::Primary,
            KeepSide::Second => Keep::Mirror,
        };
        mirror::keep(id, Path::new(path.trim()), side)?
    } else {
        mirror::list()?.remove(id).unwrap_or_default()
    };
    output::emit(&list, |list| {
        if list.is_empty() {
            println!("This save has no second folder.");
        }
        for folder in list {
            let status = match (folder.status, folder.keep) {
                (_, Some(_)) => "copying",
                (Status::Pending, _) => "waiting for the sync service",
                (Status::InSync, _) => "in sync",
                (Status::Conflict, _) => "CONFLICT: both changed, pick one with --resolve --keep",
                (Status::Missing, _) => "folder not found",
            };
            println!("{}  ({status})", folder.path.display());
        }
    })
}

/// What `hoard save files` was asked to change.
struct FilesEdit<'a> {
    include: &'a [String],
    exclude: &'a [String],
    auto: &'a [String],
    skip: &'a [String],
    unskip: &'a [String],
    reset: bool,
}

impl FilesEdit<'_> {
    fn is_empty(&self) -> bool {
        !self.reset
            && [
                self.include,
                self.exclude,
                self.auto,
                self.skip,
                self.unskip,
            ]
            .iter()
            .all(|l| l.is_empty())
    }
}

async fn files(id: &str, edit: &FilesEdit<'_>, of: Option<&str>) -> Result<()> {
    let (state, _) = CliState::load_default()?;
    let Some(save) = state.saves.get(id) else {
        return Err(output::err(
            "not_tracked",
            format!("no save with id {id} is tracked on this machine, see `hoard saves`"),
        ));
    };
    let ext = |e: &String| e.trim().trim_start_matches('.').to_ascii_lowercase();
    let file = |f: &String| f.trim().replace('\\', "/");
    if !edit.is_empty() {
        let mut rules = if edit.reset {
            Default::default()
        } else {
            hoard_agent::filerules::for_folder(&save.local_path)
        };
        for e in edit.include.iter().map(ext) {
            rules.exclude.remove(&e);
            rules.include.insert(e);
        }
        for e in edit.exclude.iter().map(ext) {
            rules.include.remove(&e);
            rules.exclude.insert(e);
        }
        for e in edit.auto.iter().map(ext) {
            rules.include.remove(&e);
            rules.exclude.remove(&e);
        }
        rules.skip.extend(edit.skip.iter().map(file));
        for f in edit.unskip.iter().map(file) {
            rules.skip.retain(|s| s.to_lowercase() != f.to_lowercase());
        }
        library::set_file_rules(id, rules)?;
        let applied = link::notify_reload().await;
        println!("file types for {id} saved ({applied})");
    }

    if let Some(ext) = of {
        let listed = hoard_agent::filerules::files_of_type(&save.local_path, ext)?;
        for f in &listed.files {
            println!(
                "[{}] {:>12}  {}",
                if f.skipped { " " } else { "x" },
                crate::commands::restore::fmt_bytes(f.bytes),
                f.path
            );
        }
        if listed.more > 0 {
            println!("and {} more", listed.more);
        }
        return Ok(());
    }

    let types = hoard_agent::filerules::types(&save.local_path, &save.game_slug)?;
    if types.single_file {
        println!("This save is a single file: it's always copied whole.");
        return Ok(());
    }
    for row in &types.rows {
        let ticked = if types.rules.include.contains(&row.ext) {
            true
        } else if types.rules.exclude.contains(&row.ext) {
            false
        } else {
            row.auto == hoard_agent::filerules::Auto::Save
        };
        let what = match (ticked, row.auto) {
            (true, _) if types.rules.include.contains(&row.ext) => "synced (yours)",
            (true, _) => "synced",
            (false, _) if types.rules.exclude.contains(&row.ext) => "left out (yours)",
            (false, hoard_agent::filerules::Auto::Copy) => "backup copy only",
            (false, _) => "left out",
        };
        let name = if row.ext.is_empty() {
            "(no extension)".to_string()
        } else {
            format!(".{}", row.ext)
        };
        let files = format!(
            "{} {}",
            row.files,
            if row.files == 1 { "file" } else { "files" }
        );
        println!(
            "[{}] {:<14} {:>12} {:>12}  {}",
            if ticked { "x" } else { " " },
            name,
            files,
            crate::commands::restore::fmt_bytes(row.bytes),
            what
        );
    }
    Ok(())
}

fn cloud_row(s: CloudManifestEntry) -> SaveInfo {
    SaveInfo {
        save_id: s.save_id,
        game_slug: s.game_slug,
        label: s.label,
        latest_version_num: Some(s.latest_version_num),
        snapshot_count: None,
        total_size_bytes: None,
        latest_size_bytes: Some(s.latest_size_bytes),
        created_at: None,
        updated_at: (!s.updated_at.is_empty()).then_some(s.updated_at),
        state: Some("synced"),
    }
}

/// Every save on the Cloud account. The sync manifest has the versions and
/// sizes but leaves backup-only and archived saves out on purpose (no other
/// device should pull them), so those come from the storage view, which lists
/// them all.
async fn cloud_saves(client: &ApiClient, cloud: &CloudEndpoint) -> Result<Vec<SaveInfo>> {
    let mut rows: Vec<SaveInfo> = client
        .cloud_sync()
        .await?
        .saves
        .into_iter()
        .map(cloud_row)
        .collect();
    let storage = cloud_account::storage_games_list(&cloud.server_url, &cloud.access, false)
        .await
        .map_err(|e| anyhow!(e.message()))?;
    for g in storage.games {
        if rows.iter().any(|r| r.save_id == g.save_id) {
            continue;
        }
        rows.push(SaveInfo {
            save_id: g.save_id,
            game_slug: g.game_slug,
            label: g.label,
            latest_version_num: None,
            snapshot_count: None,
            total_size_bytes: None,
            latest_size_bytes: None,
            created_at: None,
            updated_at: None,
            state: Some(if g.archived {
                "archived"
            } else {
                "backup_only"
            }),
        });
    }
    Ok(rows)
}

fn fmt_size(b: i64) -> String {
    let b = b as f64;
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if b >= GB {
        format!("{:.2}G", b / GB)
    } else if b >= MB {
        format!("{:.2}M", b / MB)
    } else if b >= KB {
        format!("{:.2}K", b / KB)
    } else {
        format!("{}B", b as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_entry(updated_at: &str) -> CloudManifestEntry {
        CloudManifestEntry {
            save_id: "0b6c1f9e".into(),
            game_slug: "hollow-knight".into(),
            label: "main".into(),
            latest_version_num: 12,
            latest_parent_version: Some(11),
            latest_size_bytes: 4096,
            latest_file_count: 3,
            latest_sha256: String::new(),
            updated_at: updated_at.into(),
        }
    }

    /// Cloud's manifest knows the newest version's size, not the total over all
    /// versions that `total_size_bytes` means on a self-hosted server, so the row
    /// must put it in the field that says so rather than pass it off as a total.
    #[test]
    fn a_cloud_row_is_synced_and_carries_the_latest_size_not_a_total() {
        let row = cloud_row(manifest_entry("2026-11-01T12:00:00Z"));
        assert_eq!(row.state, Some("synced"));
        assert_eq!(row.latest_version_num, Some(12));
        assert_eq!(row.latest_size_bytes, Some(4096));
        assert_eq!(row.total_size_bytes, None);
        assert_eq!(row.snapshot_count, None);
        assert_eq!(row.updated_at.as_deref(), Some("2026-11-01T12:00:00Z"));

        // An older server leaves `updated_at` out and it deserialises as empty:
        // `--json` says null rather than handing out an empty string as a date.
        assert_eq!(cloud_row(manifest_entry("")).updated_at, None);
    }
}
