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
//! and Wine's own `services.exe` the copy inside Proton (02-12-2026). macOS has
//! no `/proc`, but its kernel gives the same list (`proc_pidinfo`, what `lsof`
//! shows as a process's `txt` files), so Wine's ports there (a bottle's
//! `drive_c` under `~/Library`) go the same way. Only the paths are read: not the
//! process's memory, command line or environment, which `EXPLAINING.md` promises
//! Hoard never reads. When nothing fits, the process keeps the kernel's name and
//! exe, which is exactly the behaviour before this existed.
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
/// bare `wine` of the WoW64 one (Proton Experimental ships both), and the
/// `wineloader` of CrossOver's own builds on macOS.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn is_wine_loader(exe: &Path) -> bool {
    exe.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        matches!(
            n,
            "wine" | "wine64" | "wine-preloader" | "wine64-preloader" | "wineloader"
        )
    })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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
    let image = mapped_image(pid, &comm);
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

#[cfg(target_os = "linux")]
fn mapped_image(pid: Pid, comm: &str) -> Option<(String, PathBuf)> {
    let maps = std::fs::read(format!("/proc/{pid}/maps")).ok()?;
    image_in_maps(&String::from_utf8_lossy(&maps), comm)
}

#[cfg(target_os = "macos")]
fn mapped_image(pid: Pid, comm: &str) -> Option<(String, PathBuf)> {
    let paths = macos::mapped_files(pid.as_u32() as libc::c_int);
    image_among(paths.iter().map(String::as_str), comm)
}

// Windows runs the programs itself, with no loader in between.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn wine_image(_pid: Pid, _proc: &Process) -> Option<(String, PathBuf)> {
    None
}

/// [`image_among`] the files `/proc/<pid>/maps` lists.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn image_in_maps(maps: &str, comm: &str) -> Option<(String, PathBuf)> {
    // `address perms offset dev inode   path`: only a file mapping has a path,
    // the fields before it hold no `/`, and the path may hold spaces.
    let paths = maps.lines().filter_map(|line| {
        let path = &line[line.find(" /")? + 1..];
        (!path.ends_with(" (deleted)")).then_some(path)
    });
    image_among(paths, comm)
}

/// The program among the files a Wine process has mapped: the one named like
/// the process (Wine names it after the image, and Linux cuts that to 15
/// bytes), else the only `.exe`. A driver host maps `ntoskrnl.exe` next to its
/// own `winedevice.exe`, so two `.exe` with neither named like the process give
/// nothing rather than a guess. Right after the start, before Wine renames the
/// process, its name is the loader's, and the loader is never the answer.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn image_among<'p>(paths: impl Iterator<Item = &'p str>, comm: &str) -> Option<(String, PathBuf)> {
    let comm = comm.to_lowercase();
    let mut named: Vec<&str> = Vec::new();
    let mut exes: Vec<&str> = Vec::new();
    for path in paths {
        if is_wine_loader(Path::new(path)) {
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

/// The files a process has mapped, from the kernel's region info: the region at
/// or after an address, its path, then on from its end, the walk `lsof` does for
/// a process's `txt` files. A process of the same user needs no extra rights.
#[cfg(target_os = "macos")]
mod macos {
    /// `PROC_PIDREGIONPATHINFO` in `<sys/proc_info.h>`. `libc` has the path half
    /// of the answer (`vnode_info_path`), not this flavour nor the region half.
    const PROC_PIDREGIONPATHINFO: libc::c_int = 8;

    #[repr(C)]
    struct RegionInfo {
        protection: u32,
        max_protection: u32,
        inheritance: u32,
        flags: u32,
        offset: u64,
        behavior: u32,
        user_wired_count: u32,
        user_tag: u32,
        pages_resident: u32,
        pages_shared_now_private: u32,
        pages_swapped_out: u32,
        pages_dirtied: u32,
        ref_count: u32,
        shadow_depth: u32,
        share_mode: u32,
        private_pages_resident: u32,
        shared_pages_resident: u32,
        obj_id: u32,
        depth: u32,
        address: u64,
        size: u64,
    }

    // `PROC_PIDREGIONINFO_SIZE`. A struct of another size gets an error or a
    // short answer from the kernel, and with it no paths, never wrong ones.
    const _: () = assert!(std::mem::size_of::<RegionInfo>() == 96);

    #[repr(C)]
    struct RegionWithPath {
        region: RegionInfo,
        file: libc::vnode_info_path,
    }

    /// A game maps a few thousand regions; past this the walk is going in circles.
    const MAX_REGIONS: usize = 65_536;

    pub(super) fn mapped_files(pid: libc::c_int) -> Vec<String> {
        let mut paths: Vec<String> = Vec::new();
        let size = std::mem::size_of::<RegionWithPath>() as libc::c_int;
        let mut address = 0u64;
        for _ in 0..MAX_REGIONS {
            // SAFETY: plain integers and arrays, for which all zeroes is a value.
            let mut info: RegionWithPath = unsafe { std::mem::zeroed() };
            // SAFETY: the kernel writes at most `size` bytes, the size of `info`.
            let got = unsafe {
                libc::proc_pidinfo(
                    pid,
                    PROC_PIDREGIONPATHINFO,
                    address,
                    (&mut info as *mut RegionWithPath).cast(),
                    size,
                )
            };
            // Nothing past the last region, a process gone, or one not ours.
            if got < size {
                break;
            }
            let bytes: Vec<u8> = info
                .file
                .vip_path
                .as_flattened()
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| c as u8)
                .collect();
            if !bytes.is_empty() {
                let path = String::from_utf8_lossy(&bytes).into_owned();
                if paths.last() != Some(&path) {
                    paths.push(path);
                }
            }
            let next = info.region.address.saturating_add(info.region.size);
            if next <= address {
                break;
            }
            address = next;
        }
        paths
    }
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
        let crossover =
            "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineloader";
        assert!(is_wine_loader(Path::new(crossover)));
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

    // What a game in a macOS Wine bottle maps (paths as the kernel gives them,
    // the user's folder shortened): the bottle's `.exe` and its DLLs, the
    // loader, and the system's own libraries.
    const BOTTLE_FILES: [&str; 5] = [
        "/Users/u/Library/Application Support/CrossOver/Bottles/Steam/drive_c/Program Files (x86)/Steam/steamapps/common/Balatro/Balatro.exe",
        "/Users/u/Library/Application Support/CrossOver/Bottles/Steam/drive_c/windows/system32/kernel32.dll",
        "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/x86_64-unix/wine64-preloader",
        "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineloader",
        "/usr/lib/dyld",
    ];

    #[test]
    fn a_bottle_on_macos_gives_its_exe_the_same_way() {
        // The kernel's name there is the loader's, so the lone `.exe` decides.
        for comm in ["wine64-preloader", "wineloader", "Balatro.exe"] {
            let (name, exe) = image_among(BOTTLE_FILES.into_iter(), comm).unwrap();
            assert_eq!(name, "Balatro.exe", "{comm}");
            assert_eq!(exe, PathBuf::from(BOTTLE_FILES[0]));
        }
        let no_exe = BOTTLE_FILES[1..].iter().copied();
        assert_eq!(image_among(no_exe, "wineloader"), None);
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
