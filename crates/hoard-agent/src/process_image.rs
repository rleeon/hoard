//! The name and executable a process should be judged by.
//!
//! Under Wine and Proton the kernel's answer describes Wine, not the game:
//! `/proc/<pid>/exe` is the loader (`.../lib/wine/i386-unix/wine64-preloader`)
//! for every program in the prefix, and the name is the `.exe` cut to 15
//! characters (`HoardDiagGame.e`). [`crate::correlation::is_game_like`] vetoes
//! the loader, so every Proton game was invisible to the identity, open-handle
//! and correlation matchers and to the emulator picker; checked on 25-11-2026
//! with Proton Experimental, where a running game came out `is_game_like=false`.
//!
//! Wine maps the program's image from its file, at least the header page, so
//! `/proc/<pid>/maps` names the real `.exe` by its Unix path, whatever drive
//! Windows sees it on: Doki Doki Literature Club under Proton Experimental shows
//! `.../steamapps/common/Doki Doki Literature Club/lib/windows-i686/DDLC.exe`,
//! and Wine's own `services.exe` the copy inside Proton (02-12-2026). Only the
//! paths are read: not the process's memory, command line or environment, which
//! `EXPLAINING.md` promises Hoard never reads. When nothing fits, the process
//! keeps the kernel's name and exe, which is exactly the behaviour before this
//! existed.
//!
//! On Linux the name is also cut to 15 bytes for every process, Wine or not;
//! [`untruncated`] gives it back from the executable's file name.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use sysinfo::{Pid, Process};

pub struct Image<'a> {
    name: Cow<'a, str>,
    exe: Option<Cow<'a, Path>>,
}

impl<'a> Image<'a> {
    pub fn of(pid: Pid, proc: &'a Process) -> Self {
        if let Some((name, exe)) = wine_image(pid, proc) {
            return Self {
                name: Cow::Owned(name),
                exe: Some(Cow::Owned(exe)),
            };
        }
        Self {
            name: untruncated(proc.name().to_string_lossy(), proc.exe()),
            exe: proc.exe().map(Cow::Borrowed),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn exe(&self) -> Option<&Path> {
        self.exe.as_deref()
    }
}

/// The longest name Linux keeps for a process: `TASK_COMM_LEN` (16) less the
/// NUL. Android shares the kernel and the limit.
pub const COMM_MAX: usize = 15;

/// Linux keeps only [`COMM_MAX`] bytes of a process's name, so
/// `hollow_knight.x86_64` runs as `hollow_knight.x` and no configured name or
/// catalogue entry longer than that could ever match it by name. When the cut
/// name is the start of the executable's own file name, that file name is the
/// whole one. A script keeps its name: its executable is the interpreter.
fn untruncated<'a>(name: Cow<'a, str>, exe: Option<&Path>) -> Cow<'a, str> {
    if !cfg!(any(target_os = "linux", target_os = "android")) || name.len() != COMM_MAX {
        return name;
    }
    match exe.and_then(|e| e.file_name()).and_then(|n| n.to_str()) {
        Some(base) if base.len() > COMM_MAX && base.starts_with(name.as_ref()) => {
            Cow::Owned(base.to_string())
        }
        _ => name,
    }
}

/// The same name the way Linux would have cut it, for lookups in what was
/// stored before [`Image`] undid the cut (a process picked from the list, a
/// learned correlation). `None` when it was never cut.
pub fn comm_cut(name: &str) -> Option<&str> {
    if !cfg!(any(target_os = "linux", target_os = "android")) || name.len() <= COMM_MAX {
        return None;
    }
    name.get(..COMM_MAX)
}

/// Wine's loaders across versions: the preloaders of the classic layout and the
/// bare `wine` of the WoW64 one (Proton Experimental ships both).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_wine_loader(exe: &Path) -> bool {
    exe.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| matches!(n, "wine" | "wine64" | "wine-preloader" | "wine64-preloader"))
}

