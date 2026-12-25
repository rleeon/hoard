//! History, restore, manual-override and log-viewer commands.
//!
//! These power the per-save History page (timeline of snapshots, restore,
//! soft-delete, undelete) plus the small "manual control" surface area:
//! pause/resume, edit local path, and read the agent log file from the
//! Settings → Advanced screen.
//!
//! Restore is the only command here that does meaningful Rust work: the
//! others are thin wrappers around the API client. Restore optionally runs
//! a synchronous "backup the current state first" step so the user can roll
//! back if they restored the wrong version.

use std::path::{Path, PathBuf};

use hoard_agent::config::CliConfig;
use hoard_agent::presets;
use hoard_agent::restore::{self, ExportOptions, RestoreOptions};
use hoard_agent::state::CliState;
use hoard_core::ipc::{HoldState, IpcError, Payload, Request};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use time::format_description::well_known::Rfc3339;

use super::agent::apply_reseat;
use super::auth::pretty_error;
use super::library::current_client;
use crate::state::AppState;

/// Wire shape for one snapshot in the History timeline.
#[derive(Debug, Clone, Serialize)]
pub struct SnapshotWire {
    pub version_num: i64,
    pub file_count: i64,
    pub total_size_bytes: i64,
    /// Secured: no automatic cleanup deletes it.
    pub is_pinned: bool,
    /// Its place at the top of the history, from 1.
    pub pin_order: Option<i64>,
    pub name: Option<String>,
    pub keeper: bool,
    /// Which machine this version came from. `None` for anything uploaded before it
    /// started being recorded: the label stays as it was rather than inventing a
    /// machine.
    pub device_name: Option<String>,
    pub created_at: String,
    pub deleted_at: Option<String>,
    /// What this version says: which save it is about, what changed since the
    /// previous one, how many saves the folder holds. The server derives it from the
    /// manifest, so it is `None` for everything uploaded before it existed and for
    /// versions with no per-file manifest.
    pub insight: Option<hoard_core::kernel::insight::VersionInsight>,
}

/// Wire shape for the per-snapshot detail view.
#[derive(Debug, Clone, Serialize)]
pub struct SnapshotDetailWire {
    #[serde(flatten)]
    pub snapshot: SnapshotWire,
    pub files: Vec<SnapshotFileWire>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotFileWire {
    pub relative_path: String,
    pub size_bytes: i64,
    pub sha256: String,
}

fn fmt_time(t: time::OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_else(|_| t.to_string())
}

fn snapshot_to_wire(s: hoard_agent::api::Snapshot) -> SnapshotWire {
    SnapshotWire {
        version_num: s.version_num,
        file_count: s.file_count,
        total_size_bytes: s.total_size_bytes,
        is_pinned: s.is_pinned,
        pin_order: s.pin_order,
        name: s.name,
        keeper: s.keeper,
        device_name: s.device_name,
        created_at: fmt_time(s.created_at),
        deleted_at: s.deleted_at.map(fmt_time),
        insight: s.insight,
    }
}

/// List snapshots for a save. `include_deleted` brings rows in the trash too
/// (recoverable until the server's retention window passes).
#[tauri::command]
pub async fn list_save_snapshots(
    app: AppHandle,
    save_id: String,
    include_deleted: bool,
    state: State<'_, AppState>,
) -> Result<Vec<SnapshotWire>, String> {
    let client = current_client(&app, &state).await?;
    let snaps = client
        .list_snapshots(&save_id, include_deleted)
        .await
        .map_err(pretty_error)?;
    Ok(snaps.into_iter().map(snapshot_to_wire).collect())
}

/// Every save's version count in one request. `None` from a server that
/// can't, and the Panel asks save by save.
#[tauri::command]
pub async fn list_version_counts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<std::collections::HashMap<String, i64>>, String> {
    let client = current_client(&app, &state).await?;
    client.version_counts().await.map_err(pretty_error)
}

/// What restoring this version will do to the folder, before it is confirmed. It
/// downloads no blobs: it crosses the version's manifest with what is at the
/// destination. See [`hoard_agent::preview`].
///
/// The restore gate for `save_id`: the manifest's shield plus the user's "yes" to
/// writing their config.
///
/// The preview and the restore compute it the same way, so the dialog does not
/// promise one thing and the button do another.
async fn restore_gate(
    state: &AppState,
    save_id: &str,
    dest: &Path,
    allow_config: bool,
) -> (
    hoard_core::kernel::fileclass::RestoreGate,
    Option<hoard_agent::backup::SourceFilter>,
) {
    let slug = CliState::load_default()
        .ok()
        .and_then(|(st, _)| st.saves.get(save_id).map(|s| s.game_slug.clone()));
    restore_filters(state, slug.as_deref(), dest, allow_config).await
}

/// The gate for a restore of `slug`, and the narrowing for when the folder turns
/// out to be the game's install (`RestoreOptions::narrow`). With no game known
/// there is nothing to narrow by.
async fn restore_filters(
    state: &AppState,
    slug: Option<&str>,
    dest: &Path,
    allow_config: bool,
) -> (
    hoard_core::kernel::fileclass::RestoreGate,
    Option<hoard_agent::backup::SourceFilter>,
) {
    let Some(slug) = slug else {
        return (
            hoard_core::kernel::fileclass::RestoreGate {
                allow_device_local: allow_config,
                rules: hoard_agent::filerules::for_folder(dest),
                ..Default::default()
            },
            None,
        );
    };
    let facts = super::catalog::game_facts(state, slug).await;
    let narrow = hoard_agent::backup::SourceFilter {
        shields: facts.shields.clone(),
        install_saves: facts.install_saves,
        narrow_non_saves: true,
        // The same rule the upload follows, or a restore into a folder in learn
        // mode counts the whole game as local changes.
        learn: true,
    };
    (
        hoard_core::kernel::fileclass::RestoreGate {
            shields: facts.shields,
            allow_device_local: allow_config,
            config_may_be_save: hoard_agent::savefilter::catalog_tags_config_as_save(slug, dest),
            named_files: hoard_agent::savefilter::catalog_named_files(slug),
            rules: hoard_agent::filerules::for_folder(dest),
            ..Default::default()
        },
        Some(narrow),
    )
}

#[tauri::command]
pub async fn preview_restore(
    app: AppHandle,
    save_id: String,
    version: i64,
    destination_override: Option<String>,
    allow_config: bool,
    state: State<'_, AppState>,
) -> Result<hoard_agent::preview::RestorePreview, String> {
    let client = current_client(&app, &state).await?;
    let dest: PathBuf = match destination_override.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => PathBuf::from(raw),
        _ => {
            let (cli_state, _) = CliState::load_default().map_err(|e| e.to_string())?;
            cli_state
                .saves
                .get(&save_id)
                .map(|s| s.local_path.clone())
                // The same code `restore_snapshot` uses: with no local folder the UI
                // opens the picker. It is propagated the same way here so the preview
                // does not invent a destination the restore would not use.
                .ok_or_else(|| "NEEDS_DESTINATION".to_string())?
        }
    };
    let (gate, narrow) = restore_gate(&state, &save_id, &dest, allow_config).await;
    hoard_agent::preview::restore_preview(&client, &save_id, version, &dest, &gate, narrow.as_ref())
        .await
        .map_err(pretty_error)
}

