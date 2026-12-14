//! The Steam games running right now, read from Steam's own log instead of the
//! process table.
//!
//! Inside the Flatpak the process table is the sandbox's: `hoardd` saw 5
//! processes there while the host had 532 (25-11-2026), so nothing in
//! `agent::process_poll` can see a game. Steam, which runs outside, writes every
//! game process it starts and reaps to `logs/console_log.txt`:
//!
//! ```text
//! [2026-11-03 13:52:11] Game process added : AppID 2623485156 "<command line>", ProcID 134873, IP 0.0.0.0:0
//! [2026-11-03 14:23:40] Game process removed: AppID 2623485156 "<command line>", ProcID 134873, IP 0.0.0.0:0
//! ```
//!
//! plus `Client version:` every time Steam itself starts. A game is its AppID:
//! the `ProcID` of the two lines need not match, since Steam tracks every process
//! of the game and logs whichever ended it (`added` with the launch wrapper's
//! 75694, `removed` with Doki Doki's 75940, 01-12-2026), and it runs one copy
//! of an app at a time. Three things clear a
//! game Steam never reported as removed: that line (Steam came back), a log older
//! than the boot (Steam has not run since), and nobody reading Steam's
//! `steam.pipe` (Steam died and stayed down, see [`nobody_listens`]).
//! `registry.vdf` would have been the obvious source, but on Linux it carries no
//! `RunningAppID`.
//!
//! Outside the Flatpak it runs too, next to the process table: a game is found
//! by its AppID even when its executable's name says nothing, and on Windows,
//! where Steam keeps the same log. There the poll also wants the client alive.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// How often the Steam installs are looked up again, for one that appears later.
const ROOTS_TTL: Duration = Duration::from_secs(300);

/// How often, while a game reads as running, we check that Steam is still alive.
const PIPE_PROBE_EVERY: Duration = Duration::from_secs(30);

/// The first read of a log starts this far from its end. Steam appends to it for
/// months (165 KB since May on one machine), and only the last start of Steam
/// matters.
const FIRST_READ_MAX: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub app_id: u64,
    /// The command Steam ran, as it logs it: wrappers, the runtime, Proton and
    /// the game's own executable, with the quoting a shell would see.
    pub command: String,
}

impl Session {
    /// The game's executable: the last absolute path on the command line. Steam
    /// puts the game last (`... proton waitforexitandrun "/.../Game.exe"`) and
    /// whatever follows it is the game's own arguments.
    ///
    /// On Windows there is no wrapper in front: the game comes first, quoted when
    /// it has arguments (`"C:\...\Game.exe" -arg`) and bare when it has none.
    pub fn image(&self) -> Option<PathBuf> {
        let args = split_command(&self.command);
        if let Some(exe) = args.iter().find(|a| is_drive_path(a)) {
            return Some(PathBuf::from(exe));
        }
        args.into_iter()
            .rev()
            .find(|a| a.starts_with('/'))
            .map(PathBuf::from)
    }
}

