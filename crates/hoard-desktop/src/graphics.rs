//! How WebKitGTK reaches the screen on Linux, decided before GTK starts.
//!
//! WebKitGTK hands every frame to the compositor as a GPU buffer (DMA-BUF). On
//! some driver and compositor pairs the compositor rejects it and drops the
//! connection; GDK prints `Error 71 (Protocol error) dispatching to Wayland
//! display` and calls `_exit(1)`, so the window shows up and is gone 165 ms
//! later. First report: 16-10-2026, a KONKR Pocket FIT (Snapdragon 8 Gen 3,
//! KDE on Wayland) on the SteamOS ARM port, fixed there by `GDK_BACKEND=x11`.
//! Nothing about it is ARM: the same message is the usual NVIDIA report.
//!
//! The AppImage used to hide it. Tauri's GTK hook exported `GDK_BACKEND=x11`
//! for years, and the copy the 1.2.2 build fetched has that line commented
//! out, so every AppImage went native Wayland without a change on our side.
//!
//! Forcing X11 on everyone would make machines that work today pay for the few
//! that don't (blurry text under fractional scaling, for one). So the default
//! stays native, and a GLib log writer waits for that one message: before
//! `_exit` runs it records a step down [`render`], and the next start applies
//! it. One failed launch, then the app opens for good. The step is kept for
//! the WebKit that earned it (see [`read_level`]). Deleting the
//! `render-fallback` file in the state dir goes back to native.
//!
//! NVIDIA is the other half (#105). Debian, Ubuntu and openSUSE build WebKit
//! with `disable-nvidia-dmabuf.patch`, which upstream refused (bug 262607):
//! when NVIDIA drives the display, WebKit drops the GPU and paints every frame
//! on the CPU. The AppImage bundles Ubuntu 22.04's 2.50.4, so it does the same
//! on any distro. Measured 03-12-2026 with a heavy page at 1280x800: 6 fps at
//! 100 % of a core from the AppImage, 19 fps from Ubuntu 26.04's 2.52.6. Two
//! variables skip the patch and keep the GPU, handing each frame over in shared
//! memory: 60 fps at 28 % ([`Gpu`]). If that path fails some other way than an
//! Error 71, `safety` takes the app off it.

use std::path::{Path, PathBuf};

mod safety;
pub(crate) use safety::{crash_counts, fail_over, gpu_path, restart_safe, watch_paint};

const FILE: &str = "render-fallback";
const TOP: u8 = 3;

/// The variables this module would set. If the user exported any of them, the
/// choice is theirs: nothing is applied and nothing is recorded.
const USER_VARS: [&str; 5] = [
    "GDK_BACKEND",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Render {
    x11: bool,
    no_dmabuf: bool,
    no_compositing: bool,
    gpu_shm: bool,
}

pub enum Choice {
    User,
    Safe(Render),
    Gamescope,
    Chosen {
        level: u8,
        render: Render,
        gpu: Gpu,
        webkit: String,
    },
}

/// What step `level` means on this machine. X11 comes first: it is what fixed
/// the first report and what the AppImage did all along. Without XWayland
/// there is no X11 to go to, so the first step is turning DMA-BUF off, which
/// paints through shared memory and costs CPU. Compositing off is the last
/// resort. The NVIDIA GPU path rides along until DMA-BUF goes off: on X11 it
/// still gave 43 fps from the AppImage and 143 from 2.52.
fn render(level: u8, xwayland: bool, gpu_shm: bool) -> Render {
    let no_dmabuf = level >= 2 || (level >= 1 && !xwayland);
    Render {
        x11: level >= 1 && xwayland,
        no_dmabuf,
        no_compositing: level >= 3,
        gpu_shm: gpu_shm && !no_dmabuf,
    }
}

/// The next level that changes something here, so a crash never buys a step
/// that would crash the same way.
fn next(level: u8, xwayland: bool, gpu_shm: bool) -> u8 {
    let now = render(level, xwayland, gpu_shm);
    (level + 1..=TOP)
        .find(|&l| render(l, xwayland, gpu_shm) != now)
        .unwrap_or(TOP)
}

/// The two GPU variables only ever go together: forcing the DMA-BUF renderer
/// alone left the page blank on X11 (`Failed to create GBM buffer: Invalid
/// argument`) with both 2.50 and 2.52.
fn vars(r: Render) -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    if r.x11 {
        v.push(("GDK_BACKEND", "x11"));
    }
    if r.no_dmabuf {
        v.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"));
    }
    if r.no_compositing {
        v.push(("WEBKIT_DISABLE_COMPOSITING_MODE", "1"));
    }
    if r.gpu_shm {
        v.push(("WEBKIT_FORCE_DMABUF_RENDERER", "1"));
        v.push(("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1"));
    }
    v
}