/// Detail view: snapshot metadata + per-file list, used by the expandable
/// row on the History page.
#[tauri::command]
pub async fn save_snapshot_detail(
    app: AppHandle,
    save_id: String,
    version: i64,
    state: State<'_, AppState>,
) -> Result<SnapshotDetailWire, String> {
    let client = current_client(&app, &state).await?;
    // Cloud stores a whole-archive blob with no per-file index. We still want
    // History to show what's inside, so we fetch the version's metadata from
    // the history endpoint and stream the blob to read its tar headers (paths +
    // sizes) without extracting. The listing is best-effort: if the download
    // fails we fall back to the metadata with an empty file list rather than
    // erroring the whole detail view.
    if client.is_cloud().await {
        let snap = client
            .cloud_list_versions(&save_id, true)
            .await
            .map_err(pretty_error)?
            .into_iter()
            .find(|s| s.version_num == version)
            .ok_or_else(|| "snapshot not found".to_string())?;
        let files = match restore::list_cloud_version_files(&client, &save_id, version).await {
            Ok(f) => f
                .into_iter()
                .map(|f| SnapshotFileWire {
                    relative_path: f.relative_path,
                    size_bytes: f.size_bytes,
                    // `None` means a legacy version with no per-file digest; the
                    // UI's wire represented it with an empty string and still does.
                    sha256: f.sha256.map(|s| s.into_inner()).unwrap_or_default(),
                })
                .collect(),
            Err(e) => {
                tracing::warn!(error = %e, save_id = %save_id, version, "cloud snapshot detail: file listing failed");
                Vec::new()
            }
        };
        return Ok(SnapshotDetailWire {
            snapshot: snapshot_to_wire(snap),
            files,
        });
    }
    let detail = client
        .snapshot_detail(&save_id, version)
        .await
        .map_err(pretty_error)?;
    Ok(SnapshotDetailWire {
        snapshot: snapshot_to_wire(detail.snapshot),
        files: detail
            .files
            .into_iter()
            .map(|f| SnapshotFileWire {
                relative_path: f.relative_path,
                size_bytes: f.size_bytes,
                sha256: f.sha256.map(|s| s.into_inner()).unwrap_or_default(),
            })
            .collect(),
    })
}

