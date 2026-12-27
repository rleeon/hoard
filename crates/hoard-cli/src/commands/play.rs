//! `hoard play`, `hoard run` and `hoard launch`: how a game starts.
//!
//! The service answers when it runs; without it the same agent functions do,
//! minus the look at the cloud before a game, which needs the engine. `hoard
//! run` is what Steam puts in front of a game's command, so it never stands in
//! the game's way: no service, no answer in time, a broken setting, and the
//! game still starts.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use hoard_agent::launch::steam_setup::{change, Change, WhenOpen};
use hoard_agent::launch::{self, GameLaunch, Opener, Start, Wrapping};
use hoard_agent::manifest::Os;
use hoard_core::ipc::{IpcError, Payload, Request};

use super::link;
use crate::output;

/// The look at the cloud can wait for a download.
const PREPARE_LIMIT: Duration = Duration::from_secs(60);
/// Closing Steam first takes as long as Steam takes.
const STEAM_LIMIT: Duration = Duration::from_secs(90);
/// A big game is a lot of files.
const SIZE_LIMIT: Duration = Duration::from_secs(10 * 60);

#[derive(Subcommand, Debug)]
pub enum LaunchCommand {
    /// How a game starts here: what opens it, its options, its install folder,
    /// its Wine prefixes, and what Steam has for it
    Show { slug: String },
    /// Change a game's options, as KEY=VALUE pairs; an empty value clears one.
    /// Keys: program, args, before, after, cloud_first, gamemode, mangohud,
    /// fps_limit, gamescope, gamescope_width, gamescope_height,
    /// gamescope_fullscreen, proton.wayland, proton.wined3d, proton.nvapi,
    /// proton.no_esync, proton.no_fsync, proton.log, env.NAME
    Set {
        slug: String,
        #[arg(required = true)]
        settings: Vec<String>,
    },
    /// What Steam keeps for a game it opens: Hoard in front of it (so the
    /// options reach it however it starts) and its Proton build. Steam must be
    /// closed: --when-closed keeps the change until it is, --close-steam
    /// closes it first, with the games open in it
    Steam {
        slug: String,
        /// on: Hoard goes in front of the game in Steam; off: out
        #[arg(long)]
        runner: Option<String>,
        /// A Proton build by Steam's name (see `launch show`), or `default`
        #[arg(long)]
        proton: Option<String>,
        #[arg(long)]
        close_steam: bool,
        /// With Steam open, the service makes the change when it closes
        #[arg(long, conflicts_with = "close_steam")]
        when_closed: bool,
    },
    /// Bytes in the game's install folder
    Size { slug: String },
    /// Why a game does not start, or will not: each finding with a stable
    /// code and, when there is one, the command that fixes it. Also the last
    /// runs through `hoard run` with the end of their stderr, and on Linux
    /// ProtonDB's rating and the anti-cheat's status
    Diagnose {
        slug: String,
        /// Leave out ProtonDB and the anti-cheat list (no network)
        #[arg(long)]
        offline: bool,
    },
}

