//! When the NVIDIA GPU path (`Render::gpu_shm`) fails in a way the Error 71
//! writer can't see: a web process that keeps crashing, or a window that paints
//! nothing. Either one records the first step without the GPU path in the same
//! `render-fallback` file and starts the app again on it. When neither notices,
//! the user has the tray's "Restart with safe graphics", and `--safe-graphics`
//! (or `HOARD_SAFE_GRAPHICS=1`) for a single start.
//!
//! Nothing outside the app moves: the variables live in this process and are
//! dropped from every program it starts ([`super::ours`]), and the only file
//! written is the state dir's `render-fallback`. Every way of acting is
//! bounded. One step per run; the step is read back from disk before any
//! restart; a restart carries a count that stops at three; and once the GPU
//! path is off, nothing here runs.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use tauri::AppHandle;
use webkit2gtk::WebViewExt;

use super::{read_level, render, TOP};

/// What [`super::prepare`] chose, for the checks that come later.
pub(super) struct Active {
    pub(super) path: Option<PathBuf>,
    pub(super) level: u8,
    pub(super) xwayland: bool,
    pub(super) gpu_shm: bool,
    pub(super) webkit: String,
    pub(super) relaunches: u8,
}

static ACTIVE: OnceLock<Active> = OnceLock::new();
/// A crash and a blank window in the same run don't each take a step.
static STEPPED: AtomicBool = AtomicBool::new(false);
static CRASHES: AtomicU8 = AtomicU8::new(0);
static PAINTED: AtomicBool = AtomicBool::new(false);
static PROBING: AtomicBool = AtomicBool::new(false);

const SAFE_VAR: &str = "HOARD_SAFE_GRAPHICS";
const SAFE_FLAG: &str = "--safe-graphics";
const RELAUNCH_VAR: &str = "HOARD_GRAPHICS_RELAUNCH";
const MAX_RELAUNCHES: u8 = 3;
/// The first crash is reloaded as on any other path (`watch_engine`).
const CRASHES_TO_STEP: u8 = 2;

pub(super) fn arm(active: Active) {
    let _ = ACTIVE.set(active);
}

/// How many automatic restarts led to this process. Read once and taken out of
/// the environment, so no program we start inherits it.
pub(super) fn take_relaunches() -> u8 {
    let n = std::env::var(RELAUNCH_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    std::env::remove_var(RELAUNCH_VAR);
    n
}

/// `--safe-graphics` or the variable, for this start only. The variable is taken
/// out, so neither our programs nor a restart by the updater carry it on.
pub(super) fn take_safe() -> bool {
    let safe = safe_requested(std::env::args_os(), std::env::var_os(SAFE_VAR));
    std::env::remove_var(SAFE_VAR);
    safe
}

fn safe_requested(
    mut args: impl Iterator<Item = std::ffi::OsString>,
    var: Option<std::ffi::OsString>,
) -> bool {
    var.is_some_and(|v| !v.is_empty() && v != "0") || args.any(|a| a == SAFE_FLAG)
}

/// Whether this run paints through the NVIDIA GPU path.
pub(crate) fn gpu_path() -> bool {
    ACTIVE.get().is_some_and(|a| a.gpu_shm)
}

/// The first level past `level` without the GPU path. A crash or a blank
/// window says the GPU fails inside the web process, and X11 doesn't change
/// that; only Error 71, a Wayland matter, goes to X11 first.
fn without_gpu(level: u8, xwayland: bool) -> u8 {
    (level + 1..=TOP)
        .find(|&l| !render(l, xwayland, true).gpu_shm)
        .unwrap_or(TOP)
}

/// Writes the step and reads it back: a step that didn't stick (a read-only
/// state dir) must not lead to a restart into the same failure.
fn record(path: &Path, level: u8, webkit: &str) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, format!("{level} {webkit}")).is_ok() && read_level(path, webkit) == level
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Kept(u8),
    /// Taken, but the file wouldn't keep it: the restart carries it instead.
    Unkept,
    Nothing,
}