/// Only errno 71. A compositor that exits (logout, a KWin crash) gives
/// `Error 32 (Broken pipe)` on the same line, and that must not cost anyone
/// the native path. The number, not the text: `g_strerror` is translated.
fn is_protocol_error(message: &str) -> bool {
    message.starts_with("Error 71 ") && message.contains("Wayland display")
}

/// Inside gamescope, the Deck's game mode, where everything is shown through
/// its XWayland. Up to 1.2.1 the AppImage forced X11 and the app opened there;
/// 1.2.2 went native, and a tester's Deck stopped opening it in game mode
/// (Oct 2026). No ladder there: a failed start in game mode is a launch that
/// shows nothing at all, with no desktop to read why.
pub fn gamescope() -> bool {
    is_gamescope(
        std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some(),
        std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
    )
}

fn is_gamescope(socket: bool, desktop: Option<&str>) -> bool {
    socket || desktop.is_some_and(|d| d.to_ascii_lowercase().contains("gamescope"))
}

/// Where `--safe-graphics` lands: the first level that paints on the CPU, with
/// or without XWayland. The slow path, and the one that works everywhere.
const SAFE_LEVEL: u8 = 2;

/// Sets environment variables, so it must run before any thread exists.
pub fn prepare() -> Choice {
    let relaunches = safety::take_relaunches();
    let safe = safety::take_safe();
    if USER_VARS.iter().any(|v| std::env::var_os(v).is_some()) {
        return Choice::User;
    }
    let xwayland = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    if safe {
        let render = render(SAFE_LEVEL, xwayland, false);
        for (var, value) in vars(render) {
            put(var, value);
        }
        return Choice::Safe(render);
    }
    if xwayland && gamescope() {
        put("GDK_BACKEND", "x11");
        return Choice::Gamescope;
    }
    let gpu = Gpu::detect();
    let webkit = webkit_version();
    let path = hoard_agent::config::CliConfig::state_dir()
        .map(|d| d.join(FILE))
        .ok();
    let level = path.as_deref().map_or(0, |p| read_level(p, &webkit));
    if let Some(path) = &path {
        watch(path.clone(), level, xwayland, gpu.shm(), webkit.clone());
    }
    let render = render(level, xwayland, gpu.shm());
    for (var, value) in vars(render) {
        put(var, value);
    }
    safety::arm(safety::Active {
        path,
        level,
        xwayland,
        gpu_shm: render.gpu_shm,
        webkit: webkit.clone(),
        relaunches,
    });
    Choice::Chosen {
        level,
        render,
        gpu,
        webkit,
    }
}

// ---- NVIDIA behind the distro patch

/// Variables that steer which GPU or EGL vendor renders. With one of them set,
/// sysfs no longer says where WebKit paints, so the GPU path stays off; the
/// Error 71 ladder still works.
const GPU_VARS: [&str; 4] = [
    "WEBKIT_WEB_RENDER_DEVICE_FILE",
    "DRI_PRIME",
    "__NV_PRIME_RENDER_OFFLOAD",
    "__EGL_VENDOR_LIBRARY_FILENAMES",
];