pub async fn launch(action: LaunchCommand) -> Result<()> {
    match action {
        LaunchCommand::Show { slug } => {
            let info = info(&slug).await?;
            output::emit(&info, print_info)
        }
        LaunchCommand::Set { slug, settings } => {
            let mut config = info(&slug).await?.config;
            for pair in &settings {
                let (key, value) = pair.split_once('=').ok_or_else(|| {
                    output::err("bad_setting", format!("`{pair}` is not KEY=VALUE"))
                })?;
                let key = key.trim();
                config
                    .apply(key, value)
                    .map_err(|e| output::err("bad_setting", format!("{e:#}")))?;
                if key == "program" {
                    if let Some(program) = &config.program {
                        launch::validate_program(program)
                            .map_err(|e| output::err("bad_setting", format!("{e:#}")))?;
                    }
                }
            }
            let info = match link::attached("launch").await {
                Some(mut client) => {
                    let request = Request::SetGameLaunch {
                        slug: slug.clone(),
                        config: serde_json::to_value(&config)?,
                    };
                    match link::ask(&mut client, request).await {
                        Err(e) if older(&e) => {
                            launch::set_config(&slug, &config)?;
                            launch::info(&slug)?
                        }
                        other => as_info(other?)?,
                    }
                }
                None => {
                    launch::set_config(&slug, &config)?;
                    launch::info(&slug)?
                }
            };
            output::emit(&info, print_info)
        }
        LaunchCommand::Steam {
            slug,
            runner,
            proton,
            close_steam,
            when_closed,
        } => {
            let runner = match runner.as_deref() {
                None => None,
                Some("on") => Some(true),
                Some("off") => Some(false),
                Some(other) => {
                    return Err(output::err(
                        "bad_setting",
                        format!("--runner takes on or off, not `{other}`"),
                    ))
                }
            };
            let proton = proton.map(|p| if p == "default" { String::new() } else { p });
            let asked = Change {
                runner,
                proton: proton.clone(),
            };
            let result = match link::attached("launch").await {
                Some(mut client) => {
                    let request = Request::SteamLaunchSetup {
                        slug: slug.clone(),
                        runner,
                        proton: proton.clone(),
                        close_steam,
                        when_closed,
                    };
                    match link::ask_within(&mut client, request, STEAM_LIMIT).await {
                        // It would never make a change that waits.
                        Err(e) if older(&e) => steam_here(&slug, asked, close_steam, false),
                        other => other.and_then(as_info),
                    }
                }
                None => steam_here(&slug, asked, close_steam, when_closed),
            };
            let info = result.map_err(|e| {
                if format!("{e:#}").contains(launch::steam::STEAM_RUNNING) {
                    output::err(
                        "steam_running",
                        "Steam is open and would undo the change; close it, or pass --when-closed or --close-steam",
                    )
                } else {
                    e
                }
            })?;
            output::emit(&info, print_info)
        }
        LaunchCommand::Size { slug } => {
            let bytes = match link::attached("launch").await {
                Some(mut client) => match link::ask_within(
                    &mut client,
                    Request::InstallSize { slug: slug.clone() },
                    SIZE_LIMIT,
                )
                .await
                {
                    Ok(Payload::Size { bytes }) => bytes,
                    Err(e) if older(&e) => launch::install_size(&slug)?,
                    Ok(other) => bail!("the service answered a {other:?} to a size"),
                    Err(e) => return Err(e),
                },
                None => launch::install_size(&slug)?,
            };
            #[derive(serde::Serialize)]
            struct SizeOut {
                slug: String,
                bytes: Option<u64>,
            }
            output::emit(&SizeOut { slug, bytes }, |s| match s.bytes {
                Some(b) => println!("{} : {:.1} GB", s.slug, b as f64 / 1e9),
                None => println!("{} : Hoard does not know where it is installed", s.slug),
            })
        }
        LaunchCommand::Diagnose { slug, offline } => {
            let diagnosis = match link::attached("launch").await {
                Some(mut client) => match link::ask_within(
                    &mut client,
                    Request::DiagnoseLaunch {
                        slug: slug.clone(),
                        offline,
                    },
                    PREPARE_LIMIT,
                )
                .await
                {
                    Ok(Payload::LaunchDiagnosis { diagnosis }) => {
                        serde_json::from_value(diagnosis)?
                    }
                    Err(e) if older(&e) => diagnose_here(&slug, offline).await?,
                    Ok(other) => bail!("the service answered a {other:?} to a diagnosis"),
                    Err(e) => return Err(e),
                },
                None => diagnose_here(&slug, offline).await?,
            };
            output::emit(&diagnosis, print_diagnosis)
        }
    }
}

async fn diagnose_here(slug: &str, offline: bool) -> Result<launch::diagnose::Diagnosis> {
    let info = launch::info(slug)?;
    let mut d = launch::diagnose::check(&info);
    if !offline && launch::diagnose::wants_compat(&info) {
        let compat = launch::compat::for_game(info.steam_app_id, &info.name).await;
        launch::diagnose::add_compat(&mut d, compat);
    }
    Ok(d)
}

