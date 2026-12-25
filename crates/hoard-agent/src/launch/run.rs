//! `hoard run`: Hoard in front of a game's command, the way Steam starts it
//! once its launch line has Hoard in it (`steam::wrap`), and the way the Play
//! button starts a program picked by hand.
//!
//! It runs what the user asked for before the game, the game with the
//! options around it, and what comes after; and it answers with the game's
//! exit code, so Steam sees the game end and not Hoard. Nothing here may stop
//! the game: a missing service or a failing `before` still starts it.

use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

use super::history::{self, Launch};
use super::{elevate, opened, split_args, Wrapping};

/// A started program. On Windows one that wants administrator goes through the shell,
/// which can ask for it, and leaves a process handle instead of a child.
enum Started {
    Child(Child),
    #[cfg(windows)]
    Elevated(elevate::Elevated),
}

impl Started {
    fn wait(&mut self) -> std::io::Result<Option<i32>> {
        match self {
            Started::Child(c) => c.wait().map(|s| s.code()),
            #[cfg(windows)]
            Started::Elevated(e) => e.wait(),
        }
    }
}

fn start(command: &mut Command) -> std::io::Result<Started> {
    match command.spawn() {
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(elevate::ELEVATION_REQUIRED) => {
            let vars = command.get_envs().count();
            tracing::info!(
                vars,
                "run: it wants administrator; its variables stay behind"
            );
            let args: Vec<String> = command
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let program = command.get_program().to_string_lossy();
            elevate::start(&program, &args, &std::env::current_dir()?).map(Started::Elevated)
        }
        other => other.map(Started::Child),
    }
}

/// Starts `argv` inside `wrapping` and waits for it. The exit code is the
/// game's; one that died to a signal reads as 1. With `slug`, the game's
/// stderr goes to its log and the run to the history (see [`history`]), and the
/// service knows it is open (see [`opened`]).
pub fn run(
    wrapping: &Wrapping,
    argv: &[String],
    extra_env: &BTreeMap<String, String>,
    slug: Option<&str>,
) -> Result<i32> {
    if let Some(before) = &wrapping.before {
        if let Err(e) = side_program(before) {
            tracing::warn!(error = %format!("{e:#}"), "run: the program before the game failed");
        }
    }
    let full = wrapping.around(argv);
    let (program, args) = full.split_first().context("nothing to run")?;
    let mut command = Command::new(program);
    command.args(args).envs(extra_env).envs(&wrapping.env);
    let log = slug.and_then(|s| history::open_log(s).ok());
    if let Some((_, file)) = &log {
        if let Ok(f) = file.try_clone() {
            command.stderr(f);
        }
    }
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let started = Instant::now();
    let note = |code: Option<i32>, error: Option<&std::io::Error>| {
        if let Some(slug) = slug {
            history::record(&Launch {
                slug: slug.to_string(),
                at,
                secs: started.elapsed().as_secs(),
                code,
                error: error.map(|e| format!("could not start {program}: {e}")),
                declined: error.is_some_and(elevate::declined),
                program: argv.first().cloned().unwrap_or_default(),
                tail: log
                    .as_ref()
                    .map(|(p, _)| history::tail_of(p))
                    .unwrap_or_default(),
            });
        }
    };
    let mut game = match start(&mut command) {
        Ok(g) => g,
        Err(e) => {
            note(None, Some(&e));
            return Err(e).with_context(|| format!("could not start {program}"));
        }
    };
    // Not before it starts: the wait for the cloud is not play.
    let open = slug.and_then(|s| {
        opened::mark(s)
            .inspect_err(|e| tracing::warn!(error = %format!("{e:#}"), "run: could not say the game is open"))
            .ok()
    });
    // A game that logs every frame would fill the disk over an evening.
    let done = Arc::new(AtomicBool::new(false));
    if let Some(file) = log.as_ref().and_then(|(_, f)| f.try_clone().ok()) {
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(15));
                if file.metadata().is_ok_and(|m| m.len() > history::LOG_CAP) {
                    let _ = file.set_len(0);
                }
            }
        });
    }
    let code = game.wait().with_context(|| format!("lost {program}"))?;
    done.store(true, Ordering::Relaxed);
    drop(open);
    note(code.or(Some(1)), None);
    if let Some(after) = &wrapping.after {
        if let Err(e) = side_program(after) {
            tracing::warn!(error = %format!("{e:#}"), "run: the program after the game failed");
        }
    }
    Ok(code.unwrap_or(1))
}

/// A program the user put before or after the game, with its arguments as
/// typed. Waited for, with its output kept off the game's.
fn side_program(line: &str) -> Result<()> {
    let parts = split_args(line);
    let (program, args) = parts.split_first().context("empty")?;
    let code = start(Command::new(program).args(args).stdin(Stdio::null()))
        .and_then(|mut p| p.wait())
        .with_context(|| format!("could not start {program}"))?;
    anyhow::ensure!(code == Some(0), "{program} ended with {code:?}");
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn before_game_after_in_order_and_the_games_code() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let say = |word: &str| format!("sh -c \"echo {word} >> {}\"", log.display());
        let wrapping = Wrapping {
            env: BTreeMap::from([("WHO".to_string(), "game".to_string())]),
            front: vec!["sh".into(), "-c".into()],
            before: Some(say("before")),
            after: Some(say("after")),
            ..Wrapping::default()
        };
        let game = format!("echo $WHO >> {}; exit 3", log.display());
        let code = run(&wrapping, &[game], &BTreeMap::new(), None).unwrap();
        assert_eq!(code, 3);
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "before\ngame\nafter\n"
        );
    }

    #[test]
    fn a_failing_before_still_starts_the_game() {
        let wrapping = Wrapping {
            before: Some("/nonexistent/thing".into()),
            ..Wrapping::default()
        };
        assert_eq!(
            run(&wrapping, &["true".to_string()], &BTreeMap::new(), None).unwrap(),
            0
        );
    }
}
