//! Detection: enumerating the user roots (phase 0, ADR 0020).
//!
//! Lists the root directories where games keep saves, per OS, derived from the
//! placeholders `pathexpand` already knows how to expand (`<winAppData>`,
//! `<winLocalAppDataLow>`, `<xdgData>` and the rest). It is the base of the
//! catalogue-free automatic scan: the signal-driven walk (phase 1 onwards) has to
//! cover THESE roots, not just `install_dir` plus `drive_c/users/steamuser`.
//!
//! Integration note: this module is phase 0's foundation and is not yet wired
//! into `detection::detect_all`. Walking the whole HOME for every unresolved slug
//! would be explosive IO, so the real wiring waits for phase 4 (attribution),
//! which ties loose candidates to games. All that is provided here is the list of
//! roots, deduplicated and filtered down to the ones that exist on the host.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::manifest::Os;
use crate::pathexpand::expand_path;

/// User-root templates per OS, using Ludusavi-style placeholders.
fn root_templates(os: Os) -> &'static [&'static str] {
    match os {
        Os::Windows => &[
            "<winAppData>",         // Roaming
            "<winLocalAppData>",    // Local
            "<winLocalAppDataLow>", // LocalLow: Unity Application.persistentDataPath
            "<winSavedGames>",
            "<home>/Documents",
            "<home>/Documents/My Games",
        ],
        Os::Linux => &[
            "<xdgData>",   // ~/.local/share
            "<xdgConfig>", // ~/.config
            "<home>/.local/state",
            "<home>/Documents",
            // Native, non-Proton games that write into a Windows-style "Saved
            // Games" inside HOME (cross-platform Unity and Unreal, several
            // indies). Without this, only Wine prefixes were looked at.
            "<home>/Saved Games",
        ],
        Os::Mac => &["<macAppSupport>", "<macPreferences>", "<home>/Documents"],
    }
}

/// The native user roots that exist on this host, deduplicated.
pub fn user_save_roots(os: Os) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for tmpl in root_templates(os) {
        for p in expand_path(tmpl, os) {
            if seen.insert(p.clone()) && p.is_dir() {
                out.push(p);
            }
        }
    }
    out
}