fn print_diagnosis(d: &launch::diagnose::Diagnosis) {
    println!(
        "{}: {}",
        d.slug,
        if d.ok {
            "nothing stops it"
        } else {
            "it will not start as it is"
        }
    );
    for f in &d.findings {
        println!("  [{}] {} : {}", f.level, f.code, f.message);
        if let Some(fix) = &f.fix {
            println!("        fix: {fix}");
        }
    }
    if let Some(c) = &d.compat {
        if let Some(p) = &c.protondb {
            println!("  protondb  {} ({} reports) {}", p.tier, p.reports, p.url);
        }
        if let Some(a) = &c.anticheat {
            println!(
                "  anticheat {} ({}) {}",
                a.status,
                a.anticheats.join(", "),
                a.url
            );
        }
    }
    for r in &d.runs {
        let how = match (&r.code, &r.error) {
            (_, Some(e)) => e.clone(),
            (Some(c), None) => format!("code {c}"),
            (None, None) => "?".into(),
        };
        println!("  run       {}s, {how}", r.secs);
    }
    if let Some(log) = &d.log {
        println!("  last log  {log}");
    }
}

fn steam_here(
    slug: &str,
    asked: Change,
    close_steam: bool,
    when_closed: bool,
) -> Result<GameLaunch> {
    change(slug, &asked, WhenOpen::from_flags(close_steam, when_closed))?;
    launch::info(slug)
}

async fn info(slug: &str) -> Result<GameLaunch> {
    match link::attached("launch").await {
        Some(mut client) => match link::ask(
            &mut client,
            Request::GameLaunch {
                slug: slug.to_string(),
            },
        )
        .await
        {
            Ok(payload) => as_info(payload),
            // A service from before this request: the same answer, worked out here.
            Err(e) if older(&e) => launch::info(slug),
            Err(e) => Err(e),
        },
        None => launch::info(slug),
    }
}

/// The running service predates the request: the CLI does it itself.
fn older(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<IpcError>(),
        Some(IpcError::Unsupported { .. })
    )
}

fn as_info(payload: Payload) -> Result<GameLaunch> {
    match payload {
        Payload::GameLaunch { info } => Ok(serde_json::from_value(info)?),
        other => bail!("the service answered a {other:?} about a game's launch"),
    }
}

fn print_info(info: &GameLaunch) {
    let how = match &info.opener {
        Opener::Program {
            program,
            wine,
            guessed,
            ..
        } => format!(
            "{program}{}{}",
            if *wine { ", through Wine" } else { "" },
            if *guessed { " (picked by Hoard)" } else { "" }
        ),
        Opener::Store { via, uri, exe, .. } => match (uri, exe) {
            (Some(uri), _) => format!("{via}: {uri}"),
            (None, Some(exe)) => format!("{via}: {exe}"),
            (None, None) => format!("{via}, which has no way to start it"),
        },
        Opener::Steam {
            app_id,
            installed: true,
        } => format!("Steam (app {app_id})"),
        Opener::Steam {
            app_id,
            installed: false,
        } => format!("Steam (app {app_id}, not installed here)"),
        Opener::Shortcut { name, .. } => format!("Steam, shortcut \"{name}\""),
        Opener::Nothing => {
            "nothing yet: pick a program with `hoard launch set <slug> program=<path>`".into()
        }
    };
    println!("{}", info.slug);
    println!("  opens with   {how}");
    if let Some(s) = &info.store {
        println!("  from         {} ({}), via {}", s.store, s.id, s.via);
    }
    if let Some(dir) = &info.install_dir {
        println!("  installed in {dir}");
    }
    for c in info.candidates.iter().take(3) {
        println!("  candidate    {} ({})", c.path, c.score);
    }
    for p in &info.prefixes {
        println!("  prefix       {} ({:?})", p.root, p.kind);
    }
    if let Some(steam) = &info.steam {
        let opts = if steam.launch_options.is_empty() {
            "(none)"
        } else {
            steam.launch_options.as_str()
        };
        println!("  steam line   {opts}");
        println!(
            "  hoard runner {}",
            if steam.wrapped { "on" } else { "off" }
        );
        if info.os == "linux" {
            println!(
                "  proton       {}",
                steam.compat_tool.as_deref().unwrap_or("Steam's default")
            );
        }
        if let Some(waiting) = &steam.waiting {
            let runner = waiting
                .runner
                .map(|on| format!("runner {}", if on { "on" } else { "off" }));
            let proton = waiting.proton.as_deref().map(|p| match p {
                "" => "proton default".to_string(),
                p => format!("proton {p}"),
            });
            let what: Vec<_> = runner.into_iter().chain(proton).collect();
            println!("  waiting      {}, once Steam closes", what.join(", "));
        }
    }
    let c = &info.config;
    let mut set = Vec::new();
    if !c.cloud_first {
        set.push("cloud_first=off".to_string());
    }
    for (on, name) in [
        (c.gamemode, "gamemode"),
        (c.mangohud, "mangohud"),
        (c.gamescope, "gamescope"),
    ] {
        if on {
            set.push(format!("{name}=on"));
        }
    }
    if let Some(fps) = c.fps_limit {
        set.push(format!("fps_limit={fps}"));
    }
    if !c.args.is_empty() {
        set.push(format!("args={}", c.args));
    }
    set.extend(c.env.iter().map(|(k, v)| format!("env.{k}={v}")));
    if !set.is_empty() {
        println!("  options      {}", set.join(" "));
    }
}