/// Whether the GPU path applies, and why, for the startup log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gpu {
    nvidia: Nvidia,
    build: Build,
    user_var: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nvidia {
    /// The display is on another GPU, or NVIDIA runs nouveau. A hybrid laptop
    /// with the panel on the iGPU lands here, and the patch never fires for
    /// it: the RTX 2050 laptop of 03-12 rendered on its Intel GPU, 60 fps.
    No,
    Display,
    NoKms,
    OldDriver(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Build {
    AppImage,
    Flatpak,
    Distro { patched: bool },
}

impl Gpu {
    fn detect() -> Gpu {
        let build = if Path::new("/.flatpak-info").exists() {
            Build::Flatpak
        } else if in_appimage() {
            Build::AppImage
        } else {
            let os = std::fs::read_to_string("/etc/os-release")
                .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
                .unwrap_or_default();
            Build::Distro {
                patched: patched_distro(&os),
            }
        };
        Gpu {
            nvidia: nvidia(Path::new("/sys")),
            build,
            user_var: GPU_VARS
                .iter()
                .copied()
                .find(|v| std::env::var_os(v).is_some()),
        }
    }

    /// Only where WebKit carries the patch. Without it the GPU path is already
    /// zero-copy, and shared memory would only add a copy of every frame.
    fn shm(&self) -> bool {
        let patched = match self.build {
            Build::AppImage => true,
            Build::Flatpak => false,
            Build::Distro { patched } => patched,
        };
        self.nvidia == Nvidia::Display && patched && self.user_var.is_none()
    }
}

/// AppRun exports `APPDIR`, and the binary lives under it; a host program
/// started from some other AppImage inherits the variable but not the path.
fn in_appimage() -> bool {
    match (std::env::var_os("APPDIR"), std::env::current_exe()) {
        (Some(dir), Ok(exe)) => exe.starts_with(dir),
        _ => false,
    }
}

/// Debian, Ubuntu and everything built on them, openSUSE and Gentoo carry the
/// patch. Fedora (2.54.3 in F44) and Arch (2.54.4) don't, checked 03-12-2026.
fn patched_distro(os_release: &str) -> bool {
    os_release
        .lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|v| v.trim_matches(['"', '\'']).split_whitespace())
        .any(|id| matches!(id, "debian" | "ubuntu" | "gentoo") || id.contains("suse"))
}

/// NVIDIA counts when its own driver runs the card that showed the boot screen
/// (`boot_vga`), the one the compositor and WebKit render on. It also needs
/// KMS, told by the card having connectors because
/// `/sys/module/nvidia_drm/parameters/modeset` is root-only, and GBM, which
/// came with driver 495.
fn nvidia(sys: &Path) -> Nvidia {
    let drm = sys.join("class/drm");
    let Ok(entries) = std::fs::read_dir(&drm) else {
        return Nvidia::No;
    };
    let names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let read = |p: PathBuf| {
        std::fs::read_to_string(p)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default()
    };
    let card = names.iter().filter(|n| is_card(n)).find(|n| {
        let dev = drm.join(n).join("device");
        read(dev.join("boot_vga")) == "1"
            && read(dev.join("vendor")) == "0x10de"
            && std::fs::read_link(dev.join("driver"))
                .is_ok_and(|t| t.file_name().is_some_and(|f| f == "nvidia"))
    });
    let Some(card) = card else {
        return Nvidia::No;
    };
    let connector = format!("{card}-");
    if !names.iter().any(|n| n.starts_with(&connector)) {
        return Nvidia::NoKms;
    }
    // Unreadable means unknown, not old: the patch is what we know is there.
    let major = read(sys.join("module/nvidia/version"))
        .split('.')
        .next()
        .and_then(|m| m.parse::<u32>().ok());
    match major {
        Some(m) if m < 495 => Nvidia::OldDriver(m),
        _ => Nvidia::Display,
    }
}

fn is_card(name: &str) -> bool {
    name.strip_prefix("card")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn webkit_version() -> String {
    // SAFETY: plain getters of the loaded library's version, no GTK needed.
    let (major, minor, micro) = unsafe {
        (
            webkit2gtk::ffi::webkit_get_major_version(),
            webkit2gtk::ffi::webkit_get_minor_version(),
            webkit2gtk::ffi::webkit_get_micro_version(),
        )
    };
    format!("{major}.{minor}.{micro}")
}

/// What [`prepare`] put in the environment. It is for our own WebKit, and every
/// program we start for the host inherits it: a browser opened for the sign-in
/// would come up on X11 in game mode or after an Error 71, whatever the session
/// runs.
/// Nothing of the session's is lost by dropping these: [`prepare`] only sets
/// them when the session had none of [`USER_VARS`].
static OURS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn put(var: &'static str, value: &str) {
    std::env::set_var(var, value);
    OURS.lock().unwrap_or_else(|e| e.into_inner()).push(var);
}

pub(crate) fn ours() -> Vec<&'static str> {
    OURS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// One line per start, so a report about a slow window says whether it paints
/// on the CPU.
pub fn log(choice: &Choice) {
    match choice {
        Choice::User => tracing::info!("graphics: left to the user's environment"),
        Choice::Safe(r) => tracing::warn!(
            x11 = r.x11,
            "graphics: safe graphics asked for this start (--safe-graphics or HOARD_SAFE_GRAPHICS), painting on the CPU"
        ),
        Choice::Gamescope => {
            tracing::info!("graphics: game mode, X11 through gamescope's XWayland")
        }
        Choice::Chosen {
            level,
            render: r,
            gpu,
            webkit,
        } => {
            if *level > 0 {
                tracing::warn!(
                    level,
                    x11 = r.x11,
                    dmabuf_off = r.no_dmabuf,
                    compositing_off = r.no_compositing,
                    gpu_shm = r.gpu_shm,
                    "graphics: a previous run lost its Wayland connection (Error 71), starting on a fallback"
                );
            }
            let path: String = match gpu.nvidia {
                _ if r.gpu_shm => {
                    "NVIDIA behind the distro patch, painting on the GPU through shared memory"
                        .into()
                }
                Nvidia::Display => "NVIDIA drives the display, WebKit left as it is".into(),
                Nvidia::NoKms => {
                    "NVIDIA drives the display without KMS, WebKit left as it is".into()
                }
                Nvidia::OldDriver(v) => {
                    format!("NVIDIA driver {v} predates GBM (495), WebKit left as it is")
                }
                Nvidia::No => String::from("WebKit's own choice"),
            };
            tracing::info!(
                webkit = %webkit,
                nvidia = ?gpu.nvidia,
                build = ?gpu.build,
                user_var = ?gpu.user_var,
                "graphics: {path}"
            );
        }
    }
}

// ---- does the page have a GPU

/// What takes the GPU from the page, whoever set it: a step of the ladder, safe
/// graphics or the user. The last two are how a CPU-only machine is tried out.
const CPU_VARS: [&str; 4] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
    "LIBGL_ALWAYS_SOFTWARE",
];

/// Whether `view` is painted on the CPU. WebKit's own policy is what tells the
/// distro patch apart; a virtual machine keeps the usual policy and has no card
/// to open.
pub(crate) fn paints_on_cpu(view: &webkit2gtk::WebView) -> bool {
    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
    let refused = WebViewExt::settings(view)
        .is_some_and(|s| s.hardware_acceleration_policy() == HardwareAccelerationPolicy::Never);
    refused
        || CPU_VARS
            .iter()
            .any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty() && v != "0"))
        || !has_render_node(Path::new("/dev/dri"))
}