/// Extra roots only the deep scan walks (Linux): sandboxed gaming and emulators,
/// which the periodic tick skips because of the cost. Covers:
///
/// - Flatpak: per-app data in `~/.var/app/<id>/{config,data,.local/share,
///   .config}`, so Steam Deck, Flatpak Heroic, Lutris and Bottles, and the
///   EmuDeck and RetroDECK emulators.
/// - Snap: `~/snap/<app>/{common,current}/.local/share` and `/.config`.
/// - EmuDeck and RetroDECK: `~/Emulation/saves`, `~/Emulation/storage`, and the
///   copies on every other drive ([`internal_drive_roots`]).
///
/// All filtered down to the ones that exist; empty on anything but Linux.
pub fn deep_save_roots(os: Os) -> Vec<PathBuf> {
    if !matches!(os, Os::Linux) {
        return Vec::new();
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>| {
        if seen.insert(p.clone()) && p.is_dir() {
            out.push(p);
        }
    };

    // Flatpak: one entry per installed app id under ~/.var/app.
    if let Ok(entries) = std::fs::read_dir(home.join(".var/app")) {
        for app in entries.flatten().map(|e| e.path()) {
            for sub in ["config", "data", ".local/share", ".config"] {
                push(app.join(sub), &mut out, &mut seen);
            }
        }
    }

    // Snap: per-app data lives under ~/snap/<app>/{common,current}.
    if let Ok(entries) = std::fs::read_dir(home.join("snap")) {
        for app in entries.flatten().map(|e| e.path()) {
            for rev in ["common", "current"] {
                push(app.join(rev).join(".local/share"), &mut out, &mut seen);
                push(app.join(rev).join(".config"), &mut out, &mut seen);
            }
        }
    }

    // EmuDeck / RetroDECK conventional save roots, local and on every other
    // drive. The mount points come from `internal_drive_roots` so that a microSD
    // under `/run/media` is not the only other disk a save can be on.
    push(home.join("Emulation/saves"), &mut out, &mut seen);
    push(home.join("Emulation/storage"), &mut out, &mut seen);
    for vol in internal_drive_roots(os) {
        push(vol.join("Emulation/saves"), &mut out, &mut seen);
        push(vol.join("Emulation/storage"), &mut out, &mut seen);
    }

    out
}

/// The storefront roots that aren't Steam's, for the `<root>` placeholder: one
/// entry per row of [`pathexpand::NON_STEAM_STORE_ROOTS`], filtered to the ones
/// installed here.
///
/// Native only, and Windows-only in practice: no such launcher ships a Linux
/// or macOS build, and under Proton the same roots live inside the prefix,
/// where `pathexpand::expand_path_in_prefix_as_user` resolves them from the
/// same table.
pub fn other_store_roots(os: Os) -> Vec<PathBuf> {
    if !matches!(os, Os::Windows) {
        return Vec::new();
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for store in crate::pathexpand::NON_STEAM_STORE_ROOTS {
        // The env vars are the only way to `Program Files`, since `pathexpand`
        // carries no placeholder for it, because no save template needs one.
        for key in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = std::env::var_os(key) {
                candidates.push(PathBuf::from(base).join(store.program_files));
            }
        }
        if let Some(local) = store.local_appdata {
            for p in expand_path("<winLocalAppData>", os) {
                candidates.push(p.join(local));
            }
        }
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for p in candidates {
        if seen.insert(p.clone()) && p.is_dir() {
            out.push(p);
        }
    }
    out
}

/// Folders where people group unpacked programs. Both one level in and the
/// drive root itself get looked at.
const COLLECTION_DIRS: &[&str] = &["Emulators", "Emulation", "Emus", "Games", "Juegos", "ROMs"];

/// Where to look for programs installed by unpacking a folder rather than by
/// running an installer.
///
/// There are two: the root of each internal drive (`D:\RetroArch`) and one level
/// inside a collection folder (`D:\Emulators\RetroArch`). It returns the
/// directories to list, not the candidates: the caller decides which names count.
///
/// Deliberately bounded, and that is half the design: one listing per drive plus
/// one per collection, with nothing walked below. Sweeping a games disk would
/// read tens of thousands of directories to find a handful of hits, and every
/// scan's startup would pay for it.
///
/// Removable, optical and network drives are skipped: a disconnected share blocks
/// for seconds on every call, and the whole scan would feel that cost.
pub fn portable_install_roots(os: Os) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if seen.insert(p.clone()) && p.is_dir() {
            out.push(p);
        }
    };

    for drive in internal_drive_roots(os) {
        for dir in COLLECTION_DIRS {
            push(drive.join(dir), &mut out);
        }
        push(drive, &mut out);
    }
    out
}

/// Where people keep PC games they copied, unpacked or installed without a
/// launcher. `GOG Games` is where GOG's offline installers put them.
const GAME_COLLECTION_DIRS: &[&str] = &[
    "Games",
    "Juegos",
    "Jeux",
    "Spiele",
    "Giochi",
    "Jogos",
    "GOG Games",
];

