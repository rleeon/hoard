//! `hoard://` registered for the running executable on Linux, which is where a
//! sign-in that can't use the loopback comes back.
//!
//! It is what the deep-link plugin's `register` does, done here because of how
//! the plugin runs its two tools: with this process's environment. From the
//! AppImage that is `AppRun`'s `LD_LIBRARY_PATH`, and the host's
//! `update-desktop-database` loaded the image's GLib (Ubuntu 22.04's) and died
//! on a symbol it lacks, `g_string_free_and_steal` (a CachyOS user's log,
//! 23-11-2026). Plugin 2.4.9 went on to `xdg-mime` regardless; 2.6 gives up
//! there, and the scheme would never have been set to this app. Here both tools
//! get the environment from before the AppImage (`misc::host_env`).

use std::ffi::OsStr;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use tauri::{AppHandle, Manager};

/// The plugin's name for it, so a machine that already has one keeps one entry.
const ENTRY: &str = "hoard-desktop-handler.desktop";
const MIME: &str = "x-scheme-handler/hoard";

pub async fn register(app: &AppHandle) -> Result<()> {
    // The installed copy when there is one, as for the login entry: a sign-in
    // that starts it while another copy is open is handed to that one.
    let exec = match hoard_agent::install::recorded_app() {
        Some(installed) => installed,
        None => match app.env().appimage {
            Some(image) => PathBuf::from(image),
            None => tauri::utils::platform::current_exe()?,
        },
    };
    let dir = app.path().data_dir()?.join("applications");
    tokio::fs::create_dir_all(&dir)
        .await
        .with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(ENTRY);
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Hoard\nExec=\"{}\" %u\nTerminal=false\n\
         MimeType={MIME};\nNoDisplay=true\n",
        exec.display()
    );
    if tokio::fs::read_to_string(&path).await.ok().as_deref() != Some(entry.as_str()) {
        tokio::fs::write(&path, &entry)
            .await
            .with_context(|| format!("writing {}", path.display()))?;
    }

    // Only a cache: not every distribution ships the tool, and a lookup without
    // it still finds the entry.
    if let Err(e) = run("update-desktop-database", [dir.as_os_str()]).await {
        tracing::debug!(error = %format!("{e:#}"), "deep link: desktop database not refreshed");
    }
    run(
        "xdg-mime",
        [OsStr::new("default"), OsStr::new(ENTRY), OsStr::new(MIME)],
    )
    .await
}

async fn run<'a>(program: &str, args: impl IntoIterator<Item = &'a OsStr>) -> Result<()> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    crate::commands::misc::host_env(&mut command);
    let out = command
        .output()
        .await
        .with_context(|| format!("running {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}