/// `C:\...`, the way Steam on Windows writes a game.
fn is_drive_path(a: &str) -> bool {
    let b = a.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

#[derive(Default)]
pub struct SteamLog {
    logs: Vec<LogFile>,
    roots_at: Option<Instant>,
}

struct LogFile {
    path: PathBuf,
    /// The `steam.pipe` of the Steam that writes this log, when there is one.
    pipe: Option<PathBuf>,
    probed_at: Option<Instant>,
    /// Which file the offset belongs to: Steam rotating the log leaves a new one
    /// at the same path that may already be longer than our offset.
    inode: u64,
    offset: u64,
    /// A line Steam was still writing when we read.
    partial: Vec<u8>,
    /// The games running, by AppID.
    by_app: HashMap<u64, Session>,
}

impl SteamLog {
    /// Reads what Steam appended since the last call and returns the games it
    /// says are running.
    pub fn running(&mut self) -> Vec<Session> {
        if self.roots_at.is_none_or(|t| t.elapsed() >= ROOTS_TTL) {
            self.roots_at = Some(Instant::now());
            self.rediscover(log_paths());
        }
        let boot = sysinfo::System::boot_time();
        let mut out = Vec::new();
        for log in &mut self.logs {
            log.refresh(boot);
            log.forget_if_steam_died();
            out.extend(log.by_app.values().cloned());
        }
        out
    }

    fn rediscover(&mut self, found: Vec<(PathBuf, Option<PathBuf>)>) {
        self.logs
            .retain(|l| found.iter().any(|(p, _)| *p == l.path));
        for (p, pipe) in found {
            if let Some(log) = self.logs.iter_mut().find(|l| l.path == p) {
                log.pipe = pipe;
            } else {
                self.logs.push(LogFile {
                    path: p,
                    pipe,
                    probed_at: None,
                    inode: 0,
                    offset: 0,
                    partial: Vec::new(),
                    by_app: HashMap::new(),
                });
            }
        }
    }
}

/// `logs/console_log.txt` of every Steam install, each once (`~/.steam/steam`
/// is a symlink to `~/.local/share/Steam` on a standard install), with that
/// Steam's `steam.pipe`. Steam on Windows keeps the same log, lines and all.
fn log_paths() -> Vec<(PathBuf, Option<PathBuf>)> {
    let roots = if cfg!(windows) {
        crate::steam::windows_roots()
    } else {
        crate::steam::linux_roots()
    };
    let mut out: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    for root in roots {
        let Ok(p) = std::fs::canonicalize(root.join("logs/console_log.txt")) else {
            continue;
        };
        let pipe = pipe_of(&root);
        match out.iter_mut().find(|(q, _)| *q == p) {
            Some((_, known)) => {
                if known.is_none() {
                    *known = pipe;
                }
            }
            None => out.push((p, pipe)),
        }
    }
    out
}

/// Steam keeps `steam.pipe` in the `.steam` folder of its home, next to the
/// `steam` link: `~/.steam/steam.pipe` for `~/.steam/steam` and for
/// `~/.local/share/Steam`, and the same inside the Flatpak's and the Snap's own
/// homes.
fn pipe_of(root: &Path) -> Option<PathBuf> {
    let beside_link = root.parent().map(|d| d.join("steam.pipe"));
    let home = root
        .ends_with(".local/share/Steam")
        .then(|| root.ancestors().nth(3))
        .flatten()
        .map(|h| h.join(".steam/steam.pipe"));
    [beside_link, home]
        .into_iter()
        .flatten()
        .find(|p| is_fifo(p))
}

#[cfg(unix)]
fn is_fifo(p: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(p).is_ok_and(|m| m.file_type().is_fifo())
}

#[cfg(not(unix))]
fn is_fifo(_p: &Path) -> bool {
    false
}

/// Steam is gone: nothing has its `steam.pipe` open for reading. A running Steam
/// always does (a second `steam` passes its command line through it), and a
/// write-only, non-blocking `open` of a FIFO fails with `ENXIO` exactly when
/// there is no reader. We open and close without writing, so Steam reads nothing.
/// Checked against Steam on 01-12-2026: open with Steam up, `ENXIO` once it shut
/// down, and nothing in its log from being probed. Any other error says nothing
/// either way.
#[cfg(unix)]
fn nobody_listens(pipe: &Path) -> bool {
    use std::os::unix::fs::OpenOptionsExt;
    if !is_fifo(pipe) {
        return false;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(pipe)
    {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(libc::ENXIO),
    }
}

#[cfg(not(unix))]
fn nobody_listens(_pipe: &Path) -> bool {
    false
}

impl LogFile {
    fn refresh(&mut self, boot_secs: u64) {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            self.reset(0);
            return;
        };
        let len = meta.len();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        if mtime < boot_secs {
            // Steam has not written since the machine came up, so it is not
            // running and neither is any game it logged.
            self.reset(len);
            self.inode = inode_of(&meta);
            return;
        }
        let inode = inode_of(&meta);
        if len < self.offset || inode != self.inode {
            // Truncated or replaced: read the new one from the top.
            self.reset(0);
            self.inode = inode;
        }
        if len == self.offset {
            return;
        }
        let first = self.offset == 0;
        let from = if first {
            len.saturating_sub(FIRST_READ_MAX)
        } else {
            self.offset
        };
        let Some(bytes) = read_from(&self.path, from) else {
            return;
        };
        self.offset = from + bytes.len() as u64;
        let mut buf = std::mem::take(&mut self.partial);
        buf.extend_from_slice(&bytes);
        let mut lines: Vec<&[u8]> = buf.split(|b| *b == b'\n').collect();
        let tail = lines.pop().unwrap_or_default().to_vec();
        // Starting mid-file, the first line is a fragment.
        let skip = usize::from(first && from > 0);
        for line in lines.into_iter().skip(skip) {
            self.apply(&String::from_utf8_lossy(line));
        }
        self.partial = tail;
    }

    /// Steam died with games it never reported as removed: forget them. Only
    /// while there is something to forget, and every [`PIPE_PROBE_EVERY`].
    fn forget_if_steam_died(&mut self) {
        if self.by_app.is_empty() {
            return;
        }
        let Some(pipe) = &self.pipe else {
            return;
        };
        if self
            .probed_at
            .is_some_and(|t| t.elapsed() < PIPE_PROBE_EVERY)
        {
            return;
        }
        self.probed_at = Some(Instant::now());
        if nobody_listens(pipe) {
            self.by_app.clear();
        }
    }

    fn reset(&mut self, offset: u64) {
        self.offset = offset;
        self.partial.clear();
        self.by_app.clear();
    }

    fn apply(&mut self, line: &str) {
        match parse_line(line) {
            Some(Event::SteamStarted) => self.by_app.clear(),
            Some(Event::Added(session)) => {
                self.by_app.insert(session.app_id, session);
            }
            Some(Event::Removed { app_id }) => {
                self.by_app.remove(&app_id);
            }
            None => {}
        }
    }
}

#[cfg(unix)]
fn inode_of(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(meta)
}

#[cfg(not(unix))]
fn inode_of(_meta: &std::fs::Metadata) -> u64 {
    0
}

fn read_from(path: &Path, from: u64) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    SteamStarted,
    Added(Session),
    Removed { app_id: u64 },
}