fn step_off_gpu() -> Step {
    let Some(a) = ACTIVE.get().filter(|a| a.gpu_shm) else {
        return Step::Nothing;
    };
    if STEPPED.swap(true, Ordering::SeqCst) {
        return Step::Nothing;
    }
    let to = without_gpu(a.level, a.xwayland);
    match &a.path {
        Some(path) if record(path, to, &a.webkit) => Step::Kept(to),
        _ => Step::Unkept,
    }
}

// ---- web process crashes

/// Counts a crash of the main window's web process. True when this one takes
/// the app off the GPU path, and [`fail_over`] should run instead of a reload.
pub(crate) fn crash_counts() -> bool {
    gpu_path() && CRASHES.fetch_add(1, Ordering::SeqCst) + 1 >= CRASHES_TO_STEP
}

/// Steps off the GPU path and starts the app again. False when nothing was
/// done, and the caller goes on as it would without the GPU path.
pub(crate) async fn fail_over(app: &AppHandle, why: &'static str) -> bool {
    let step = step_off_gpu();
    match step {
        Step::Nothing => return false,
        Step::Kept(level) => {
            tracing::warn!(level, why, "graphics: the GPU path failed, restarting without it")
        }
        Step::Unkept => tracing::warn!(
            why,
            "graphics: the GPU path failed and the step couldn't be saved, restarting without it once"
        ),
    }
    relaunch(app, false, step == Step::Unkept).await
}

/// The tray's "Restart with safe graphics": the user saw what the checks
/// didn't. The same step as a failure, kept until WebKit changes.
pub(crate) async fn restart_safe(app: &AppHandle) {
    let step = step_off_gpu();
    tracing::warn!(
        ?step,
        "graphics: restart with safe graphics, asked from the tray"
    );
    relaunch(app, true, !matches!(step, Step::Kept(_))).await;
}

/// Starts the app again once this one is gone. `sh` waits 2 s so the
/// single-instance lock is free when the new copy asks for it; sooner, it
/// would hand its start over to us and quit. Our variables are taken out
/// (`host_env`): inherited, they would read as the user's and pin the failed
/// path.
/// Async only for tokio's `Command`, which wants its runtime to reap the child.
async fn relaunch(app: &AppHandle, manual: bool, safe_once: bool) -> bool {
    let n = ACTIVE.get().map_or(0, |a| a.relaunches);
    if !manual && n >= MAX_RELAUNCHES {
        tracing::error!(
            n,
            "graphics: not restarting again, the next start applies the step"
        );
        return false;
    }
    let Some(target) = target() else {
        tracing::warn!("graphics: no executable to restart, the next start applies the step");
        return false;
    };
    let mut c = tokio::process::Command::new("setsid");
    c.arg("sh")
        .arg("-c")
        .arg("sleep 2; exec \"$0\"")
        .arg(&target)
        .env(RELAUNCH_VAR, n.saturating_add(1).to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // `sh` and `sleep` are the host's: with the AppImage's libraries on the
    // loader path they don't start (`LIBSYSTEMD_254 not found`, 03-12).
    crate::commands::misc::host_env(&mut c);
    if safe_once {
        c.env(SAFE_VAR, "1");
    }
    match c.spawn() {
        Ok(_) => {
            crate::commands::window::end_web_processes(app);
            app.exit(0);
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, "graphics: couldn't start the app again, the next start applies the step");
            false
        }
    }
}

/// The AppImage file, not the binary in its mount, which goes away with us.
fn target() -> Option<PathBuf> {
    if let Some(image) = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(image);
    }
    let exe = std::env::current_exe().ok()?;
    let exe = exe.to_string_lossy();
    Some(PathBuf::from(
        exe.strip_suffix(" (deleted)").unwrap_or(&exe),
    ))
}

// ---- a window that paints nothing

const SETTLE: Duration = Duration::from_millis(1500);
const SPAN: Duration = Duration::from_secs(4);
/// Two empty spans in a row: 8 s in front of the user with nothing painted.
const BLANK_SPANS: u8 = 2;
const BLANK_MARK: &str = "hoard-paint-blank";

