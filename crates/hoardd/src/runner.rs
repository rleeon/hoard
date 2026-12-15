//! `hoardd run …`: what Steam starts in front of a game on Windows once Hoard
//! is put there (`hoard_agent::launch::runner_binary`). It hands its arguments
//! on to `hoard run …` and waits, answering with the same exit code.
//!
//! `hoard` is a console program, and Windows gives a console program that
//! Steam starts a terminal of its own, open for as long as the program runs:
//! with `hoard` in front, a black window stayed behind the game all through it
//! (Dec 2026). The service is a window program, so starting it opens nothing,
//! and it starts `hoard` with `CREATE_NO_WINDOW`, the way the switch's probe
//! already did. No new binary: the service ships and updates with `hoard`.
//!
//! Like `hoard run` itself, nothing here may keep the game from starting: with
//! no `hoard` to hand it to, the game after `--` is started as it is.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

/// `CREATE_NO_WINDOW`: the console `hoard` gets is never shown.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// Runs `hoard` with `args` (`run` and what follows it) and answers with its
/// exit code, or the game's when there is no `hoard` to run.
pub fn pass_on(args: Vec<OsString>) -> i32 {
    pass_on_to(hoard_binary(), args)
}

fn pass_on_to(hoard: PathBuf, args: Vec<OsString>) -> i32 {
    let mut hoard = Command::new(hoard);
    hoard.args(&args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        hoard.creation_flags(NO_WINDOW);
    }
    match hoard.status() {
        Ok(status) => code(status),
        Err(_) => match game_of(&args) {
            Some((program, rest)) => Command::new(program).args(rest).status().map_or(1, code),
            None => 1,
        },
    }
}

/// The `hoard` next to this binary, or the installed one.
fn hoard_binary() -> PathBuf {
    let name = format!("hoard{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(&name)))
        .filter(|p| p.is_file())
        .or_else(|| hoard_agent::install::layout::core_binary("hoard").ok())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// The game's command in `args`: whatever comes after the first `--`.
fn game_of(args: &[OsString]) -> Option<(&OsString, &[OsString])> {
    let at = args.iter().position(|a| a == "--")?;
    let (program, rest) = args[at + 1..].split_first()?;
    Some((program, rest))
}

/// One that died to a signal reads as 1, as `hoard run` has it.
fn code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_game_is_what_comes_after_the_first_separator() {
        let args = os(&[
            "run",
            "--game",
            "factorio",
            "--",
            "C:\\Games\\factorio.exe",
            "--",
            "-x",
        ]);
        let (program, rest) = game_of(&args).unwrap();
        assert_eq!(program, "C:\\Games\\factorio.exe");
        assert_eq!(rest, os(&["--", "-x"]).as_slice());
        assert!(game_of(&os(&["run", "--probe"])).is_none());
        assert!(game_of(&os(&["run", "--game", "x", "--"])).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn hoard_gets_every_argument_and_its_code_comes_back() {
        // `sh` stands in for `hoard`: what it is handed is what it runs.
        let code = pass_on_to(
            "sh".into(),
            os(&["-c", "exit 5", "--", "sh", "-c", "exit 7"]),
        );
        assert_eq!(code, 5);
    }

    #[cfg(unix)]
    #[test]
    fn with_no_hoard_the_game_still_starts_and_its_code_comes_back() {
        let gone = PathBuf::from("/nonexistent/hoard");
        let code = pass_on_to(
            gone.clone(),
            os(&["run", "--game", "x", "--", "sh", "-c", "exit 7"]),
        );
        assert_eq!(code, 7);
        assert_eq!(pass_on_to(gone, os(&["run", "--probe"])), 1);
    }
}