/// Folders whose children may be games no launcher knows about: the root of
/// each internal drive and its games folders, the same folders in the home, and
/// Program Files on Windows. Like [`portable_install_roots`], only listed one
/// level deep by the caller, and network drives stay out.
pub fn game_install_roots(os: Os) -> Vec<PathBuf> {
    let drives = internal_drive_roots(os);
    let program_files: Vec<PathBuf> = if os == Os::Windows {
        ["ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect()
    } else {
        Vec::new()
    };
    game_install_roots_in(&drives, &expand_path("<home>", os), &program_files)
}

fn game_install_roots_in(drives: &[PathBuf], homes: &[PathBuf], extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf| {
        if seen.insert(p.clone()) && p.is_dir() {
            out.push(p);
        }
    };
    for base in drives.iter().chain(homes) {
        for dir in GAME_COLLECTION_DIRS {
            push(base.join(dir));
        }
    }
    for drive in drives {
        push(drive.clone());
    }
    for dir in extra {
        push(dir.clone());
    }
    out
}

/// A folder that holds many programs side by side (`D:\Games`, Program Files),
/// so never the install folder of any one of them.
pub fn is_games_collection(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    GAME_COLLECTION_DIRS
        .iter()
        .chain(COLLECTION_DIRS)
        .chain(&["Program Files", "Program Files (x86)"])
        .any(|c| c.eq_ignore_ascii_case(name))
}

/// The roots of this machine's internal drives.
///
/// On Windows those are the fixed drive letters. On Linux and macOS there are no
/// letters, so the usual mount points for secondary disks are taken, which is
/// where a second SSD or a Deck's microSD ends up.
#[cfg(windows)]
pub fn internal_drive_roots(_os: Os) -> Vec<PathBuf> {
    // `DRIVE_FIXED` does not sit next to the two functions that consume it; it
    // lives in `System::WindowsProgramming`. It compiles from either place, so the
    // mistake only shows up when building for Windows.
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        // `GetDriveTypeW` wants the root with a trailing slash, as null-terminated
        // en nulo: "D:\\\0".
        let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
        // SAFETY: `root` is valid null-terminated UTF-16 and lives for the whole
        // call.
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED {
            out.push(PathBuf::from(format!("{letter}:\\")));
        }
    }
    out
}

/// The non-Windows equivalent: the mount points where a secondary disk turns up.
/// `/media/<user>` and `/run/media/<user>` are what Linux desktops use (and the
/// Deck for its microSD); `/mnt` is the by-hand mount of long tradition;
/// `/var/mnt` is where the rpm-ostree distros put it, Bazzite and Silverblue and
/// the rest, `/var` being the writable half of an image-based system;
/// `/Volumes` is macOS's.
#[cfg(not(windows))]
pub fn internal_drive_roots(os: Os) -> Vec<PathBuf> {
    drive_roots_under(mount_containers(os).iter().map(Path::new))
}

#[cfg(not(windows))]
fn mount_containers(os: Os) -> &'static [&'static str] {
    match os {
        Os::Mac => &["/Volumes"],
        _ => &["/media", "/run/media", "/mnt", "/var/mnt"],
    }
}

/// `true` when `path` is missing because the drive it lives on is not connected
/// (a microSD in the other handheld, an external disk unplugged), as opposed to
/// a folder somebody deleted. The sync engine needs the difference: a deleted
/// save is restored, an absent drive is waited for. Treated as deleted, the
/// Deck's `/run/media/deck/<card>` sent a restore every hour that downloaded
/// the whole snapshot and then failed creating the mount point.
///
/// The rule looks at the nearest ancestor that does exist, `existing`, against
/// the mount container the path lives under:
///
/// - the container itself, or above it: nothing is mounted anywhere on the path.
///   Above it is the container missing outright, which is how `/run/media`
///   looks until the first drive of the boot is mounted (no SD card since boot).
/// - right under it (`/run/media/deck`, `/mnt/games`) and not a mounted
///   filesystem: the drive is gone.
/// - two levels under it, empty, and nothing mounted on the way: the mount point
///   an unmounted drive left behind (`/run/media/deck/<card>`).
///
/// A drive that is mounted and simply lacks the folder answers `false`, and so
/// does anything outside the containers or deeper in them.
#[cfg(not(windows))]
pub fn volume_offline(path: &Path) -> bool {
    let folder = crate::gamefiles::folder_of(path);
    volume_offline_under(&folder, mount_containers(Os::current()), is_mount_point)
}

/// A mounted drive has its own device; an empty folder left where one was
/// mounted shares its parent's. A folder that cannot be read counts as mounted,
/// so a doubt restores as it always did instead of waiting for ever.
#[cfg(not(windows))]
fn is_mount_point(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    match (dir.metadata(), dir.parent().map(Path::metadata)) {
        (Ok(here), Some(Ok(up))) => here.dev() != up.dev(),
        _ => true,
    }
}