/// In the page's own world: an isolated world is dropped between two calls,
/// and its globals with it (tried 05-12, every read came back unknown).
const START_JS: &str = "(() => { const s = { n: 0, on: true }; globalThis.__hoardPaintCheck = s; \
    const f = () => { if (!s.on) return; s.n++; requestAnimationFrame(f); }; \
    requestAnimationFrame(f); return true; })()";
/// Fewer than 4 frames is blank. A working window counted ~247 in a span, the
/// blank X11 one of 05-12 counted 0. The answer comes back as success or as an
/// error carrying [`BLANK_MARK`], so no JavaScript value has to be read.
const READ_JS: &str =
    "(() => { const s = globalThis.__hoardPaintCheck; delete globalThis.__hoardPaintCheck; \
    if (!s) throw new Error('hoard-paint-unknown'); s.on = false; \
    if (s.n < 4) throw new Error('hoard-paint-blank ' + s.n); return true; })()";

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Painted,
    Blank,
    Unknown,
}

/// Only a window that was in front the whole span can be called blank: with the
/// screen off or locked no frames come either (03-12: 0 fps, `hasFocus` false).
fn seen(read: Result<(), &str>, in_front: bool) -> Seen {
    match read {
        _ if !in_front => Seen::Unknown,
        Ok(()) => Seen::Painted,
        Err(m) if m.contains(BLANK_MARK) => Seen::Blank,
        Err(_) => Seen::Unknown,
    }
}

/// Arms the paint check on the main window's webview, on the GTK thread. It
/// runs each time the window comes to the front, until one span paints.
pub(crate) fn watch_paint(view: &webkit2gtk::WebView, app: AppHandle) {
    if !gpu_path() || PAINTED.load(Ordering::SeqCst) {
        return;
    }
    let Some(top) = view
        .toplevel()
        .and_then(|t| t.downcast::<gtk::Window>().ok())
    else {
        tracing::debug!("graphics: no window around the webview, no paint check");
        return;
    };
    let view = view.downgrade();
    let on_front = move |w: &gtk::Window| {
        if !w.is_active() || PAINTED.load(Ordering::SeqCst) || STEPPED.load(Ordering::SeqCst) {
            return;
        }
        if PROBING.swap(true, Ordering::SeqCst) {
            return;
        }
        let (view, top, app) = (view.clone(), w.downgrade(), app.clone());
        glib::timeout_add_local_once(SETTLE, move || span(view, top, app, 0));
    };
    on_front(&top);
    top.connect_is_active_notify(on_front);
}

/// A page still loading says nothing yet: the check waits for it, up to
/// `LOAD_WAITS` times [`SETTLE`], 30 s.
const LOAD_WAITS: u8 = 20;

#[derive(Debug, PartialEq, Eq)]
enum Front {
    Yes,
    Loading,
    No,
}

fn front(view: &glib::WeakRef<webkit2gtk::WebView>, top: &glib::WeakRef<gtk::Window>) -> Front {
    match (view.upgrade(), top.upgrade()) {
        (Some(v), Some(t)) if t.is_active() && v.is_mapped() => {
            if v.is_loading() {
                Front::Loading
            } else {
                Front::Yes
            }
        }
        _ => Front::No,
    }
}

fn in_front(view: &glib::WeakRef<webkit2gtk::WebView>, top: &glib::WeakRef<gtk::Window>) -> bool {
    front(view, top) == Front::Yes
}

fn done() {
    PROBING.store(false, Ordering::SeqCst);
}

fn span(
    view: glib::WeakRef<webkit2gtk::WebView>,
    top: glib::WeakRef<gtk::Window>,
    app: AppHandle,
    blanks: u8,
) {
    wait_then_span(view, top, app, blanks, 0);
}