/// Asks for the permission without opening the node: opening it wakes the NVIDIA
/// card of a hybrid laptop.
fn has_render_node(dri: &Path) -> bool {
    const READ_WRITE: i32 = 6;
    std::fs::read_dir(dri).is_ok_and(|nodes| {
        nodes.flatten().any(|n| {
            n.file_name().to_string_lossy().starts_with("renderD")
                && gtk::glib::access(n.path(), READ_WRITE) == 0
        })
    })
}

// ---- a cursor size of 0

/// The AppImage carries GTK 3.24.33 (it is built on Ubuntu 22.04 for its glibc),
/// and so does Ubuntu 22.04 itself.
const CURSOR_SIZE_FIXED_IN: (u32, u32, u32) = (3, 24, 38);
/// What GTK uses in place of 0 from 3.24.38 on.
const CURSOR_SIZE: i32 = 24;

/// A desktop whose cursor size reads 0 brings the app down the first time the
/// pointer enters the window. GTK before 3.24.38 hands the 0 to libwayland,
/// which can't map a zero-byte pool, so no theme loads ("Failed to load cursor
/// theme") and GDK aborts on `assertion failed: (display_wayland->cursor_theme_name)`.
/// Seen 03-12-2026 on a GNOME desktop dressed as Xfce (`cursor-size=0`,
/// `cursor-theme=''`): 1.3.1 died right after `app.opened` while every native
/// GTK app on it was fine.
///
/// This does what newer GTK does on its own, once, after GTK is up and before
/// the event loop delivers a pointer. A later switch back to 0 is harmless: a
/// theme that fails to load leaves the loaded one in place.
pub fn guard_cursor_size() {
    use gtk::prelude::*;

    let (Some(display), Some(settings)) = (gtk::gdk::Display::default(), gtk::Settings::default())
    else {
        return;
    };
    let version = (
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version(),
    );
    let wayland = display.type_().name() == "GdkWaylandDisplay";
    let name = settings.gtk_cursor_theme_name();
    let Some(theme) = cursor_theme_to_load(
        version,
        wayland,
        settings.gtk_cursor_theme_size(),
        name.as_deref(),
    ) else {
        return;
    };
    let Ok(c_theme) = std::ffi::CString::new(theme) else {
        return;
    };
    // SAFETY: `display` is a live GdkWaylandDisplay, checked by type above, and
    // GDK copies the name before returning.
    unsafe {
        gdk_wayland_sys::gdk_wayland_display_set_cursor_theme(
            display.as_ptr().cast(),
            c_theme.as_ptr(),
            CURSOR_SIZE,
        );
    }
    tracing::info!(
        theme,
        gtk = ?version,
        "graphics: the desktop's cursor size is 0, which this GTK can't load; using {CURSOR_SIZE}"
    );
}