#[cfg(not(windows))]
fn volume_offline_under(path: &Path, containers: &[&str], mounted: impl Fn(&Path) -> bool) -> bool {
    if path.symlink_metadata().is_ok() {
        return false;
    }
    let Some(container) = containers
        .iter()
        .map(Path::new)
        .find(|c| path.starts_with(c))
    else {
        return false;
    };
    let Some(existing) = path.ancestors().skip(1).find(|a| a.exists()) else {
        return false;
    };
    let Ok(below) = existing.strip_prefix(container) else {
        return true;
    };
    match below.components().count() {
        0 => true,
        1 => !mounted(existing),
        2 => {
            let empty = std::fs::read_dir(existing).is_ok_and(|mut d| d.next().is_none());
            empty && !existing.ancestors().take(2).any(&mounted)
        }
        _ => false,
    }
}

/// Windows: the drive letter is not there (`E:\` with the USB disk unplugged).
/// Network shares are left alone: probing a dead one can block for seconds.
#[cfg(windows)]
pub fn volume_offline(path: &Path) -> bool {
    use std::path::{Component, Prefix};

    if path.exists() {
        return false;
    }
    match path.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                !Path::new(&format!("{}:\\", letter as char)).exists()
            }
            _ => false,
        },
        _ => false,
    }
}

// ---- disks that are not this system's own

/// A disk this system does not own: a network share, or a disk with a whole
/// other system on it (the other half of a dual boot, a Linux machine mounted
/// over sshfs as `Z:`). A save folder there is usually another machine's own,
/// seen through its disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForeignDisk {
    Network,
    OtherSystem,
}

impl ForeignDisk {
    pub fn describe(self) -> &'static str {
        match self {
            ForeignDisk::Network => "a network share",
            ForeignDisk::OtherSystem => "a disk with another system on it",
        }
    }
}

/// Which kind of foreign disk `path` sits on; `None` for this system's own.
#[cfg(windows)]
pub fn foreign_disk(path: &Path) -> Option<ForeignDisk> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;

    let letter = match path.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(l) | Prefix::VerbatimDisk(l) => l as char,
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => return Some(ForeignDisk::Network),
            _ => return None,
        },
        _ => return None,
    };
    let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
    // SAFETY: `root` is valid null-terminated UTF-16 and lives for the whole
    // call. The drive type comes from the mapping, a dead share does not block.
    if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
        return Some(ForeignDisk::Network);
    }
    let drive = PathBuf::from(format!("{letter}:\\"));
    crate::ai_triage::explore::looks_like_other_system(
        &drive,
        crate::ai_triage::features::host_os_kind(),
    )
    .then_some(ForeignDisk::OtherSystem)
}

#[cfg(not(windows))]
pub fn foreign_disk(path: &Path) -> Option<ForeignDisk> {
    let path = crate::gamefiles::folder_of(path);
    let path = path.canonicalize().unwrap_or_else(|_| path.into_owned());
    let (mount_point, fstype) = mount_of(&path)?;
    if is_network_fs(&fstype) {
        return Some(ForeignDisk::Network);
    }
    (mount_point != Path::new("/")
        && crate::ai_triage::explore::looks_like_other_system(
            &mount_point,
            crate::ai_triage::features::host_os_kind(),
        ))
    .then_some(ForeignDisk::OtherSystem)
}

#[cfg(target_os = "linux")]
fn mount_of(path: &Path) -> Option<(PathBuf, String)> {
    let table = std::fs::read_to_string("/proc/self/mounts").ok()?;
    mount_in_table(path, &table)
}

