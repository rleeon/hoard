//! `hoard compat`: GE-Proton and umu, downloaded when asked.
//!
//! The service does the download, so it carries on if this command is
//! stopped; the command follows it until it ends. Without a service, or with
//! one from before these requests, the command downloads it itself.

use std::io::Write;
use std::time::Duration;

use anyhow::{bail, Result};
use clap::Subcommand;
use hoard_agent::launch::compat_tools::{self, Installed, Job, Kind, Stage, Status};
use hoard_core::ipc::{IpcError, Payload, Request};

use super::link;
use crate::output;

/// GitHub can be slow to say which release is the newest.
const STATUS_LIMIT: Duration = Duration::from_secs(45);
const FOLLOW_EVERY: Duration = Duration::from_millis(500);

#[derive(Subcommand, Debug)]
pub enum CompatCommand {
    /// What is installed, the newest of each, and a download under way
    List {
        /// Leave out the newest releases (no network)
        #[arg(long)]
        offline: bool,
    },
    /// Download and install one, and wait for it. ge-proton goes into Steam's
    /// compatibilitytools.d, so Steam offers it too after a restart, and the
    /// Windows programs Hoard starts through umu use it. umu runs those
    /// programs under Proton outside Steam
    Install {
        /// ge-proton or umu
        kind: String,
        /// A release by its tag (GE-Proton11-16, 1.4.4); the newest without one
        #[arg(long)]
        version: Option<String>,
    },
    /// Remove one Hoard installed. Those put there another way stay
    Remove {
        /// ge-proton or umu
        kind: String,
        /// Which GE-Proton (see `hoard compat list`); umu has only one
        version: Option<String>,
    },
}

pub async fn run(action: CompatCommand) -> Result<()> {
    match action {
        CompatCommand::List { offline } => {
            let status = status(!offline).await?;
            output::emit(&status, print_status)
        }
        CompatCommand::Install { kind, version } => {
            let kind = Kind::parse(&kind)?;
            let installed = install(kind, version).await?;
            output::emit(&installed, |i| {
                println!("{} {} installed at {}", i.kind.id(), i.version, i.path);
                if i.kind == Kind::GeProton {
                    println!("Steam lists it after it restarts.");
                }
            })
        }
        CompatCommand::Remove { kind, version } => {
            let kind = Kind::parse(&kind)?;
            let version = version.unwrap_or_default();
            match link::attached("compat").await {
                Some(mut client) => match link::ask(
                    &mut client,
                    Request::RemoveCompatTool {
                        kind: kind.id().into(),
                        version: version.clone(),
                    },
                )
                .await
                {
                    Ok(_) => {}
                    Err(e) if older(&e) => compat_tools::remove(kind, &version)?,
                    Err(e) => return Err(e),
                },
                None => compat_tools::remove(kind, &version)?,
            }
            output::emit(
                &serde_json::json!({ "removed": kind.id(), "version": version }),
                |_| println!("removed"),
            )
        }
    }
}

async fn status(online: bool) -> Result<Status> {
    if let Some(mut client) = link::attached("compat").await {
        match link::ask_within(&mut client, Request::CompatTools { online }, STATUS_LIMIT).await {
            Ok(Payload::CompatTools { status }) => return Ok(serde_json::from_value(status)?),
            Ok(other) => bail!("the service answered a {other:?} about Proton"),
            Err(e) if older(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(compat_tools::status(online).await)
}

async fn install(kind: Kind, version: Option<String>) -> Result<Installed> {
    let Some(mut client) = link::attached("compat").await else {
        return install_here(kind, version).await;
    };
    match link::ask(
        &mut client,
        Request::InstallCompatTool {
            kind: kind.id().into(),
            version: version.clone(),
        },
    )
    .await
    {
        Ok(_) => {}
        Err(e) if older(&e) => return install_here(kind, version).await,
        Err(e) => return Err(e),
    }
    loop {
        tokio::time::sleep(FOLLOW_EVERY).await;
        let status = match link::ask(&mut client, Request::CompatTools { online: false }).await? {
            Payload::CompatTools { status } => serde_json::from_value::<Status>(status)?,
            other => bail!("the service answered a {other:?} about Proton"),
        };
        let Some(job) = status.job else {
            bail!("the service lost the download");
        };
        show(&job);
        match job.stage {
            Stage::Done => {
                end_line();
                return status
                    .installed
                    .into_iter()
                    .find(|i| i.kind == kind && i.version == job.version)
                    .ok_or_else(|| anyhow::anyhow!("{} is not where it was put", job.version));
            }
            Stage::Failed => {
                end_line();
                bail!("{}", job.error.unwrap_or_else(|| "it failed".into()));
            }
            Stage::Download | Stage::Unpack => {}
        }
    }
}

async fn install_here(kind: Kind, version: Option<String>) -> Result<Installed> {
    let r = compat_tools::install(kind, version.as_deref(), &show).await;
    end_line();
    r
}

/// One line on stderr, redrawn, while a person watches; nothing for a script.
fn show(job: &Job) {
    if output::json() || !output::interactive() {
        return;
    }
    let what = match job.stage {
        Stage::Download if job.total > 0 => format!(
            "downloading {} {:>3} %  {:.0}/{:.0} MB",
            job.version,
            job.done * 100 / job.total,
            job.done as f64 / 1e6,
            job.total as f64 / 1e6
        ),
        Stage::Download => "asking GitHub".into(),
        Stage::Unpack => format!("unpacking {}", job.version),
        Stage::Done | Stage::Failed => return,
    };
    eprint!("\r{what:<60}");
    let _ = std::io::stderr().flush();
}

fn end_line() {
    if !output::json() && output::interactive() {
        eprint!("\r{:<60}\r", "");
    }
}

fn older(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<IpcError>(),
        Some(IpcError::Unsupported { .. })
    )
}

fn print_status(s: &Status) {
    if !s.supported {
        println!("Proton and umu are for Linux; nothing to install here.");
        return;
    }
    if s.installed.is_empty() {
        println!("Nothing installed.");
    }
    for i in &s.installed {
        println!(
            "{:<10} {:<16} {}{}",
            i.kind.id(),
            i.version,
            i.path,
            if i.by_hoard { "" } else { "  (not Hoard's)" }
        );
    }
    for r in &s.latest {
        let here = s
            .installed
            .iter()
            .any(|i| i.kind == r.kind && i.version == r.version);
        println!(
            "newest {:<10} {:<16} {}{}",
            r.kind.id(),
            r.version,
            size(r.bytes),
            if here { ", installed" } else { "" }
        );
    }
    if !s.python {
        println!("python3 is missing: umu needs it.");
    }
    if let Some(job) = s.job.as_ref().filter(|j| !j.finished()) {
        println!(
            "installing {} {} ({:?})",
            job.kind.id(),
            job.version,
            job.stage
        );
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.0} KB", bytes as f64 / 1e3)
    }
}