fn parse_line(line: &str) -> Option<Event> {
    // `[2026-11-03 13:52:11] ` in front of every line.
    let body = line.trim_end_matches('\r').split_once("] ")?.1;
    if body.starts_with("Client version:") {
        return Some(Event::SteamStarted);
    }
    let (added, rest) = if let Some(r) = body.strip_prefix("Game process added") {
        (true, r)
    } else {
        (false, body.strip_prefix("Game process removed")?)
    };
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix("AppID ")?;
    let (id, rest) = rest.split_once(' ')?;
    let app_id: u64 = id.parse().ok()?;
    // The command is quoted, but the quotes inside it are not escaped, so it ends
    // at the last `", ProcID ` rather than the first quote.
    let rest = rest.strip_prefix('"')?;
    let (command, tail) = rest.rsplit_once("\", ProcID ")?;
    if !tail.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if added {
        Some(Event::Added(Session {
            app_id,
            command: command.trim().to_string(),
        }))
    } else {
        Some(Event::Removed { app_id })
    }
}

/// A shell-like split: whitespace separates, single and double quotes group, and
/// pieces with no space between them join (`'/x/Runtime'/_v2-entry-point`).
fn split_command(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in cmd.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    // Lines from a real `console_log.txt`, 03-11-2026, with the home folder and
    // the wrapper's path shortened: a non-Steam shortcut under Proton, started
    // through a gamescope wrapper.
    const ADDED: &str = r#"[2026-11-03 14:33:44] Game process added : AppID 4252986850 " /home/u/bin/gamescope-run.sh  /home/u/.steam/debian-installation/ubuntu12_32/steam-launch-wrapper -- /home/u/.steam/debian-installation/ubuntu12_32/reaper SteamLaunch AppId=4252986850 -- '/home/u/.steam/debian-installation/steamapps/common/SteamLinuxRuntime_4'/_v2-entry-point --verb=waitforexitandrun -- '/home/u/.steam/debian-installation/steamapps/common/Proton - Experimental'/proton waitforexitandrun  "/home/u/.steam/debian-installation/steamapps/compatdata/2623485156/pfx/drive_c/Games/Cyberpunk 2077/bin/x64/Cyberpunk2077.exe"  --launcher-skip", ProcID 134873, IP 0.0.0.0:0"#;
    const REMOVED: &str = r#"[2026-11-03 14:28:44] Game process removed: AppID 4252986850 " /home/u/bin/gamescope-run.sh  --launcher-skip", ProcID 134873, IP 0.0.0.0:0"#;

    // A Steam game under Proton, 01-12-2026: Steam logs the end with another
    // process's ID than the start's.
    const DDLC_ADDED: &str = r#"[2026-12-01 21:07:51] Game process added : AppID 698780 "/home/u/.steam/debian-installation/steamrt64/steam-launch-wrapper -- /home/u/.steam/debian-installation/steamrt64/reaper SteamLaunch AppId=698780 -- '/home/u/.steam/debian-installation/steamapps/common/SteamLinuxRuntime_4'/_v2-entry-point --verb=waitforexitandrun -- '/home/u/.steam/debian-installation/steamapps/common/Proton - Experimental'/proton waitforexitandrun  '/home/u/.steam/debian-installation/steamapps/common/Doki Doki Literature Club/DDLC.exe'", ProcID 75694, IP 0.0.0.0:0"#;
    const DDLC_REMOVED: &str = r#"[2026-12-01 21:08:53] Game process removed: AppID 698780 "/home/u/.steam/debian-installation/steamrt64/steam-launch-wrapper -- /home/u/.steam/debian-installation/steamrt64/reaper SteamLaunch AppId=698780 -- '/home/u/.steam/debian-installation/steamapps/common/SteamLinuxRuntime_4'/_v2-entry-point --verb=waitforexitandrun -- '/home/u/.steam/debian-installation/steamapps/common/Proton - Experimental'/proton waitforexitandrun  '/home/u/.steam/debian-installation/steamapps/common/Doki Doki Literature Club/DDLC.exe'", ProcID 75940 "#;

    #[test]
    fn a_game_ends_by_its_app_id_whatever_process_steam_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = log(dir.path());
        append(&l.path, &format!("{DDLC_ADDED}\n"));
        l.refresh(0);
        let running: Vec<_> = l.by_app.values().collect();
        assert_eq!(running.len(), 1);
        assert_eq!(
            running[0].image(),
            Some(PathBuf::from(
                "/home/u/.steam/debian-installation/steamapps/common/Doki Doki Literature Club/DDLC.exe"
            ))
        );
        append(&l.path, &format!("{DDLC_REMOVED}\n"));
        l.refresh(0);
        assert!(l.by_app.is_empty());
    }

    // Steam on Windows, 24-11-2026 and 04-12-2026: the game first, quoted when it
    // has arguments, bare when it has none.
    const WIN_ARGS: &str = r#"[2026-11-24 15:43:51] Game process added : AppID 252490 ""C:\Program Files (x86)\Steam\steamapps\common\Rust\rust.exe" -logfile "output_log.txt" -timestamps", ProcID 9700, IP 0.0.0.0:0"#;
    const WIN_BARE: &str = r#"[2026-12-04 16:17:01] Game process added : AppID 480 "C:\Users\u\Downloads\Bodycam\Binaries\Win64\Bodycam-Win64-Shipping.exe", ProcID 23880, IP 0.0.0.0:0"#;

    #[test]
    fn windows_lines_name_the_game_first() {
        for (line, exe) in [
            (
                WIN_ARGS,
                r"C:\Program Files (x86)\Steam\steamapps\common\Rust\rust.exe",
            ),
            (
                WIN_BARE,
                r"C:\Users\u\Downloads\Bodycam\Binaries\Win64\Bodycam-Win64-Shipping.exe",
            ),
        ] {
            let Some(Event::Added(session)) = parse_line(line) else {
                panic!("not parsed: {line}");
            };
            assert_eq!(session.image(), Some(PathBuf::from(exe)));
        }
    }

    #[test]
    fn parses_steam_lines() {
        let Some(Event::Added(session)) = parse_line(ADDED) else {
            panic!("added line not parsed");
        };
        assert_eq!(session.app_id, 4252986850);
        assert_eq!(
            session.image(),
            Some(PathBuf::from(
                "/home/u/.steam/debian-installation/steamapps/compatdata/2623485156/pfx/drive_c/Games/Cyberpunk 2077/bin/x64/Cyberpunk2077.exe"
            ))
        );
        assert_eq!(
            parse_line(REMOVED),
            Some(Event::Removed { app_id: 4252986850 })
        );
        assert_eq!(
            parse_line("[2026-11-03 13:50:25] Client version: 1792618285"),
            Some(Event::SteamStarted)
        );
        assert_eq!(parse_line("[2026-11-03 14:33:43] GameAction [AppID 1, ActionID 3] : LaunchApp changed task to CreatingProcess with \"\""), None);
        assert_eq!(parse_line("Game process added : AppID x"), None);
        assert_eq!(parse_line(""), None);
    }

    #[test]
    fn splits_like_a_shell() {
        assert_eq!(
            split_command(r#"a  'b c'/d "e f"  g"#),
            vec!["a", "b c/d", "e f", "g"]
        );
        assert_eq!(split_command("  "), Vec::<String>::new());
    }

    fn log(dir: &Path) -> LogFile {
        LogFile {
            path: dir.join("console_log.txt"),
            pipe: None,
            probed_at: None,
            inode: 0,
            offset: 0,
            partial: Vec::new(),
            by_app: HashMap::new(),
        }
    }

    fn append(path: &Path, text: &str) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn follows_a_session_and_a_steam_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = log(dir.path());
        let path = l.path.clone();
        append(&path, "[2026-11-03 13:50:25] Client version: 1\n");
        append(&path, &format!("{ADDED}\n"));
        l.refresh(0);
        assert_eq!(l.by_app.len(), 1);
        // A line still being written is held until its newline arrives.
        append(&path, &REMOVED[..40]);
        l.refresh(0);
        assert_eq!(l.by_app.len(), 1);
        append(&path, &format!("{}\n", &REMOVED[40..]));
        l.refresh(0);
        assert!(l.by_app.is_empty());
        // Steam died with the game up; its next start clears it.
        append(&path, &format!("{ADDED}\n"));
        l.refresh(0);
        assert_eq!(l.by_app.len(), 1);
        append(&path, "[2026-11-03 15:00:00] Client version: 1\n");
        l.refresh(0);
        assert!(l.by_app.is_empty());
    }

    #[cfg(unix)]
    fn mkfifo(p: &Path) {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_dead_steam_takes_its_games_with_it() {
        use std::os::unix::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("steam.pipe");
        mkfifo(&pipe);
        let mut l = log(dir.path());
        l.pipe = Some(pipe.clone());
        append(&l.path, &format!("{ADDED}\n"));
        l.refresh(0);
        // Steam alive: something reads the pipe, the game stays.
        let steam = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&pipe)
            .unwrap();
        l.forget_if_steam_died();
        assert_eq!(l.by_app.len(), 1);
        // Steam gone. The next probe waits its turn, then clears.
        drop(steam);
        l.forget_if_steam_died();
        assert_eq!(l.by_app.len(), 1);
        l.probed_at = None;
        l.forget_if_steam_died();
        assert!(l.by_app.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn finds_the_pipe_in_the_home_s_steam_folder() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::create_dir_all(h.join(".steam")).unwrap();
        std::fs::create_dir_all(h.join(".local/share/Steam")).unwrap();
        // Not there yet: nothing to probe.
        assert_eq!(pipe_of(&h.join(".local/share/Steam")), None);
        mkfifo(&h.join(".steam/steam.pipe"));
        let want = Some(h.join(".steam/steam.pipe"));
        assert_eq!(pipe_of(&h.join(".local/share/Steam")), want);
        assert_eq!(pipe_of(&h.join(".steam/steam")), want);
        // A regular file of that name is not a pipe.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join(".steam")).unwrap();
        std::fs::write(other.path().join(".steam/steam.pipe"), b"").unwrap();
        assert_eq!(pipe_of(&other.path().join(".steam/steam")), None);
        assert!(!nobody_listens(&other.path().join(".steam/steam.pipe")));
    }

    #[test]
    fn a_log_older_than_the_boot_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = log(dir.path());
        append(&l.path, &format!("{ADDED}\n"));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        l.refresh(now + 60);
        assert!(l.by_app.is_empty());
        l.refresh(0);
        // What came before the boot is not read again once Steam writes anew.
        assert!(l.by_app.is_empty());
    }

    #[test]
    fn a_truncated_log_is_read_from_the_top() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = log(dir.path());
        append(&l.path, &format!("{ADDED}\n{ADDED}\n"));
        l.refresh(0);
        std::fs::write(&l.path, "[2026-11-04 10:00:00] Client version: 2\n").unwrap();
        l.refresh(0);
        assert!(l.by_app.is_empty());
        append(&l.path, &format!("{ADDED}\n"));
        l.refresh(0);
        assert_eq!(l.by_app.len(), 1);
    }
}
