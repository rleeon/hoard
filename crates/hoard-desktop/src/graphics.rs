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
//! it. One failed launch, then the app opens for good. Deleting the
//! `render-fallback` file in the state dir goes back to native.

use std::path::{Path, PathBuf};

const FILE: &str = "render-fallback";
const TOP: u8 = 3;

/// The variables this module would set. If the user exported any of them, the
/// choice is theirs: nothing is applied and nothing is recorded.
const USER_VARS: [&str; 3] = [
    "GDK_BACKEND",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Render {
    x11: bool,
    no_dmabuf: bool,
    no_compositing: bool,
}

pub enum Choice {
    User,
    Native,
    Gamescope,
    Fallback(u8, Render),
}

/// What step `level` means on this machine. X11 comes first: it is what fixed
/// the first report and what the AppImage did all along. Without XWayland
/// there is no X11 to go to, so the first step is turning DMA-BUF off, which
/// paints through shared memory and costs CPU. Compositing off is the last
/// resort.
fn render(level: u8, xwayland: bool) -> Render {
    Render {
        x11: level >= 1 && xwayland,
        no_dmabuf: level >= 2 || (level >= 1 && !xwayland),
        no_compositing: level >= 3,
    }
}

/// The next level that changes something here, so a crash never buys a step
/// that would crash the same way.
fn next(level: u8, xwayland: bool) -> u8 {
    let now = render(level, xwayland);
    (level + 1..=TOP)
        .find(|&l| render(l, xwayland) != now)
        .unwrap_or(TOP)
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

/// Sets environment variables, so it must run before any thread exists.
pub fn prepare() -> Choice {
    if USER_VARS.iter().any(|v| std::env::var_os(v).is_some()) {
        return Choice::User;
    }
    let xwayland = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    if xwayland && gamescope() {
        put("GDK_BACKEND", "x11");
        return Choice::Gamescope;
    }
    let Ok(path) = hoard_agent::config::CliConfig::state_dir().map(|d| d.join(FILE)) else {
        return Choice::Native;
    };
    let level = read_level(&path);
    watch(path, level, xwayland);
    if level == 0 {
        return Choice::Native;
    }
    let r = render(level, xwayland);
    if r.x11 {
        put("GDK_BACKEND", "x11");
    }
    if r.no_dmabuf {
        put("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    if r.no_compositing {
        put("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
    Choice::Fallback(level, r)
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

pub fn log(choice: &Choice) {
    match choice {
        Choice::User => tracing::info!("graphics: left to the user's environment"),
        Choice::Native => {}
        Choice::Gamescope => tracing::info!("graphics: game mode, X11 through gamescope's XWayland"),
        Choice::Fallback(level, r) => tracing::warn!(
            level,
            x11 = r.x11,
            dmabuf_off = r.no_dmabuf,
            compositing_off = r.no_compositing,
            "graphics: a previous run lost its Wayland connection (Error 71), starting on a fallback"
        ),
    }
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

fn read_level(path: &Path) -> u8 {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .map_or(0, |l| l.min(TOP))
}

/// GDK reports the failure with `g_log_structured` and calls `_exit(1)` right
/// after, so the writer is the last code of ours that runs. The file is
/// written synchronously: the tracing appender is non-blocking and would lose
/// the line. Everything else goes on to GLib's default writer untouched.
fn watch(path: PathBuf, level: u8, xwayland: bool) {
    glib::log_set_writer_func(move |log_level, fields| {
        let hit = fields
            .iter()
            .any(|f| f.key() == "MESSAGE" && f.value_str().is_some_and(is_protocol_error));
        if hit && level < TOP {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, next(level, xwayland).to_string());
        }
        glib::log_writer_default(log_level, fields)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_xwayland_the_first_step_is_x11() {
        assert_eq!(next(0, true), 1);
        assert_eq!(
            render(1, true),
            Render {
                x11: true,
                no_dmabuf: false,
                no_compositing: false
            }
        );
        assert_eq!(next(1, true), 2);
        assert_eq!(next(2, true), 3);
    }

    #[test]
    fn without_xwayland_no_step_repeats_the_last_one() {
        assert_eq!(next(0, false), 1);
        assert!(render(1, false).no_dmabuf);
        assert!(!render(1, false).x11);
        // Level 2 would be level 1 again here.
        assert_eq!(next(1, false), 3);
        assert!(render(3, false).no_compositing);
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
        assert_eq!(next(TOP, true), TOP);
        assert_eq!(next(TOP, false), TOP);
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
        watch(path.clone(), 0, true);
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
        assert_eq!(read_level(&path), 1);
    }
}