fn wait_then_span(
    view: glib::WeakRef<webkit2gtk::WebView>,
    top: glib::WeakRef<gtk::Window>,
    app: AppHandle,
    blanks: u8,
    waits: u8,
) {
    match front(&view, &top) {
        Front::Yes => {}
        Front::Loading if waits < LOAD_WAITS => {
            glib::timeout_add_local_once(SETTLE, move || {
                wait_then_span(view, top, app, blanks, waits + 1)
            });
            return;
        }
        _ => return done(),
    }
    let Some(v) = view.upgrade() else {
        return done();
    };
    v.evaluate_javascript(
        START_JS,
        None,
        None,
        None::<&webkit2gtk::gio::Cancellable>,
        move |started| {
            if started.is_err() {
                return done();
            }
            glib::timeout_add_local_once(SPAN, move || {
                let stayed = in_front(&view, &top);
                let Some(v) = view.upgrade() else {
                    return done();
                };
                v.evaluate_javascript(
                    READ_JS,
                    None,
                    None,
                    None::<&webkit2gtk::gio::Cancellable>,
                    move |read| {
                        let read = match &read {
                            Ok(_) => Ok(()),
                            Err(e) => Err(e.message()),
                        };
                        match seen(read, stayed) {
                            Seen::Painted => {
                                PAINTED.store(true, Ordering::SeqCst);
                                done();
                                tracing::debug!("graphics: the GPU path paints");
                            }
                            Seen::Unknown => done(),
                            Seen::Blank if blanks + 1 < BLANK_SPANS => {
                                span(view, top, app, blanks + 1)
                            }
                            Seen::Blank => {
                                done();
                                tauri::async_runtime::spawn(async move {
                                    fail_over(
                                        &app,
                                        "the window painted nothing for 8 s in front of the user",
                                    )
                                    .await;
                                });
                            }
                        }
                    },
                );
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_the_gpu_is_one_step_and_never_back_onto_it() {
        assert_eq!(without_gpu(0, true), 2);
        assert_eq!(without_gpu(1, true), 2);
        assert_eq!(without_gpu(0, false), 1);
        assert_eq!(without_gpu(TOP, true), TOP);
        for level in 0..=TOP {
            for xwayland in [true, false] {
                let to = without_gpu(level, xwayland);
                assert!(!render(to, xwayland, true).gpu_shm);
                assert!(to > level || level == TOP);
            }
        }
    }

    #[test]
    fn a_step_is_only_kept_when_it_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state").join(super::super::FILE);
        assert!(record(&path, 2, "2.50.4"));
        assert_eq!(read_level(&path, "2.50.4"), 2);
        // A directory where the file should be: nothing can be written there.
        let blocked = dir.path().join("blocked");
        std::fs::create_dir_all(&blocked).unwrap();
        assert!(!record(&blocked, 2, "2.50.4"));
    }

    #[test]
    fn blank_needs_the_window_in_front_and_the_marker() {
        assert_eq!(seen(Ok(()), true), Seen::Painted);
        assert_eq!(
            seen(Err("about:blank:3:54: Error: hoard-paint-blank 0"), true),
            Seen::Blank
        );
        assert_eq!(
            seen(Err("about:blank:3:54: Error: hoard-paint-blank 0"), false),
            Seen::Unknown
        );
        assert_eq!(seen(Ok(()), false), Seen::Unknown);
        assert_eq!(seen(Err("Error: hoard-paint-unknown"), true), Seen::Unknown);
        assert_eq!(
            seen(Err("the web process was terminated"), true),
            Seen::Unknown
        );
    }

    #[test]
    fn the_scripts_agree_on_the_marker() {
        assert!(READ_JS.contains(BLANK_MARK));
        assert!(READ_JS.contains("__hoardPaintCheck") && START_JS.contains("__hoardPaintCheck"));
    }

    #[test]
    fn safe_graphics_from_a_flag_or_the_variable() {
        let args = |a: &[&str]| {
            a.iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>()
                .into_iter()
        };
        assert!(safe_requested(args(&["hoard-desktop", SAFE_FLAG]), None));
        assert!(safe_requested(args(&["hoard-desktop"]), Some("1".into())));
        assert!(!safe_requested(args(&["hoard-desktop"]), Some("0".into())));
        assert!(!safe_requested(args(&["hoard-desktop"]), Some("".into())));
        assert!(!safe_requested(args(&["hoard-desktop", "--silent"]), None));
    }

    #[test]
    fn crashes_only_count_on_the_gpu_path() {
        // Nothing armed in this test process: the GPU path is off.
        assert!(!gpu_path());
        assert!(!crash_counts());
        assert!(!crash_counts());
        assert_eq!(step_off_gpu(), Step::Nothing);
    }
}