#[cfg(target_os = "linux")]
fn wine_image(pid: Pid, proc: &Process) -> Option<(String, PathBuf)> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    enum Seen {
        Found((String, PathBuf)),
        /// Nothing fit, under this name. Wine renames a process once its image
        /// is mapped, so a new name is worth another look at once.
        Missed {
            comm: String,
            at: Instant,
        },
    }
    const RETRY_MISSED: Duration = Duration::from_secs(30);
    // By PID and start time (a PID comes back, the pair does not). The image
    // doesn't change while the process lives, and reading the maps locks the
    // game's memory map for a moment (0.6 ms for the 1,563 lines of Doki Doki's),
    // so a process is read once. Linux lists every thread too, and with Doki Doki
    // and Steam open 15 of Wine's service threads (`wine_sechost_se`) fit nothing:
    // they wait their turn instead of costing 9 ms every poll.
    static SEEN: OnceLock<Mutex<HashMap<(Pid, u64), Seen>>> = OnceLock::new();

    if !is_wine_loader(proc.exe()?) {
        return None;
    }
    let key = (pid, proc.start_time());
    let comm = proc.name().to_string_lossy();
    let seen = SEEN.get_or_init(Default::default);
    match seen.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        Some(Seen::Found(hit)) => return Some(hit.clone()),
        Some(Seen::Missed { comm: c, at }) if *c == comm && at.elapsed() < RETRY_MISSED => {
            return None;
        }
        _ => {}
    }
    let image = std::fs::read(format!("/proc/{pid}/maps"))
        .ok()
        .and_then(|maps| image_in_maps(&String::from_utf8_lossy(&maps), &comm));
    let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() >= 4096 {
        seen.clear();
    }
    let entry = match &image {
        Some(found) => Seen::Found(found.clone()),
        None => Seen::Missed {
            comm: comm.into_owned(),
            at: Instant::now(),
        },
    };
    seen.insert(key, entry);
    image
}

// Wine runs on macOS too, but neither the loader names nor `/proc` hold there.
#[cfg(not(target_os = "linux"))]
fn wine_image(_pid: Pid, _proc: &Process) -> Option<(String, PathBuf)> {
    None
}