// ---- hoard play

#[derive(serde::Serialize)]
struct Played {
    slug: String,
    /// `steam`, `launcher` or `program`.
    started: &'static str,
    /// What happened with the cloud first: `checked`, `skipped` or `offline`.
    cloud: String,
}

pub async fn play(slug: String) -> Result<()> {
    let info = info(&slug).await?;
    let through = match info.opener {
        Opener::Store { .. } => "launcher",
        _ => "steam",
    };
    let start = launch::start(&info).map_err(|e| output::err("cannot_start", format!("{e:#}")))?;
    let played = match start {
        Start::Uri { uri } => {
            // The launcher starts it; the cloud goes first here. With Hoard in
            // front of it in Steam the runner would look again, and the service
            // answers that one from this look.
            let (_, cloud) = prepare(&slug).await;
            open_uri(&uri)?;
            Played {
                slug,
                started: through,
                cloud,
            }
        }
        Start::Command { argv, cwd, env } => {
            // `hoard run` does the rest (the cloud, the options, before and
            // after), detached, so this command can end while the game plays.
            let me = std::env::current_exe().context("where is this program")?;
            let mut cmd = std::process::Command::new(me);
            cmd.args(["run", "--game", &slug, "--"])
                .args(&argv)
                .envs(&env);
            if let Some(dir) = cwd {
                cmd.current_dir(dir);
            }
            detach(&mut cmd);
            cmd.spawn().context("could not start the game")?;
            Played {
                slug,
                started: "program",
                cloud: "by-runner".into(),
            }
        }
    };
    output::emit(&played, |p| {
        println!("{} started ({}); cloud: {}", p.slug, p.started, p.cloud)
    })
}

fn detach(cmd: &mut std::process::Command) {
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
}

fn open_uri(uri: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    let mut cmd = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(windows)]
    let mut cmd = if uri.starts_with("shell:") {
        std::process::Command::new("explorer.exe")
    } else {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    cmd.arg(uri);
    detach(&mut cmd);
    cmd.spawn()
        .with_context(|| format!("could not open {uri}"))?;
    Ok(())
}

/// The service's word before a game: the cloud first, then what goes around
/// it. Without a service (or in time), the options from disk and no cloud.
async fn prepare(slug: &str) -> (Wrapping, String) {
    if let Some(mut client) = link::attached("run").await {
        match link::ask_within(
            &mut client,
            Request::PrepareLaunch {
                slug: slug.to_string(),
            },
            PREPARE_LIMIT,
        )
        .await
        {
            Ok(Payload::LaunchReady {
                wrapping, cloud, ..
            }) => {
                if let Ok(w) = serde_json::from_value(wrapping) {
                    return (w, cloud);
                }
            }
            Ok(other) => tracing::warn!("run: the service answered a {other:?}"),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "run: the service did not prepare the game")
            }
        }
    }
    (
        launch::wrapping(&launch::config_for(slug), Os::current()),
        "skipped".into(),
    )
}

// ---- hoard run

/// Runs `command` (Steam's `%command%`) with the game's options around it and
/// ends with the game's exit code.
pub async fn run(game: Option<String>, probe: bool, command: Vec<String>) -> Result<()> {
    if probe {
        println!("ok");
        return Ok(());
    }
    if command.is_empty() {
        return Err(output::err(
            "bad_setting",
            "nothing to run: `hoard run --game <slug> -- <command>`",
        ));
    }
    let wrapping = match &game {
        Some(slug) => prepare(slug).await.0,
        None => Wrapping::default(),
    };
    let code = tokio::task::spawn_blocking(move || {
        launch::run::run(&wrapping, &command, &BTreeMap::new(), game.as_deref())
    })
    .await
    .context("the game's watcher stopped")??;
    std::process::exit(code);
}