/// The theme to load at [`CURSOR_SIZE`], or `None` when GTK copes by itself.
/// The name can't be left empty: GDK keeps whatever it's given and checks it
/// is there, and "default" is what it falls back to when nothing is set.
fn cursor_theme_to_load(
    gtk: (u32, u32, u32),
    wayland: bool,
    size: i32,
    name: Option<&str>,
) -> Option<&str> {
    if !wayland || size != 0 || gtk >= CURSOR_SIZE_FIXED_IN {
        return None;
    }
    Some(name.filter(|n| !n.is_empty()).unwrap_or("default"))
}

/// The file holds `<level> <WebKit version>`. Another version, or the bare
/// level written up to 1.3.1, means another WebKit earned that step, and the
/// next start tries native again. Up to 1.3.1 a step was for good: 2.54.2 fixed
/// the GTK 3 Error 71 upstream (bug 324551), and whoever had hit it before
/// stayed on X11 anyway.
fn read_level(path: &Path, webkit: &str) -> u8 {
    let Ok(s) = std::fs::read_to_string(path) else {
        return 0;
    };
    let mut it = s.split_whitespace();
    match (it.next().and_then(|l| l.parse::<u8>().ok()), it.next()) {
        (Some(level), Some(v)) if v == webkit => level.min(TOP),
        _ => 0,
    }
}