/// Move a snapshot to the server-side trash. Recoverable for the configured
/// retention window. The snapshot disappears from the active list but
/// `include_deleted=true` queries can still see it.
#[tauri::command]
pub async fn delete_snapshot(
    app: AppHandle,
    save_id: String,
    version: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let client = current_client(&app, &state).await?;
    client
        .snapshot_delete(&save_id, version)
        .await
        .map_err(pretty_error)
}

/// Does this server keep the user's marks on versions? Without it the controls
/// stay hidden.
#[tauri::command]
pub async fn has_version_marks(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let client = current_client(&app, &state).await?;
    Ok(client.has_version_marks().await)
}

/// Secure a version, move it at the top of the history or name it. What comes
/// as `None` stays as it is.
#[tauri::command]
pub async fn set_version_marks(
    app: AppHandle,
    save_id: String,
    version: i64,
    marks: hoard_agent::api::VersionMarks,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let client = current_client(&app, &state).await?;
    client
        .set_version_marks(&save_id, version, &marks)
        .await
        .map_err(pretty_error)
}

/// Current per-user "max versions per save" cap. `None` = unlimited.
///
/// `manual` picks the cap: the one for copies the user asked for (and the safety
/// one before a restore), or the one for the automatic ones. They are counted apart
/// so a burst of autosaves cannot push the deliberate one out of the history.
#[tauri::command]
pub async fn get_max_versions(
    app: AppHandle,
    manual: bool,
    state: State<'_, AppState>,
) -> Result<Option<i64>, String> {
    let client = current_client(&app, &state).await?;
    client.get_max_versions(manual).await.map_err(pretty_error)
}

/// Dry-run: how many stored versions a cap of `max_versions` would delete
/// right now. The panel shows this in a confirmation dialog before applying
/// a cap that would actually prune something.
#[tauri::command]
pub async fn preview_max_versions(
    app: AppHandle,
    max_versions: i64,
    manual: bool,
    state: State<'_, AppState>,
) -> Result<i64, String> {
    let client = current_client(&app, &state).await?;
    client
        .preview_max_versions(max_versions, manual)
        .await
        .map_err(pretty_error)
}

/// Set (`Some(n)`) or clear (`None`) the per-user cap on stored versions per
/// save. The server prunes immediately, so History and the quota bar reflect
/// the change on their next refresh.
#[tauri::command]
pub async fn set_max_versions(
    app: AppHandle,
    max_versions: Option<i64>,
    manual: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let client = current_client(&app, &state).await?;
    client
        .set_max_versions(max_versions, manual)
        .await
        .map_err(pretty_error)
}

/// One save's own cap on automatic versions. `None` when the server has no
/// caps per save (self-hosted, or an older Hoard One): the control stays hidden.
#[tauri::command]
pub async fn get_save_version_cap(
    app: AppHandle,
    save_id: String,
    state: State<'_, AppState>,
) -> Result<Option<hoard_agent::api::SaveVersionCap>, String> {
    let client = current_client(&app, &state).await?;
    client
        .save_version_cap(&save_id)
        .await
        .map_err(pretty_error)
}

/// Set (`Some(n)`) or lift (`None`) one save's cap. With `dry_run` nothing is
/// written and `pruned` is what the confirmation shows.
#[tauri::command]
pub async fn set_save_version_cap(
    app: AppHandle,
    save_id: String,
    max_versions: Option<i64>,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<hoard_agent::api::SaveVersionCap, String> {
    let client = current_client(&app, &state).await?;
    client
        .set_save_version_cap(&save_id, max_versions, dry_run)
        .await
        .map_err(pretty_error)
}

/// Pull a snapshot back out of the trash. Inverse of `delete_snapshot`.
#[tauri::command]
pub async fn undelete_snapshot(
    app: AppHandle,
    save_id: String,
    version: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let client = current_client(&app, &state).await?;
    client
        .snapshot_restore(&save_id, version)
        .await
        .map_err(pretty_error)
}

/// Phase the restore flow currently sits in. Lets the UI swap progress
/// labels ("Backing up current state" vs "Downloading version 7…") without
/// the frontend having to track which call it issued first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RestorePhase {
    PreBackup,
    Downloading,
    Done,
}

/// Progress payload emitted on `restore://progress`. `total` is 0 when the
/// server didn't send Content-Length, and the UI should fall back to a
/// "still working" spinner in that case.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreProgress {
    pub save_id: String,
    pub version: i64,
    pub phase: RestorePhase,
    pub downloaded: u64,
    pub total: u64,
}

/// Summary returned when restore finishes successfully.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreOutcome {
    pub files_extracted: usize,
    pub bytes_extracted: u64,
    pub destination: String,
    pub safety_version: Option<i64>,
}