/// macOS has no `/proc`; `mount` prints `//me@nas/share on /Volumes/share (smbfs, ...)`.
#[cfg(target_os = "macos")]
fn mount_of(path: &Path) -> Option<(PathBuf, String)> {
    let out = std::process::Command::new("/sbin/mount").output().ok()?;
    mount_in_bsd_listing(path, &String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn mount_of(_path: &Path) -> Option<(PathBuf, String)> {
    None
}

/// The mount `path` lives on in a `/proc/self/mounts` table: the longest mount
/// point that contains it. The table writes a space in a mount point as `\040`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn mount_in_table(path: &Path, table: &str) -> Option<(PathBuf, String)> {
    table
        .lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let _device = cols.next()?;
            let point = PathBuf::from(unescape_mount(cols.next()?));
            let fstype = cols.next()?.to_string();
            Some((point, fstype))
        })
        .filter(|(point, _)| path.starts_with(point))
        .max_by_key(|(point, _)| point.components().count())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mount_in_bsd_listing(path: &Path, listing: &str) -> Option<(PathBuf, String)> {
    listing
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(" on ")?;
            let (point, attrs) = rest.rsplit_once(" (")?;
            let fstype = attrs.split([',', ')']).next()?.trim().to_string();
            Some((PathBuf::from(point), fstype))
        })
        .filter(|(point, _)| path.starts_with(point))
        .max_by_key(|(point, _)| point.components().count())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn unescape_mount(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            let digit = |k: usize| u32::from(bytes[i + k] - b'0');
            out.push((digit(1) * 64 + digit(2) * 8 + digit(3)) as u8);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// File systems that live on another machine. `fuse.gvfsd-fuse` is GNOME's
/// bridge to smb and sftp shares (and to phones, which are not this disk either).
#[cfg_attr(windows, allow(dead_code))]
fn is_network_fs(fstype: &str) -> bool {
    const NETWORK: &[&str] = &[
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "afpfs",
        "webdav",
        "davfs",
        "9p",
        "ceph",
        "glusterfs",
        "afs",
        "ncpfs",
        "fuse.sshfs",
        "sshfs",
        "fuse.rclone",
        "fuse.s3fs",
        "fuse.gvfsd-fuse",
        "fuse.glusterfs",
        "fuse.davfs2",
    ];
    NETWORK.contains(&fstype)
}

/// The two levels below each container, which is the rule the function above is
/// made of. It takes the containers so a test can hand it a temporary tree
/// instead of the machine's own mount points.
#[cfg(not(windows))]
fn drive_roots_under<'a>(containers: impl Iterator<Item = &'a Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if seen.insert(p.clone()) && p.is_dir() {
            out.push(p);
        }
    };

    for container in containers {
        let Ok(entries) = std::fs::read_dir(container) else {
            continue;
        };
        for entry in entries.flatten().map(|e| e.path()) {
            if !entry.is_dir() {
                continue;
            }
            // `/media/<user>/<volume>` and `/media/<volume>` coexist depending
            // on the distro, so both levels are taken. Both, and not whichever
            // of the two has subdirectories: a disk mounted by hand at
            // `/mnt/games` with an `Emulation/` inside it used to come back as
            // `/mnt/games/Emulation` alone, and every caller then looked for
            // `Emulation/saves` one level too deep. A root that leads nowhere
            // costs each caller one `stat`.
            push(entry.clone(), &mut out);
            let Ok(children) = std::fs::read_dir(&entry) else {
                continue;
            };
            for child in children.flatten().map(|e| e.path()) {
                if child.is_dir() {
                    push(child, &mut out);
                }
            }
        }
    }
    out
}

/// Real Windows user names inside a Wine or Proton prefix.
///
/// Lists the directories under `drive_c/users/` that are real users: Proton uses
/// `steamuser`, while generic prefixes (`wine`, PlayOnLinux, `.desktop`
/// launchers) use the host login (`$USER`). Excludes `Public`, which is not a
/// user profile, and non-directory entries. Empty when the prefix does not exist
/// or has no `drive_c/users/`.
pub fn prefix_windows_users(prefix: &Path) -> Vec<String> {
    let users_dir = prefix.join("drive_c/users");
    let entries = match std::fs::read_dir(&users_dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.eq_ignore_ascii_case("Public") {
            continue;
        }
        out.push(name);
    }
    out
}