/// The program among the files a Wine process has mapped: the one named like
/// the process (Wine names it after the image, and Linux cuts that to 15
/// bytes), else the only `.exe`. A driver host maps `ntoskrnl.exe` next to its
/// own `winedevice.exe`, so two `.exe` with neither named like the process give
/// nothing rather than a guess. Right after the start, before Wine renames the
/// process, its name is the loader's, and the loader is never the answer.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn image_in_maps(maps: &str, comm: &str) -> Option<(String, PathBuf)> {
    let comm = comm.to_lowercase();
    let mut named: Vec<&str> = Vec::new();
    let mut exes: Vec<&str> = Vec::new();
    for line in maps.lines() {
        // `address perms offset dev inode   path`: only a file mapping has a
        // path, the fields before it hold no `/`, and the path may hold spaces.
        let Some(at) = line.find(" /") else {
            continue;
        };
        let path = &line[at + 1..];
        if path.ends_with(" (deleted)") || is_wine_loader(Path::new(path)) {
            continue;
        }
        let base = path.rsplit('/').next().unwrap_or_default().to_lowercase();
        let like_comm = base == comm || (comm.len() == COMM_MAX && base.starts_with(&comm));
        if like_comm && !named.contains(&path) {
            named.push(path);
        }
        if base.ends_with(".exe") && !exes.contains(&path) {
            exes.push(path);
        }
    }
    let path = match (named.as_slice(), exes.as_slice()) {
        ([one], _) | (_, [one]) => PathBuf::from(one),
        _ => return None,
    };
    let name = path.file_name()?.to_str()?.to_string();
    Some((name, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_cut_name_takes_the_executable_s_whole_name() {
        let exe = Path::new("/home/u/Games/Hollow Knight/hollow_knight.x86_64");
        assert_eq!(
            untruncated("hollow_knight.x".into(), Some(exe)),
            "hollow_knight.x86_64"
        );
        // A name that was not cut, or that the executable does not continue,
        // stays: a script's executable is its interpreter.
        assert_eq!(
            untruncated("hollow_knight".into(), Some(exe)),
            "hollow_knight"
        );
        let py = Path::new("/usr/bin/python3.12");
        assert_eq!(
            untruncated("my_long_game_sc".into(), Some(py)),
            "my_long_game_sc"
        );
        assert_eq!(
            untruncated("hollow_knight.x".into(), None),
            "hollow_knight.x"
        );
        // The cut a stored name would carry.
        assert_eq!(comm_cut("hollow_knight.x86_64"), Some("hollow_knight.x"));
        assert_eq!(comm_cut("hollow_knight.x"), None);
    }

    #[test]
    fn loader_names() {
        for n in ["wine", "wine64", "wine-preloader", "wine64-preloader"] {
            assert!(
                is_wine_loader(&Path::new("/opt/proton/files/bin").join(n)),
                "{n}"
            );
        }
        for n in ["wineserver", "winedevice.exe", "game.exe", "wine-tkg"] {
            assert!(!is_wine_loader(&Path::new("/usr/bin").join(n)), "{n}");
        }
    }

    // Lines from `/proc/<pid>/maps` under Proton Experimental, 02-12-2026, with
    // the home folder shortened.
    const DDLC_MAPS: &str = "\
00400000-00401000 r-xp 00000000 103:02 9839070                           /home/u/.steam/debian-installation/steamapps/common/Doki Doki Literature Club/lib/windows-i686/DDLC.exe
7bf10000-7bf87000 r-xp 00000000 103:02 9835921                           /home/u/.steam/debian-installation/steamapps/common/Proton - Experimental/files/lib/wine/i386-windows/ntdll.dll
7d400000-7d402000 r-xp 00001000 103:02 42418                             /home/u/.steam/debian-installation/steamapps/common/Proton - Experimental/files/lib/wine/i386-unix/wine-preloader
7ebce000-7ed26000 rw-p 00000000 00:00 0                                  [heap]
";
    const WINEDEVICE_MAPS: &str = "\
140000000-140001000 r--p 00000000 103:02 9837978                         /home/u/.steam/debian-installation/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-windows/winedevice.exe
140001000-140003000 r-xp 00001000 103:02 9837978                         /home/u/.steam/debian-installation/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-windows/winedevice.exe
6fffffa50000-6fffffa51000 r--p 00000000 103:02 9837951                   /home/u/.steam/debian-installation/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-windows/ntoskrnl.exe
";

    #[test]
    fn the_image_is_the_mapped_file_named_like_the_process() {
        let (name, exe) = image_in_maps(DDLC_MAPS, "DDLC.exe").unwrap();
        assert_eq!(name, "DDLC.exe");
        assert_eq!(
            exe,
            PathBuf::from("/home/u/.steam/debian-installation/steamapps/common/Doki Doki Literature Club/lib/windows-i686/DDLC.exe")
        );
        // Two `.exe` mapped: the process's name picks its own.
        let (name, _) = image_in_maps(WINEDEVICE_MAPS, "winedevice.exe").unwrap();
        assert_eq!(name, "winedevice.exe");
        // A name Linux cut, and a case Windows doesn't care about.
        let cut = DDLC_MAPS.replace("DDLC.exe", "DokiDokiLiteratureClub.exe");
        let (name, _) = image_in_maps(&cut, "dokidokiliterat").unwrap();
        assert_eq!(name, "DokiDokiLiteratureClub.exe");
        let (name, _) = image_in_maps(DDLC_MAPS, "ddlc.exe").unwrap();
        assert_eq!(name, "DDLC.exe");
    }

    #[test]
    fn a_process_renamed_or_not_yet_named_still_finds_a_lone_exe() {
        // A game that renamed its main thread, or a process caught before Wine
        // named it: the loader is never the answer, the only `.exe` is.
        for comm in ["RenderThread", "wine-preloader"] {
            let (name, _) = image_in_maps(DDLC_MAPS, comm).unwrap();
            assert_eq!(name, "DDLC.exe", "{comm}");
        }
        // Two `.exe` and neither named like the process: no guess.
        assert_eq!(image_in_maps(WINEDEVICE_MAPS, "wine64-preloader"), None);
        // Nothing mapped from a file, or the image deleted under it.
        assert_eq!(
            image_in_maps("7ebce000-7ed26000 rw-p 00000000 00:00 0  [heap]\n", "x.exe"),
            None
        );
        let gone = DDLC_MAPS.replace("DDLC.exe\n", "DDLC.exe (deleted)\n");
        assert_eq!(image_in_maps(&gone, "DDLC.exe"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_that_is_not_wine_keeps_the_kernel_s_answer() {
        let mut sys = sysinfo::System::new();
        let me = sysinfo::get_current_pid().unwrap();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[me]), true);
        let proc = sys.process(me).unwrap();
        let image = Image::of(me, proc);
        assert_eq!(image.exe(), proc.exe());
    }
}