/// GDK reports the failure with `g_log_structured` and calls `_exit(1)` right
/// after, so the writer is the last code of ours that runs. The file is
/// written synchronously: the tracing appender is non-blocking and would lose
/// the line. Everything else goes on to GLib's default writer untouched.
fn watch(path: PathBuf, level: u8, xwayland: bool, gpu_shm: bool, webkit: String) {
    glib::log_set_writer_func(move |log_level, fields| {
        let hit = fields
            .iter()
            .any(|f| f.key() == "MESSAGE" && f.value_str().is_some_and(is_protocol_error));
        if hit && level < TOP {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let step = next(level, xwayland, gpu_shm);
            let _ = std::fs::write(&path, format!("{step} {webkit}"));
        }
        glib::log_writer_default(log_level, fields)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_xwayland_the_first_step_is_x11() {
        assert_eq!(next(0, true, false), 1);
        assert_eq!(
            render(1, true, false),
            Render {
                x11: true,
                no_dmabuf: false,
                no_compositing: false,
                gpu_shm: false,
            }
        );
        assert_eq!(next(1, true, false), 2);
        assert_eq!(next(2, true, false), 3);
    }

    #[test]
    fn a_card_without_a_node_we_can_open_is_no_gpu() {
        let dri = tempfile::tempdir().unwrap();
        assert!(!has_render_node(&dri.path().join("missing")));
        std::fs::write(dri.path().join("card0"), "").unwrap();
        assert!(!has_render_node(dri.path()));
        std::fs::write(dri.path().join("renderD128"), "").unwrap();
        assert!(has_render_node(dri.path()));
    }

    #[test]
    fn without_xwayland_no_step_repeats_the_last_one() {
        assert_eq!(next(0, false, false), 1);
        assert!(render(1, false, false).no_dmabuf);
        assert!(!render(1, false, false).x11);
        // Level 2 would be level 1 again here.
        assert_eq!(next(1, false, false), 3);
        assert!(render(3, false, false).no_compositing);
    }

    #[test]
    fn nvidia_keeps_the_gpu_until_dmabuf_goes_off() {
        let native = render(0, true, true);
        assert!(native.gpu_shm && !native.x11);
        assert_eq!(next(0, true, true), 1);
        let x11 = render(1, true, true);
        assert!(x11.gpu_shm && x11.x11 && !x11.no_dmabuf);
        assert_eq!(next(1, true, true), 2);
        assert!(!render(2, true, true).gpu_shm);
        assert!(render(2, true, true).no_dmabuf);
        // No X11 to go to: the first step is already the CPU.
        assert!(!render(1, false, true).gpu_shm);
        assert_eq!(next(1, false, true), 3);
    }

    #[test]
    fn force_goes_with_shm_and_never_with_dmabuf_off() {
        for level in 0..=TOP {
            for xwayland in [true, false] {
                for gpu in [true, false] {
                    let v = vars(render(level, xwayland, gpu));
                    let has = |name| v.iter().any(|(k, _)| *k == name);
                    assert_eq!(
                        has("WEBKIT_FORCE_DMABUF_RENDERER"),
                        has("WEBKIT_DMABUF_RENDERER_FORCE_SHM")
                    );
                    assert!(
                        !(has("WEBKIT_FORCE_DMABUF_RENDERER")
                            && has("WEBKIT_DISABLE_DMABUF_RENDERER"))
                    );
                }
            }
        }
        assert!(vars(render(0, true, false)).is_empty());
    }

    // ---- sysfs as it looks on real machines

    fn card(sys: &Path, name: &str, boot_vga: &str, vendor: &str, driver: &str, outs: &[&str]) {
        let drm = sys.join("class/drm");
        let dev = drm.join(name).join("device");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("boot_vga"), format!("{boot_vga}\n")).unwrap();
        std::fs::write(dev.join("vendor"), format!("{vendor}\n")).unwrap();
        std::os::unix::fs::symlink(
            format!("../../../bus/pci/drivers/{driver}"),
            dev.join("driver"),
        )
        .unwrap();
        for out in outs {
            std::fs::create_dir_all(drm.join(format!("{name}-{out}"))).unwrap();
        }
    }

    fn driver(sys: &Path, version: &str) {
        std::fs::create_dir_all(sys.join("module/nvidia")).unwrap();
        std::fs::write(sys.join("module/nvidia/version"), format!("{version}\n")).unwrap();
    }

    #[test]
    fn a_hybrid_laptop_is_not_an_nvidia_display() {
        // The RTX 2050 laptop of 03-12-2026: panel on the Intel GPU, outputs on both.
        let sys = tempfile::tempdir().unwrap();
        card(
            sys.path(),
            "card1",
            "1",
            "0x8086",
            "i915",
            &["eDP-1", "HDMI-A-1"],
        );
        card(
            sys.path(),
            "card2",
            "0",
            "0x10de",
            "nvidia",
            &["DP-2", "DP-3"],
        );
        driver(sys.path(), "595.112.07");
        assert_eq!(nvidia(sys.path()), Nvidia::No);
    }

    #[test]
    fn a_desktop_on_nvidia_is() {
        let sys = tempfile::tempdir().unwrap();
        card(
            sys.path(),
            "card1",
            "1",
            "0x10de",
            "nvidia",
            &["DP-1", "HDMI-A-1"],
        );
        driver(sys.path(), "595.112.07");
        assert_eq!(nvidia(sys.path()), Nvidia::Display);

        // iGPU left on in the firmware, the monitor on the NVIDIA card.
        let sys = tempfile::tempdir().unwrap();
        card(sys.path(), "card0", "0", "0x8086", "i915", &["HDMI-A-1"]);
        card(sys.path(), "card1", "1", "0x10de", "nvidia", &["DP-1"]);
        assert_eq!(nvidia(sys.path()), Nvidia::Display);
    }

    #[test]
    fn nvidia_without_kms_gbm_or_its_driver_is_left_alone() {
        let sys = tempfile::tempdir().unwrap();
        card(sys.path(), "card0", "1", "0x10de", "nvidia", &[]);
        driver(sys.path(), "595.112.07");
        assert_eq!(nvidia(sys.path()), Nvidia::NoKms);

        let sys = tempfile::tempdir().unwrap();
        card(sys.path(), "card0", "1", "0x10de", "nvidia", &["DP-1"]);
        driver(sys.path(), "470.256.02");
        assert_eq!(nvidia(sys.path()), Nvidia::OldDriver(470));

        let sys = tempfile::tempdir().unwrap();
        card(sys.path(), "card0", "1", "0x10de", "nouveau", &["DP-1"]);
        assert_eq!(nvidia(sys.path()), Nvidia::No);

        let sys = tempfile::tempdir().unwrap();
        assert_eq!(nvidia(sys.path()), Nvidia::No);
    }

    #[test]
    fn the_distros_that_carry_the_patch() {
        let patched = [
            "NAME=\"Ubuntu\"\nVERSION_ID=\"26.04\"\nID=ubuntu\nID_LIKE=debian\n",
            "ID=debian\n",
            "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
            "ID=pop\nID_LIKE=\"ubuntu debian\"\n",
            "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
            "ID=gentoo\n",
        ];
        for os in patched {
            assert!(patched_distro(os), "{os}");
        }
        let clean = [
            "ID=fedora\nVERSION_ID=44\n",
            "ID=arch\n",
            "ID=cachyos\nID_LIKE=arch\n",
            "ID=bazzite\nID_LIKE=\"fedora\"\n",
            "",
        ];
        for os in clean {
            assert!(!patched_distro(os), "{os}");
        }
    }

    #[test]
    fn the_gpu_path_needs_nvidia_the_patch_and_no_user_choice() {
        let gpu = |nvidia, build, user_var| Gpu {
            nvidia,
            build,
            user_var,
        };
        let patched = Build::Distro { patched: true };
        assert!(gpu(Nvidia::Display, Build::AppImage, None).shm());
        assert!(gpu(Nvidia::Display, patched, None).shm());
        assert!(!gpu(Nvidia::Display, Build::Distro { patched: false }, None).shm());
        assert!(!gpu(Nvidia::Display, Build::Flatpak, None).shm());
        assert!(!gpu(Nvidia::Display, Build::AppImage, Some("DRI_PRIME")).shm());
        assert!(!gpu(Nvidia::No, Build::AppImage, None).shm());
        assert!(!gpu(Nvidia::NoKms, Build::AppImage, None).shm());
        assert!(!gpu(Nvidia::OldDriver(470), patched, None).shm());
    }

    #[test]
    fn a_step_is_kept_for_the_webkit_that_earned_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(read_level(&path, "2.50.4"), 0);
        std::fs::write(&path, "1 2.50.4\n").unwrap();
        assert_eq!(read_level(&path, "2.50.4"), 1);
        assert_eq!(read_level(&path, "2.54.2"), 0);
        // What 1.3.1 and earlier wrote.
        std::fs::write(&path, "1\n").unwrap();
        assert_eq!(read_level(&path, "2.50.4"), 0);
        std::fs::write(&path, "9 2.50.4").unwrap();
        assert_eq!(read_level(&path, "2.50.4"), TOP);
        std::fs::write(&path, "x 2.50.4").unwrap();
        assert_eq!(read_level(&path, "2.50.4"), 0);
    }

    #[test]
    fn game_mode_is_told_by_its_socket_or_its_desktop() {
        assert!(is_gamescope(true, None));
        assert!(is_gamescope(false, Some("gamescope")));
        assert!(is_gamescope(false, Some("Gamescope:KDE")));
        assert!(!is_gamescope(false, Some("KDE")));
        assert!(!is_gamescope(false, None));
    }

    #[test]
    fn a_cursor_size_of_zero_is_loaded_at_the_default_only_where_gtk_cant() {
        let old = (3, 24, 33);
        assert_eq!(
            cursor_theme_to_load(old, true, 0, Some("")),
            Some("default")
        );
        assert_eq!(cursor_theme_to_load(old, true, 0, None), Some("default"));
        assert_eq!(
            cursor_theme_to_load(old, true, 0, Some("Yaru")),
            Some("Yaru")
        );
        assert_eq!(cursor_theme_to_load(old, true, 24, Some("Yaru")), None);
        assert_eq!(cursor_theme_to_load(old, false, 0, Some("")), None);
        assert_eq!(cursor_theme_to_load((3, 24, 38), true, 0, Some("")), None);
        assert_eq!(cursor_theme_to_load((3, 24, 52), true, 0, None), None);
    }

    #[test]
    fn the_ladder_ends() {
        for gpu in [true, false] {
            assert_eq!(next(TOP, true, gpu), TOP);
            assert_eq!(next(TOP, false, gpu), TOP);
        }
    }

    #[test]
    fn only_a_protocol_error_counts() {
        assert!(is_protocol_error(
            "Error 71 (Protocol error) dispatching to Wayland display."
        ));
        assert!(is_protocol_error(
            "Error 71 (Error de protocolo) dispatching to Wayland display."
        ));
        assert!(!is_protocol_error(
            "Error 32 (Broken pipe) dispatching to Wayland display."
        ));
        assert!(!is_protocol_error(
            "Error 71 (Protocol error) something else"
        ));
    }

    /// The exact call GDK makes before `_exit(1)`, through the real GLib: if a
    /// GLib stops routing it to the writer, this fails here and not on someone's
    /// handheld. Only one test may install the writer per process.
    #[test]
    fn the_writer_records_the_next_step() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        watch(path.clone(), 0, true, true, "2.50.4".into());
        unsafe {
            glib::ffi::g_log_structured_standard(
                c"Gdk".as_ptr(),
                glib::ffi::G_LOG_LEVEL_MESSAGE,
                c"gdkeventsource.c".as_ptr(),
                c"1".as_ptr(),
                c"_gdk_wayland_display_queue_events".as_ptr(),
                c"Error %d (%s) dispatching to Wayland display.".as_ptr(),
                71 as std::ffi::c_int,
                c"Protocol error".as_ptr(),
            );
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "1 2.50.4");
        assert_eq!(read_level(&path, "2.50.4"), 1);
    }
}