/// The per-user subdirectories inside a Wine or Proton prefix where saves land,
/// for every real user of the prefix. Same Windows naming as
/// `pathexpand::expand_placeholder_in_prefix`. `prefix` points at the directory
/// that directly contains `drive_c/`.
pub fn prefix_user_roots(prefix: &Path) -> Vec<PathBuf> {
    prefix_windows_users(prefix)
        .iter()
        .flat_map(|user| prefix_user_roots_for(prefix, user))
        .collect()
}

/// Subdirectorios de save de un usuario Windows concreto dentro de un prefijo.
pub fn prefix_user_roots_for(prefix: &Path, user: &str) -> Vec<PathBuf> {
    let userhome = prefix.join("drive_c/users").join(user);
    [
        "AppData/Roaming",
        "AppData/Local",
        "AppData/LocalLow",
        "Documents",
        "Saved Games",
    ]
    .iter()
    .map(|sub| userhome.join(sub))
    .filter(|p| p.is_dir())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn volume_offline_tells_a_missing_drive_from_a_missing_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let media = tmp.path().join("media");
        let user = media.join("deck");
        std::fs::create_dir_all(&user).unwrap();
        let containers = [media.to_str().unwrap()];
        let card = user.join("41b8a2a9");
        // A temp dir has no mounts of its own: the card's folder plays one.
        let mounted = |p: &Path| p == card;
        let offline = |p: &Path| volume_offline_under(p, &containers, mounted);

        // The card is not mounted: nothing under the user's folder.
        let on_card = card.join("steamapps/common/Oceanhorn/SaveFiles");
        assert!(offline(&on_card));

        // Nothing mounted this boot: not even the container is there.
        std::fs::remove_dir_all(&media).unwrap();
        assert!(offline(&on_card));
        std::fs::create_dir_all(&user).unwrap();

        // The card went to the other handheld and left its empty mount point.
        std::fs::create_dir(&card).unwrap();
        let unmounted = |p: &Path| volume_offline_under(p, &containers, |_| false);
        assert!(unmounted(&on_card));
        // Mounted, but empty: the folder was deleted, restore it.
        assert!(!offline(&on_card));

        // Mounted drive, deleted game folder: restore it, don't wait.
        let steamapps = card.join("steamapps");
        std::fs::create_dir_all(&steamapps).unwrap();
        assert!(!offline(&steamapps.join("common/Oceanhorn/SaveFiles")));

        // Outside every container a missing folder is just missing.
        assert!(!offline(&tmp.path().join("home/deck/.config/Game/saves")));

        // A folder that exists is never offline.
        assert!(!offline(&steamapps));
    }

    #[test]
    fn templates_non_empty_per_os() {
        for os in [Os::Windows, Os::Linux, Os::Mac] {
            assert!(!root_templates(os).is_empty());
        }
    }

    #[test]
    fn user_save_roots_runs_and_dedups() {
        // No panics; result is deduplicated (existence depends on host).
        let roots = user_save_roots(Os::current());
        let mut seen = HashSet::new();
        for r in &roots {
            assert!(seen.insert(r.clone()), "duplicate root: {r:?}");
        }
    }

    #[test]
    fn prefix_user_roots_filters_missing() {
        // A bogus prefix has none of the steamuser subdirs.
        let roots = prefix_user_roots(Path::new("/nonexistent/prefix/pfx"));
        assert!(roots.is_empty());
    }

    /// The disk itself is a root, not only the folders inside it. Both layouts
    /// a distro can mount with are in the same tree here: `<container>/<volume>`
    /// and `<container>/<user>/<volume>`, and a caller that joins
    /// `Emulation/saves` has to reach it in either.
    #[cfg(not(windows))]
    #[test]
    fn a_mounted_disk_is_a_root_even_when_it_has_folders_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let mnt = tmp.path().join("mnt");
        std::fs::create_dir_all(mnt.join("games/Emulation/saves")).unwrap();
        let media = tmp.path().join("media");
        std::fs::create_dir_all(media.join("insider/SD/Emulation/saves")).unwrap();

        let roots = drive_roots_under([mnt.as_path(), media.as_path()].into_iter());

        assert!(
            roots.contains(&mnt.join("games")),
            "the disk mounted by hand is missing, got {roots:?}"
        );
        assert!(
            roots.contains(&media.join("insider/SD")),
            "the volume under the user directory is missing, got {roots:?}"
        );
        // And every one of them exactly once.
        let mut seen = HashSet::new();
        for r in &roots {
            assert!(seen.insert(r.clone()), "duplicate root: {r:?}");
        }
    }

    #[test]
    fn game_roots_are_the_games_folders_that_exist() {
        let tmp = tempfile::tempdir().unwrap();
        let drive = tmp.path().join("d");
        let home = tmp.path().join("home");
        let pf = tmp.path().join("Program Files");
        std::fs::create_dir_all(drive.join("Games")).unwrap();
        std::fs::create_dir_all(drive.join("Juegos")).unwrap();
        std::fs::create_dir_all(home.join("GOG Games")).unwrap();
        std::fs::create_dir_all(&pf).unwrap();

        let roots = game_install_roots_in(
            std::slice::from_ref(&drive),
            std::slice::from_ref(&home),
            &[pf.clone(), pf.clone()],
        );

        assert_eq!(
            roots,
            vec![
                drive.join("Games"),
                drive.join("Juegos"),
                home.join("GOG Games"),
                drive,
                pf
            ]
        );
    }

    #[test]
    fn a_games_folder_is_a_collection_and_a_game_folder_is_not() {
        assert!(is_games_collection(Path::new("D:/Games")));
        assert!(is_games_collection(Path::new("/home/u/GOG Games")));
        assert!(is_games_collection(Path::new("C:/Program Files (x86)")));
        assert!(!is_games_collection(Path::new("D:/Games/Hades")));
    }

    #[test]
    fn a_folder_belongs_to_the_deepest_mount_that_holds_it() {
        let table = "\
/dev/nvme0n1p8 / ext4 rw 0 0
/dev/nvme0n1p3 /mnt/Windows\\040Disk ntfs3 rw 0 0
laptop:/home /mnt/laptop fuse.sshfs rw 0 0
nas:/games /mnt/laptop/nas nfs4 rw 0 0
";
        let on = |p: &str| mount_in_table(Path::new(p), table);
        assert_eq!(
            on("/mnt/Windows Disk/SteamLibrary/steamapps/common/KSP/saves"),
            Some((PathBuf::from("/mnt/Windows Disk"), "ntfs3".to_string()))
        );
        assert_eq!(on("/mnt/laptop/nas/x").unwrap().1, "nfs4");
        assert_eq!(on("/mnt/laptop/x").unwrap().1, "fuse.sshfs");
        assert_eq!(on("/home/u/.local/share").unwrap().0, PathBuf::from("/"));
        // `/mnt/laptopx` is not under `/mnt/laptop`.
        assert_eq!(on("/mnt/laptopx/y").unwrap().1, "ext4");
    }

    #[test]
    fn the_mac_mount_listing_reads_the_same_way() {
        let listing = "\
/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)
//me@nas._smb._tcp.local/games on /Volumes/games (smbfs, nodev, nosuid, mounted by me)
/dev/disk5s2 on /Volumes/BOOTCAMP (ntfs, local, read-only, noowners)
";
        let on = |p: &str| mount_in_bsd_listing(Path::new(p), listing).unwrap().1;
        assert_eq!(on("/Volumes/games/Steam/saves"), "smbfs");
        assert_eq!(on("/Volumes/BOOTCAMP/Users"), "ntfs");
        assert_eq!(on("/Users/me/Library"), "apfs");
        assert!(is_network_fs("smbfs") && is_network_fs("fuse.sshfs") && is_network_fs("nfs4"));
        assert!(!is_network_fs("ntfs3") && !is_network_fs("ext4") && !is_network_fs("fuseblk"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_own_disk_is_not_foreign() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(foreign_disk(tmp.path()), None);
    }
}