/// Restore an old snapshot into the local save folder.
///
/// If `backup_first` is true, we synchronously upload the current state as a
/// fresh snapshot *before* overwriting anything: that's the user's escape
/// hatch if they restored the wrong version. The returned `safety_version`
/// is what they'd restore to undo this.
///
/// `destination_override` lets the caller restore into a folder we don't yet
/// have in `CliState` (e.g. the user pulled this save from another machine
/// and never tracked it locally). When provided, the path is created if
/// missing and persisted to `CliState` so subsequent restores can skip the
/// dialog.
#[tauri::command]
pub async fn restore_snapshot(
    app: AppHandle,
    save_id: String,
    version: i64,
    backup_first: bool,
    destination_override: Option<String>,
    // The dialog's switch, off by default: overwrite the config of the machine that
    // uploaded the snapshot.
    allow_config: bool,
    state: State<'_, AppState>,
) -> Result<RestoreOutcome, String> {
    let client = current_client(&app, &state).await?;

    // Resolve the destination. Priority: explicit override > CliState lookup.
    // If neither yields a path we surface a structured error the frontend
    // catches and turns into a folder-picker dialog.
    //
    // A picked folder becomes the save's folder on this machine, through the same
    // door as linking the save from the Library. It is checked here, before anything
    // lands in it, and recorded only once the files are in. It used to be written
    // up front, by hand, with the shape check alone.
    let (cli_state, _) = CliState::load_default().map_err(|e| e.to_string())?;
    let mut home = None;
    let local_path: PathBuf = if let Some(raw) = destination_override.as_deref() {
        let p = PathBuf::from(raw.trim());
        if p.as_os_str().is_empty() {
            return Err("Destination path can't be empty.".to_string());
        }
        // Tracking accepts a single-file save; a snapshot extracts into a folder.
        if p.exists() && !p.is_dir() {
            return Err(format!("{} isn't a folder.", p.display()));
        }
        let plan = hoard_agent::library::plan_home_for_restore(&client, &save_id, &p)
            .await
            .map_err(pretty_error)?;
        let place = plan.local_path().to_path_buf();
        home = Some(plan);
        place
    } else {
        cli_state
            .saves
            .get(&save_id)
            .map(|s| s.local_path.clone())
            .ok_or_else(|| "NEEDS_DESTINATION".to_string())?
    };

    // Slug/label for the cloud upload init (ignored by self-hosted). A save new to
    // this machine has no row yet, so they come from the plan.
    let (game_slug, label) = match &home {
        Some(home) => (home.game_slug.clone(), home.label.clone()),
        None => cli_state
            .saves
            .get(&save_id)
            .map(|s| (s.game_slug.clone(), s.label.clone()))
            .unwrap_or_default(),
    };

    // The service watches this folder and backs it up five seconds after it goes
    // quiet. Mid-restore that would publish a half-written folder as a version,
    // and every other device would pull it with a sha that checks out. Held from
    // here to the end, the safety copy included, and let go when `_hold` drops,
    // on any way out.
    let mut hold = SaveHold::take(&app, &state, &save_id).await;

    // 1) Optional pre-restore backup. Done synchronously so the user can be
    //    sure the safety net exists before we start overwriting files.
    let mut safety_version = None;
    if backup_first && hoard_agent::filegroup::exists(&local_path) {
        // Walk the directory; if it's empty, skip the pre-backup, since there's
        // nothing to preserve and `upload_directory` would fail with a
        // "no files found" error which would confuse the user.
        let folder = hoard_agent::filegroup::folder_of(&local_path);
        let any_files = std::fs::read_dir(&folder)
            .map(|mut it| it.any(|e| e.is_ok()))
            .unwrap_or(false);
        if any_files {
            emit_phase(&app, &save_id, version, RestorePhase::PreBackup, 0, 0);
            let progress = |uploaded, total| {
                emit_phase(
                    &app,
                    &save_id,
                    version,
                    RestorePhase::PreBackup,
                    uploaded,
                    total,
                )
            };
            safety_version = Some(
                restore::upload_safety_copy(
                    &client,
                    &save_id,
                    &game_slug,
                    &label,
                    &local_path,
                    progress,
                )
                .await
                .map_err(pretty_error)?,
            );
        }
    }

    // The shields go by game, and `restore_gate` reads the game from the row,
    // which a save new to this machine does not have yet.
    let (gate, narrow) = match &home {
        Some(home) => {
            restore_filters(&state, Some(&home.game_slug), &local_path, allow_config).await
        }
        None => restore_gate(&state, &save_id, &local_path, allow_config).await,
    };

    // 2) Download + verify + extract. We pass `force = true` because the
    //    user has explicitly confirmed they want to overwrite; refusing on
    //    "destination not empty" here would defeat the whole point.
    let app_for_dl = app.clone();
    let save_id_for_dl = save_id.clone();
    emit_phase(&app, &save_id, version, RestorePhase::Downloading, 0, 0);
    // The service may still be finishing an upload or an automatic restore of
    // this save that started before the hold; the files go in once it has.
    let before_place = async {
        if let Some(hold) = hold.as_mut() {
            hold.until_held().await;
        }
    };
    let outcome = restore::download_snapshot_gated(
        &client,
        &save_id,
        version,
        &local_path,
        RestoreOptions {
            skip_verify: false,
            force: true,
            // Dedup against the save folder itself: anything already there with
            // the right bytes is copied into the staging folder instead of
            // re-downloaded.
            reuse_from: Some(local_path.clone()),
            gate,
            backup_root: None,
            staging_root: None,
            narrow: narrow.clone(),
        },
        move |downloaded, total| {
            let _ = app_for_dl.emit(
                "restore://progress",
                RestoreProgress {
                    save_id: save_id_for_dl.clone(),
                    version,
                    phase: RestorePhase::Downloading,
                    downloaded,
                    total,
                },
            );
        },
        before_place,
    )
    .await
    .map_err(pretty_error)?;

    emit_phase(&app, &save_id, version, RestorePhase::Done, 0, 0);

    // Only now, with the files in, is the picked folder recorded. Then the service
    // is told: it rereads the watched set only when told, so without this the save
    // showed as linked and synced nothing until the service next restarted.
    if let Some(home) = home {
        let reseat = home
            .commit(&client, version, narrow.as_ref())
            .await
            .map_err(|e| {
                format!(
                    "Restored to {}, but couldn't keep it as this save's folder: {}",
                    local_path.display(),
                    pretty_error(e)
                )
            })?;
        apply_reseat(&state, reseat).await;
    }

    // Let go with the newest version the server holds, the safety copy above
    // included: the restored folder goes up as the next one on top of it. Let
    // go without one, the service would read the folder as a local change
    // behind a head that moved, and the pull of that head would merge the
    // restore away.
    if let Some(hold) = hold {
        let head = restore::resolve_version(&client, &save_id, None)
            .await
            .ok()
            .or(safety_version);
        hold.release(head).await;

        // "Everything by hand" uploads nothing on its own, the restored folder
        // included. Once the safety copy is the head, leaving it there means the
        // other devices pull the very state the user just replaced, and the
        // restore never leaves this machine. So it goes up as if "Back up now"
        // had been pressed: through the service, on top of the head it was just
        // handed, so the service's fingerprint moves with it. Only from here,
        // after a release that named a head (a safety copy always gives one):
        // without it the upload would leave on the old base, and the 409 merge
        // that follows can undo the restore.
        let manual_only =
            hoard_agent::prefs::Prefs::load_default().is_ok_and(|(prefs, _)| prefs.manual_only);
        if manual_only && safety_version.is_some() {
            if let Err(err) = state
                .daemon
                .request(Request::BackupNow {
                    save_id: save_id.clone(),
                })
                .await
            {
                tracing::warn!(
                    save_id = %save_id,
                    error = %format!("{err:#}"),
                    "restore: couldn't ask the service to upload the restored folder"
                );
            }
        }
    }

    Ok(RestoreOutcome {
        files_extracted: outcome.files_extracted,
        bytes_extracted: outcome.bytes_extracted,
        destination: outcome.destination.to_string_lossy().into_owned(),
        safety_version,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportOutcome {
    pub files_extracted: usize,
    pub bytes_extracted: u64,
    pub destination: String,
}

/// Download a version into a folder of its own under `parent`, the system's
/// downloads folder when `None`. The save is not touched, so there is no hold
/// and no safety copy. See [`restore::export_snapshot`].
#[tauri::command]
pub async fn export_snapshot(
    app: AppHandle,
    save_id: String,
    version: i64,
    name: String,
    parent: Option<String>,
    state: State<'_, AppState>,
) -> Result<ExportOutcome, String> {
    let client = current_client(&app, &state).await?;
    let parent = match parent.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => restore::default_export_parent()
            .ok_or_else(|| "Couldn't find a downloads folder; choose one instead.".to_string())?,
    };
    let reuse_from = CliState::load_default()
        .ok()
        .and_then(|(st, _)| st.saves.get(&save_id).map(|s| s.local_path.clone()));

    let app_for_dl = app.clone();
    let save_id_for_dl = save_id.clone();
    let outcome = restore::export_snapshot(
        &client,
        &save_id,
        version,
        &parent,
        &name,
        ExportOptions {
            reuse_from,
            staging_root: None,
        },
        move |downloaded, total| {
            let _ = app_for_dl.emit(
                "export://progress",
                RestoreProgress {
                    save_id: save_id_for_dl.clone(),
                    version,
                    phase: RestorePhase::Downloading,
                    downloaded,
                    total,
                },
            );
        },
    )
    .await
    .map_err(pretty_error)?;

    Ok(ExportOutcome {
        files_extracted: outcome.files_extracted,
        bytes_extracted: outcome.bytes_extracted,
        destination: outcome.destination.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn default_export_folder() -> Option<String> {
    restore::default_export_parent().map(|p| p.to_string_lossy().into_owned())
}

/// How long one hold on a save lasts in the service, and how often it is
/// renewed. See `hoard_core::ipc::Request::HoldSave`.
const HOLD_SECS: u32 = 120;
const HOLD_RENEW: std::time::Duration = std::time::Duration::from_secs(30);
/// How often to ask again while the service is still finishing its own op on
/// the save, and how long to wait for that before restoring anyway (one mixed
/// version in the history, with the restored folder going up on top of it,
/// beats waiting for ever).
const HOLD_POLL: std::time::Duration = std::time::Duration::from_secs(1);
const HOLD_WAIT_CAP: std::time::Duration = std::time::Duration::from_secs(600);

/// A restore's hold on its save: the service backs nothing up and pulls nothing
/// for it until the hold is released, or until the renewals stop and the lease
/// runs out.
struct SaveHold {
    app: AppHandle,
    /// Emptied once the release has been sent, so `Drop` does not send another.
    save_id: String,
    /// The service's last answer; `None` while it has given none.
    state: tokio::sync::watch::Receiver<Option<HoldState>>,
    renew: tauri::async_runtime::JoinHandle<()>,
}

impl SaveHold {
    /// `None` when the service is too old to hold a save. The restore goes
    /// ahead either way, as it always did. An engine that is down, or a save
    /// the service does not know yet, is renewed all the same: either may come
    /// up mid-restore.
    async fn take(app: &AppHandle, state: &AppState, save_id: &str) -> Option<Self> {
        let request = Request::HoldSave {
            save_id: save_id.to_string(),
            secs: HOLD_SECS,
            adopt_head: None,
        };
        let first = match state.daemon.request(request.clone()).await {
            Ok(Payload::Hold { state }) => {
                if state == HoldState::NotWatched {
                    tracing::warn!(
                        save_id,
                        "restore: the service isn't syncing this save yet, so it can't hold it"
                    );
                }
                Some(state)
            }
            Ok(_) => Some(HoldState::Held),
            Err(err) => {
                if matches!(
                    err.downcast_ref::<IpcError>(),
                    Some(IpcError::Unsupported { .. })
                ) {
                    tracing::warn!(
                        save_id,
                        "restore: the service is too old to hold the save; restoring anyway"
                    );
                    return None;
                }
                tracing::warn!(
                    save_id,
                    error = %format!("{err:#}"),
                    "restore: the service couldn't hold the save yet; restoring, and asking again"
                );
                None
            }
        };
        let (tx, rx) = tokio::sync::watch::channel(first);
        let renewer = app.clone();
        let renew = tauri::async_runtime::spawn(async move {
            loop {
                let busy = *tx.borrow() == Some(HoldState::Busy);
                tokio::time::sleep(if busy { HOLD_POLL } else { HOLD_RENEW }).await;
                let state = renewer.state::<AppState>();
                // `request` opens a fresh connection when the old one died,
                // which is what a service restarting under an update looks like.
                match state.daemon.request(request.clone()).await {
                    Ok(Payload::Hold { state }) => {
                        let _ = tx.send(Some(state));
                    }
                    Ok(_) => {
                        let _ = tx.send(Some(HoldState::Held));
                    }
                    Err(err) => {
                        tracing::warn!(error = %format!("{err:#}"), "restore: couldn't renew the hold");
                    }
                }
            }
        });
        Some(Self {
            app: app.clone(),
            save_id: save_id.to_string(),
            state: rx,
            renew,
        })
    }

    /// Returns once the service has nothing of its own touching the folder: at
    /// once unless it answered [`HoldState::Busy`], and never later than
    /// [`HOLD_WAIT_CAP`].
    async fn until_held(&mut self) {
        if *self.state.borrow() != Some(HoldState::Busy) {
            return;
        }
        tracing::info!(save_id = %self.save_id, "restore: waiting for the service to finish syncing the save");
        let settled = self.state.wait_for(|s| *s != Some(HoldState::Busy));
        if tokio::time::timeout(HOLD_WAIT_CAP, settled).await.is_err() {
            tracing::warn!(save_id = %self.save_id, "restore: the service is still syncing the save; restoring anyway");
        }
    }

    /// Let go after a restore that went through, handing over the newest
    /// version the server holds (see `Request::HoldSave::adopt_head`).
    async fn release(mut self, adopt_head: Option<i64>) {
        self.renew.abort();
        let save_id = std::mem::take(&mut self.save_id);
        let state = self.app.state::<AppState>();
        state
            .daemon
            .tell(
                "release the save after restoring",
                Request::HoldSave {
                    save_id,
                    secs: 0,
                    adopt_head,
                },
            )
            .await;
    }
}

impl Drop for SaveHold {
    /// An error or a panic on the way: the renewals stop and the service is
    /// told to judge the folder now. The app outlives the command, so the
    /// release still gets sent.
    fn drop(&mut self) {
        self.renew.abort();
        if self.save_id.is_empty() {
            return;
        }
        let app = self.app.clone();
        let save_id = std::mem::take(&mut self.save_id);
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            state
                .daemon
                .tell(
                    "release the save after restoring",
                    Request::HoldSave {
                        save_id,
                        secs: 0,
                        adopt_head: None,
                    },
                )
                .await;
        });
    }
}

fn emit_phase(
    app: &AppHandle,
    save_id: &str,
    version: i64,
    phase: RestorePhase,
    downloaded: u64,
    total: u64,
) {
    let _ = app.emit(
        "restore://progress",
        RestoreProgress {
            save_id: save_id.to_string(),
            version,
            phase,
            downloaded,
            total,
        },
    );
}

/// Pause or resume tracking for a save. Paused saves stay in the list but
/// the agent won't watch them, which is useful when the user is reorganising files
/// or modding and doesn't want chatty backups while they work.
#[tauri::command]
pub async fn set_save_paused(
    save_id: String,
    paused: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reseat = hoard_agent::library::set_paused(&save_id, paused).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// The list of selectable sync-preset ids, in display order. The UI renders a
/// localized label + description for each (`presets.<id>.label` etc.).
#[tauri::command]
pub fn list_save_presets() -> Vec<String> {
    presets::ALL_PRESETS.iter().map(|s| s.to_string()).collect()
}

/// Pin (or clear) the sync preset for a save. Passing `null`/`"standard"`
/// clears the override back to the global defaults. Persists to `state.json`
/// and reseats the watched set so the new policy (interval, debounce, restore
/// behaviour) takes effect within a tick without an app restart.
#[tauri::command]
pub async fn set_save_preset(
    save_id: String,
    preset: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reseat = hoard_agent::library::set_preset(&save_id, preset).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// When this save backs up: once its game closes, each time the game saves, or
/// (`null`) as the global setting says.
#[tauri::command]
pub async fn set_save_backup_on_close(
    save_id: String,
    on_close: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reseat =
        hoard_agent::library::set_backup_on_close(&save_id, on_close).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// Decide, for this game, whether a restore writes its config (`.ini`, `.cfg`,
/// settings: whatever `fileclass` calls `DeviceLocal`) or skips it. `null` goes
/// back to undecided: not written, and the restore dialog keeps asking.
///
/// Per game because the answer is: in some the config and the save are the same
/// file and it has to be written, in others it carries this monitor's
/// resolution and writing it boots the game to a black screen.
#[tauri::command]
pub async fn set_save_allow_config(
    save_id: String,
    allow: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reseat =
        hoard_agent::library::set_allow_device_local(&save_id, allow).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// Update the local-disk path for a tracked save. Used when the user moves
/// the game folder (re-installed on a different drive, switched from Steam
/// to GOG, etc.). The folder is created if missing, which is the friendly
/// behaviour for "I haven't installed the game yet but I want my saves
/// restored here". The agent gets detached + reattached so the FS watcher
/// rebinds to the new location.
#[tauri::command]
pub async fn set_save_local_path(
    save_id: String,
    new_path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reseat =
        hoard_agent::library::set_local_path(&save_id, &new_path).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// What a folder holding the whole game uploads, for History
/// (`hoard_agent::learned`). `None` when the backup takes the folder whole. It
/// walks the folder, so it runs off the async runtime.
#[tauri::command]
pub async fn learned_status(
    local_path: String,
    game_slug: String,
) -> Result<Option<hoard_agent::learned::Status>, String> {
    tokio::task::spawn_blocking(move || {
        hoard_agent::learned::status(std::path::Path::new(&local_path), &game_slug)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The "File types" panel's list for one folder (`hoard_agent::filerules`). It
/// walks the folder, so it runs off the async runtime.
#[tauri::command]
pub async fn save_file_types(
    local_path: String,
    game_slug: String,
) -> Result<hoard_agent::filerules::FileTypes, String> {
    tokio::task::spawn_blocking(move || {
        hoard_agent::filerules::types(std::path::Path::new(&local_path), &game_slug)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Just the folder's rule, without walking it: the History button marks a
/// folder that has one.
#[tauri::command]
pub fn save_file_rules(local_path: String) -> hoard_core::kernel::fileclass::FileRules {
    hoard_agent::filerules::for_folder(std::path::Path::new(&local_path))
}

/// The files of one type in a tracked folder, for leaving one out on its own.
#[tauri::command]
pub async fn save_files_of_type(
    local_path: String,
    ext: String,
) -> Result<hoard_agent::filerules::TypeFiles, String> {
    tokio::task::spawn_blocking(move || {
        hoard_agent::filerules::files_of_type(std::path::Path::new(&local_path), &ext)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Saves what the panel ticked for this folder on this machine.
#[tauri::command]
pub async fn set_save_file_rules(
    save_id: String,
    include: Vec<String>,
    exclude: Vec<String>,
    skip: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let rules = hoard_core::kernel::fileclass::FileRules {
        include: include.into_iter().collect(),
        exclude: exclude.into_iter().collect(),
        skip: skip.into_iter().collect(),
    };
    let reseat =
        hoard_agent::library::set_file_rules(&save_id, rules).map_err(|e| e.to_string())?;
    apply_reseat(&state, reseat).await;
    Ok(())
}

/// The user keeps or takes out one file of such a folder. The service reloads
/// the save so the next backup follows at once.
#[tauri::command]
pub async fn learned_choose(
    local_path: String,
    file: String,
    keep: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    hoard_agent::learned::choose(std::path::Path::new(&local_path), &file, keep)
        .map_err(|e| e.to_string())?;
    state.daemon.notify_reload().await;
    Ok(())
}

/// One log line as exposed to the Logs viewer. Splitting timestamp out lets
/// the UI render a faded prefix without having to re-parse the line.
#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub timestamp: String,
    pub level: String,
    pub message: String,
    /// Which of the two logs it came from: `"app"` (this window) or
    /// `"service"` (`hoardd`). Since ADR 0021 the sync work happens in the
    /// service, so a report built from the window alone is blind to half of it.
    pub source: &'static str,
}

/// How much of each file is read for that tail: several times the longest one, and
/// not the whole file, which for the service's was 96 MB of the window's memory.
const MAX_TAIL_BYTES: u64 = 4 * 1024 * 1024;

/// Read the tail of the most recent rolling log files, the window's and the
/// service's, merged in time order. `max_lines` is capped server-side so a
/// malicious frontend can't ask us to slurp 200 MB.
///
/// Both are needed: the window writes `agent.log`, the service writes
/// `hoardd.log`, and everything that talks to the cloud (token refresh, uploads,
/// restores) lives in the service. Reading only the first is why a bug report
/// gathered with the copy button could not show a failed token refresh.
#[tauri::command]
pub async fn tail_logs(max_lines: Option<usize>) -> Result<Vec<LogLine>, String> {
    let cap = max_lines.unwrap_or(500).min(5000);
    let dir = CliConfig::logs_dir().map_err(|e| e.to_string())?;
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut merged: Vec<LogLine> = Vec::new();
    for (prefix, source) in [("agent.log", "app"), ("hoardd.log", "service")] {
        let Some(path) = newest_log(&dir, prefix)? else {
            continue;
        };
        let text = hoard_agent::feedback::tail(&path, MAX_TAIL_BYTES)
            .await
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        let lines: Vec<&str> = text.lines().collect();
        // Trim per file before merging: two files at the cap is twice the work
        // and the tail is all anyone reads anyway.
        let start = lines.len().saturating_sub(cap);
        merged.extend(lines[start..].iter().map(|raw| parse_log_line(raw, source)));
    }

    // Both files open with an RFC3339 timestamp, so sorting the strings sorts
    // the lines. A line we failed to parse keeps an empty timestamp and sinks to
    // the top, which is where an unreadable line is least in the way.
    merged.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    let start = merged.len().saturating_sub(cap);
    Ok(merged.split_off(start))
}

/// The freshest file of a rolling set. `tracing-appender::rolling::daily` names
/// them `<prefix>.YYYY-MM-DD`, so the last one by name is the newest.
fn newest_log(dir: &std::path::Path, prefix: &str) -> Result<Option<std::path::PathBuf>, String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    entries.sort();
    Ok(entries.pop())
}

/// Best-effort parse of a tracing pretty-format line into (timestamp, level,
/// message). The format is roughly `2024-12-31T22:14:33.123456Z  INFO module:
/// message`. We don't fight too hard for malformed lines: the user just wants to
/// read them, not query them.
fn parse_log_line(raw: &str, source: &'static str) -> LogLine {
    // Try to split on the first two whitespace runs after the timestamp.
    // Fall back to dumping the whole thing in `message` if that fails.
    let mut parts = raw.splitn(3, ' ');
    let ts = parts.next().unwrap_or("").to_string();
    let mut rest = parts.next().unwrap_or("").trim();
    // Some log formats put extra spaces between TS and level, so eat them.
    while rest.is_empty() {
        match parts.next() {
            Some(s) => rest = s.trim(),
            None => break,
        }
    }
    let (level, message) = match rest {
        "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR" => {
            (rest.to_string(), parts.next().unwrap_or("").to_string())
        }
        _ => ("".to_string(), {
            let mut m = rest.to_string();
            if let Some(tail) = parts.next() {
                m.push(' ');
                m.push_str(tail);
            }
            m
        }),
    };
    LogLine {
        timestamp: ts,
        level,
        message,
        source,
    }
}

/// Where the logs live, so the Settings page can show the folder for someone who
/// wants to attach them to a bug report. The folder and not one file: there are
/// two, the window's and the service's.
#[tauri::command]
pub fn logs_path() -> Result<String, String> {
    let dir = CliConfig::logs_dir().map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}
