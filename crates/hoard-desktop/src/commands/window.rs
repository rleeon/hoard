//! The main window: when it gets shown, and what it costs while it isn't.
//!
//! The window is declared `"visible": false` in `tauri.conf.json`. Tauri would
//! create it visible the moment the Rust side finished building it, but the webview
//! still has to start its process and parse the bundle, so the user saw a white
//! rectangle (the webview's default background, not our `bg-zinc-950`) for that
//! whole gap. Born hidden, the window appears already drawn: the frontend is what
//! asks to show it, through [`ui_ready`], right after the first paint.
//!
//! Hidden in the tray is where the app spends most of its life, and a hidden
//! webview costs what a visible one does: 201 MB on WebView2 and 194 MB on
//! WebKitGTK for the same page, measured on 13-09. The only way to get all of it
//! back is to drop the webview, so a window hidden for [`RELEASE_AFTER`] is
//! destroyed, and rebuilt the next time it is asked for: a cold start (~0.6 s)
//! instead of 5 ms. What the screens paint from lives on this side (the session,
//! the service's journal, the notifications), so the rebuilt UI comes up with it
//! and lands back on the page the user left, in a window where that one was
//! ([`Placement`]).
//!
//! What each engine adds to that:
//!
//! - **WebView2** also has a knob: asked for a low memory target while hidden it
//!   comes down to 60 MB, which covers the time until the window goes.
//! - **WebKitGTK** has nothing like it, and crashes on its way out unless it is
//!   killed first (`end_web_process`). 7 MB stay, the network process.
//! - **WKWebView** (macOS) has no knob either and needs no kill. Untried on a
//!   real Mac.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;
#[cfg(any(windows, target_os = "linux", test))]
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[cfg(windows)]
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2ProcessFailedEventArgs, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_REASON,
};

pub const MAIN_LABEL: &str = "main";

/// How long we wait for the frontend before showing the window ourselves.
///
/// With the window hidden by default, a frontend that never mounts (a throw in the
/// bootstrap, like the v1.2.1 i18n bug) no longer leaves a white window: it leaves
/// an **invisible** app, which from outside looks far too much like "it doesn't
/// start". This deadline guarantees there is always something on screen, even if it
/// is the broken page, which is what the user can report.
const FALLBACK_SHOW_AFTER: Duration = Duration::from_secs(8);

/// How long a hidden window keeps its webview. Long enough that closing the window
/// to glance at something and opening it again never pays a rebuild.
const RELEASE_AFTER: Duration = Duration::from_secs(60);

/// The longest a press of the shortcut waits for the page to paint at full screen's
/// size before the window is shown as it is.
const PAINT_GRACE: Duration = Duration::from_millis(250);

/// Tells [`window_painted`] once the page has drawn a frame as wide as the screen.
/// The first of the two frames is the one being drawn, the second means it is done.
const REPORT_PAINTED: &str = r#"(() => {
  const frame = requestAnimationFrame;
  const look = () =>
    innerWidth < screen.width
      ? frame(look)
      : frame(() => frame(() => __TAURI_INTERNALS__.invoke("window_painted")));
  look();
})()"#;

/// Rebuilds a dead engine gets within [`RECOVERY_WINDOW`]. A runtime that dies on
/// every start would otherwise rebuild the window in a loop for as long as the app
/// runs.
#[cfg(any(windows, target_os = "linux", test))]
const MAX_RECOVERIES: usize = 3;
#[cfg(any(windows, target_os = "linux", test))]
const RECOVERY_WINDOW: Duration = Duration::from_secs(10 * 60);

// ---- size

/// The main window's size when it opens, in logical px, and `tauri.conf.json`'s
/// too. Big on purpose: the console scales with the window (`--u` in
/// `console.css`), so a bigger window is more room around the same few things,
/// not more things.
const OPEN_SIZE: (f64, f64) = (1600.0, 1000.0);

/// The most of its screen's free area the window takes when it opens. Only a
/// small screen brings it down: a Deck is 1280x800, and a 4K TV at 300 % is
/// 1280x720 in logical px. A 1080p screen keeps the whole size.
const SCREEN_SHARE: f64 = 0.95;

/// [`OPEN_SIZE`] within [`SCREEN_SHARE`] of a free area this big (logical px).
fn fitted(area: (f64, f64)) -> (f64, f64) {
    if area.0 <= 0.0 || area.1 <= 0.0 {
        return OPEN_SIZE;
    }
    (
        OPEN_SIZE.0.min((area.0 * SCREEN_SHARE).floor()),
        OPEN_SIZE.1.min((area.1 * SCREEN_SHARE).floor()),
    )
}

/// Brings the main window down to fit its screen, before it is first shown:
/// the screen it is on, else the primary one, else (Wayland names neither
/// before the window is mapped) the smallest, so it fits whichever it is.
pub(crate) fn fit_to_screen(window: &WebviewWindow) {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| {
            window
                .available_monitors()
                .ok()?
                .into_iter()
                .min_by_key(|m| u64::from(m.size().width) * u64::from(m.size().height))
        });
    let Some(monitor) = monitor else { return };
    let scale = monitor.scale_factor();
    let area = monitor.work_area().size;
    let size = fitted((
        f64::from(area.width) / scale,
        f64::from(area.height) / scale,
    ));
    if size == OPEN_SIZE {
        return;
    }
    match window.set_size(tauri::LogicalSize::new(size.0, size.1)) {
        Ok(()) => tracing::info!(
            width = size.0,
            height = size.1,
            "window: brought down to fit its screen"
        ),
        Err(e) => tracing::warn!(error = %e, "window: could not fit the screen"),
    }
}

/// Where the main window was when it was hidden, for the one rebuilt after it: the
/// new one is born from `tauri.conf.json`, centred and at [`OPEN_SIZE`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    maximized: bool,
}

impl Placement {
    fn of(window: &WebviewWindow) -> Option<Self> {
        Some(Self {
            position: window.outer_position().ok()?,
            size: window.inner_size().ok()?,
            maximized: window.is_maximized().unwrap_or(false),
        })
    }

    /// Whether its middle falls on one of these screens. The one it was on may
    /// have been unplugged since.
    fn is_on(&self, screens: &[(PhysicalPosition<i32>, PhysicalSize<u32>)]) -> bool {
        let x = i64::from(self.position.x) + i64::from(self.size.width / 2);
        let y = i64::from(self.position.y) + i64::from(self.size.height / 2);
        screens.iter().any(|(at, size)| {
            let (left, top) = (i64::from(at.x), i64::from(at.y));
            (left..left + i64::from(size.width)).contains(&x)
                && (top..top + i64::from(size.height)).contains(&y)
        })
    }

    fn apply(&self, window: &WebviewWindow) {
        let screens: Vec<_> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| (*m.position(), *m.size()))
            .collect();
        if !self.is_on(&screens) {
            return;
        }
        // The position goes first: a screen with another scale resizes the window
        // that lands on it.
        let _ = window.set_position(self.position);
        if !self.maximized {
            let _ = window.set_size(self.size);
            return;
        }
        // Its size is the screen's, and must not be what it goes back to.
        let _ = window.center();
        let _ = window.maximize();
    }
}

/// Decides whether the window should be shown on this start.
///
/// Starting silently (autostart with `--silent` plus `start_minimised`) is the only
/// legitimate reason to stay hidden: there the app lives in the tray until the user
/// opens it. It is resolved once in `setup()` because it depends on the process's
/// arguments, not on the UI's state.
#[derive(Debug, Default)]
pub struct StartHidden(AtomicBool);

impl StartHidden {
    pub fn set(&self, hidden: bool) {
        self.0.store(hidden, Ordering::Relaxed);
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[cfg(any(windows, target_os = "linux", test))]
#[derive(Debug, Default)]
struct RecoveryBudget(Mutex<Vec<Instant>>);

#[cfg(any(windows, target_os = "linux", test))]
impl RecoveryBudget {
    fn take(&self, now: Instant) -> bool {
        let mut recent = self.0.lock().unwrap();
        recent.retain(|&at| now.saturating_duration_since(at) < RECOVERY_WINDOW);
        if recent.len() >= MAX_RECOVERIES {
            return false;
        }
        recent.push(now);
        true
    }
}

/// What outlives the windows themselves.
#[derive(Debug, Default)]
pub struct WindowLife {
    /// Bumped whenever a window is shown or hidden: a release armed by an older
    /// hide finds a different number and leaves the window alone.
    main_epoch: AtomicU64,
    /// Set when the main window is rebuilt. The UI reads it once, through
    /// [`ui_ready`], to land back where the user was instead of on the start page.
    reopened: AtomicBool,
    /// Set just before this module drops a window, so the "last window closed"
    /// that follows is not taken for the user quitting.
    releasing: AtomicBool,
    /// The main window is being built again. Whoever asks for it meanwhile finds
    /// none, and must not start a second one.
    rebuilding: AtomicBool,
    /// Where the main window was the last time it was hidden.
    placement: Mutex<Option<Placement>>,
    /// Games running right now, per the service. With a shortcut set, the main
    /// window is kept loaded while any is.
    pub(crate) games: AtomicUsize,
    /// The shortcut that brings the app over a game (`hotkey_bind`), when set.
    pub(crate) hotkey_accel: Mutex<Option<String>>,
    /// It is the shortcut that put the window in full screen, and not the user.
    pub(crate) hotkey_fullscreen: AtomicBool,
    /// The page has painted at the size it was asked to ([`window_painted`]).
    painted: tokio::sync::Notify,
    /// The page listens to the tray. Set by [`window_take_intent`], which it calls
    /// right after registering its listeners, and not by [`ui_ready`], which comes
    /// at the start of the mount. Cleared before a page loads. Read and set with
    /// `pending_intent` locked, so an action is either kept for the page or heard.
    page_ready: AtomicBool,
    /// A tray action for a UI that had to be rebuilt first, and so had no listener
    /// yet when it was sent.
    pending_intent: Mutex<Option<String>>,
    #[cfg(any(windows, target_os = "linux"))]
    recoveries: RecoveryBudget,
}

impl WindowLife {
    fn bump(&self) -> u64 {
        self.main_epoch.fetch_add(1, Ordering::SeqCst) + 1
    }
}

/// Muestra la ventana principal salvo que este arranque sea silencioso.
fn show_main(app: &AppHandle) {
    if app.state::<StartHidden>().get() {
        return;
    }
    if let Some(w) = app.get_webview_window(MAIN_LABEL) {
        let _ = w.show();
        // Without this the window appears behind on some Linux compositors when the
        // start was slow: another window took the focus while we were still hidden.
        let _ = w.set_focus();
    }
}

/// The frontend has painted its first frame and the window can be shown.
///
/// Idempotent: `show()` on an already visible window does nothing, so it does not
/// matter if the fallback got there first. Answers whether this window was rebuilt
/// after being released, so the UI knows to go back to the page it was on.
#[tauri::command]
pub fn ui_ready(app: AppHandle) -> bool {
    show_main(&app);
    app.state::<WindowLife>()
        .reopened
        .swap(false, Ordering::SeqCst)
}

/// Red de seguridad: si el frontend no ha llamado a [`ui_ready`] dentro de
/// [`FALLBACK_SHOW_AFTER`], mostramos la ventana igualmente.
pub fn spawn_fallback_show(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FALLBACK_SHOW_AFTER).await;
        let already_visible = app
            .get_webview_window(MAIN_LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if already_visible || app.state::<StartHidden>().get() {
            return;
        }
        tracing::warn!(
            "the frontend never signalled ui_ready; showing the window anyway \
             (the UI is probably broken)"
        );
        show_main(&app);
    });
}

/// Marca este arranque como silencioso: la ventana se queda oculta hasta que
/// el usuario la invoque desde la bandeja. A window that starts in the tray is a
/// hidden window from its first second, and gets treated as one.
pub fn mark_start_hidden(app: &AppHandle, hidden: bool) {
    app.state::<StartHidden>().set(hidden);
    if hidden {
        if let Some(window) = app.get_webview_window(MAIN_LABEL) {
            background(app, &window, MAIN_LABEL);
        }
    }
}

/// Shows the main window, rebuilding it first if it was released while hidden.
/// Every way of bringing the window back goes through here: the tray, a second
/// launch, a deep link, the login loopback.
pub fn reveal_main(app: &AppHandle) {
    reveal(app, false);
}

/// [`reveal_main`], full screen when it is the shortcut asking (`over_game`).
fn reveal(app: &AppHandle, over_game: bool) {
    // Whoever asks for the window wants it, silent start or not.
    app.state::<StartHidden>().set(false);
    let life = app.state::<WindowLife>();
    if life.releasing.load(Ordering::SeqCst) {
        // `release_later` already queued `destroy()` on the dying window (and on
        // Linux killed its web process): wait off the event loop until the label
        // clears, then rebuild cleanly instead of showing a dying window.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            for _ in 0..40 {
                if app.get_webview_window(MAIN_LABEL).is_none()
                    && !app.state::<WindowLife>().releasing.load(Ordering::SeqCst)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            reveal(&app, over_game);
        });
        return;
    }
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        put_in_front(app, &window, over_game, true);
        return;
    }
    if life.rebuilding.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let rebuild = move || {
        let rebuilt = rebuild_main(&app);
        app.state::<WindowLife>()
            .rebuilding
            .store(false, Ordering::SeqCst);
        match rebuilt {
            Ok(window) => put_in_front(&app, &window, over_game, false),
            Err(e) => tracing::error!(error = %e, "window: couldn't rebuild the main window"),
        }
    };
    // Not on this thread on Windows: it may be the event loop's, inside the handler
    // of the tray or of the shortcut, and WebView2 only comes up while that loop
    // keeps turning.
    #[cfg(windows)]
    tauri::async_runtime::spawn_blocking(rebuild);
    #[cfg(not(windows))]
    rebuild();
}

/// `loaded` is whether its page is up: a window just rebuilt is shown without it.
fn put_in_front(app: &AppHandle, window: &WebviewWindow, over_game: bool, loaded: bool) {
    foreground(app, window);
    let _ = window.unminimize();
    // Sized while still hidden: shown first, the window is seen at its own size and
    // then growing. A Mac only takes a window full screen once it is on screen.
    if cfg!(target_os = "macos") {
        let _ = window.show();
        size_for(app, window, over_game);
        let _ = window.set_focus();
        return;
    }
    let grew = size_for(app, window, over_game);
    // Only WebView2 paints for a window nobody sees yet. WebKitGTK waits for it.
    let paints_hidden = cfg!(windows) && loaded;
    if !(grew && paints_hidden) || window.eval(REPORT_PAINTED).is_err() {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    // Its page is still the small one: shown now, it would be seen in a corner.
    let (app, window) = (app.clone(), window.clone());
    tauri::async_runtime::spawn(async move {
        let life = app.state::<WindowLife>();
        let _ = tokio::time::timeout(PAINT_GRACE, life.painted.notified()).await;
        // Sent back while it waited: `stash_main` says so here.
        if !app.state::<StartHidden>().get() {
            let _ = window.show();
            let _ = window.set_focus();
        }
    });
}

/// The page has painted at full screen's size ([`REPORT_PAINTED`]).
#[tauri::command]
pub fn window_painted(app: AppHandle) {
    app.state::<WindowLife>().painted.notify_one();
}

/// Full screen for the shortcut, and back to its own size for whoever else brings
/// up a window the shortcut left full screen when it hid it. Answers whether it has
/// just gone full screen.
fn size_for(app: &AppHandle, window: &WebviewWindow, over_game: bool) -> bool {
    let life = app.state::<WindowLife>();
    if over_game {
        let mut already = window.is_fullscreen().unwrap_or(false);
        // A game may have changed the resolution since the window was hidden, and
        // Windows leaves it at the old one.
        if cfg!(windows) && already && !fills_its_screen(window) {
            let _ = window.set_fullscreen(false);
            already = false;
        }
        let grew = !already && window.set_fullscreen(true).is_ok();
        if grew {
            life.hotkey_fullscreen.store(true, Ordering::SeqCst);
        }
        return grew;
    }
    if window.is_visible().unwrap_or(false) || !life.hotkey_fullscreen.swap(false, Ordering::SeqCst)
    {
        return false;
    }
    let _ = window.set_fullscreen(false);
    // GTK would map it at full screen's size.
    #[cfg(target_os = "linux")]
    {
        let placement = *life.placement.lock().unwrap();
        if let Some(placement) = placement.filter(|p| !p.maximized) {
            let _ = window.set_size(placement.size);
        }
    }
    false
}

fn fills_its_screen(window: &WebviewWindow) -> bool {
    match (window.current_monitor(), window.outer_size()) {
        (Ok(Some(screen)), Ok(size)) => size == *screen.size(),
        _ => true,
    }
}

/// Hides the main window, and gives its webview back if it stays hidden.
pub fn stash_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_LABEL) else {
        return;
    };
    let life = app.state::<WindowLife>();
    if !life.hotkey_fullscreen.load(Ordering::SeqCst) {
        // Out of the shortcut's full screen it is still where the last hide left it.
        if window.is_visible().unwrap_or(false) {
            *life.placement.lock().unwrap() = Placement::of(&window);
        }
    } else if cfg!(target_os = "macos") {
        life.hotkey_fullscreen.store(false, Ordering::SeqCst);
        let _ = window.set_fullscreen(false);
    }
    // Anywhere else it is hidden as it is, full screen, for the next press to find
    // it that size. Leaving full screen here would be seen, and on Windows it also
    // undoes the hide: the window goes back on screen with tao taking it for hidden,
    // and nothing can hide it again.

    // A page still loading would bring the window back when it is done (`ui_ready`).
    app.state::<StartHidden>().set(true);
    let _ = window.hide();
    background(app, &window, MAIN_LABEL);
}

/// A tray action for the main UI (`tray://<intent>`), bringing the window up. When
/// the window had to be rebuilt the UI isn't listening yet, so the action waits in
/// [`window_take_intent`] instead of being emitted into nothing.
pub fn send_intent(app: &AppHandle, intent: &str) {
    send_and_reveal(app, intent, false);
}

/// [`send_intent`] for the shortcut: the window comes up full screen.
pub(crate) fn send_intent_over_game(app: &AppHandle, intent: &str) {
    send_and_reveal(app, intent, true);
}

fn send_and_reveal(app: &AppHandle, intent: &str, over_game: bool) {
    let life = app.state::<WindowLife>();
    let gone = app.get_webview_window(MAIN_LABEL).is_none();
    let buffer = {
        let mut pending = life.pending_intent.lock().unwrap();
        let buffer = gone
            || life.releasing.load(Ordering::SeqCst)
            || !life.page_ready.load(Ordering::SeqCst);
        if buffer {
            *pending = Some(intent.to_string());
        }
        buffer
    };
    reveal(app, over_game);
    if !buffer {
        let _ = app.emit(&format!("tray://{intent}"), ());
    }
}

#[tauri::command]
pub fn window_take_intent(app: AppHandle) -> Option<String> {
    let life = app.state::<WindowLife>();
    let mut pending = life.pending_intent.lock().unwrap();
    life.page_ready.store(true, Ordering::SeqCst);
    pending.take()
}

/// `true` when the app must keep running although its last window just closed:
/// this module dropped it to save memory, the user didn't close anything.
pub fn keep_running_after_last_window(app: &AppHandle) -> bool {
    app.state::<WindowLife>()
        .releasing
        .swap(false, Ordering::SeqCst)
}

/// A window with the focus is on screen, whatever path showed it: if that path
/// skipped `reveal_main`, its webview comes out of the background here.
pub(crate) fn focused(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    // WebView2 takes the focus as it is created, hidden or not. Believed, a start in
    // the tray kept its webview for good, at a visible one's memory.
    if window.is_visible().unwrap_or(true) {
        foreground(app, &window);
    }
}

/// A window has come back on screen, or is about to.
fn foreground(app: &AppHandle, window: &WebviewWindow) {
    app.state::<WindowLife>().bump();
    set_backgrounded(window, false);
    set_in_dock(app, true);
}

/// A window has just been hidden: what it does with its memory (the module docs).
pub(crate) fn background(app: &AppHandle, window: &WebviewWindow, label: &'static str) {
    let epoch = app.state::<WindowLife>().bump();
    set_backgrounded(window, true);
    if label == MAIN_LABEL {
        set_in_dock(app, false);
    }
    release_later(app.clone(), label, epoch);
}

/// The Dock icon follows the main window, the way the taskbar button does on
/// Windows and Linux: hidden to the menu bar, Hoard leaves the Dock and Cmd+Tab,
/// and comes back with the window (#134).
#[cfg(target_os = "macos")]
fn set_in_dock(app: &AppHandle, visible: bool) {
    // Only on a change, not on every focus: tao drops a hide that comes within a
    // second of a show (a quick hide and show leaves macOS with two Dock icons),
    // so a show per focus would swallow the close that follows it.
    static IN_DOCK: AtomicBool = AtomicBool::new(true);
    if IN_DOCK.swap(visible, Ordering::SeqCst) == visible {
        return;
    }
    if let Err(e) = app.set_dock_visibility(visible) {
        tracing::warn!(error = %e, visible, "window: couldn't change the Dock icon");
    }
}

#[cfg(not(target_os = "macos"))]
fn set_in_dock(_app: &AppHandle, _visible: bool) {}

/// Builds the main window again from its `tauri.conf.json` entry, the one it was
/// born from at startup.
fn rebuild_main(app: &AppHandle) -> Result<WebviewWindow, String> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_LABEL)
        .cloned()
        .ok_or("no main window in tauri.conf.json")?;
    let life = app.state::<WindowLife>();
    // Before the page exists: afterwards, a quick one has already said it listens.
    life.page_ready.store(false, Ordering::SeqCst);
    let window = tauri::WebviewWindowBuilder::from_config(app, &config)
        .and_then(|b| b.build())
        .map_err(|e| e.to_string())?;
    // As at startup (`lib.rs`): a rebuilt window is born decorated, from the same
    // `tauri.conf.json` entry, so it needs the same answer applied again. It is
    // also where a change to the switch in Settings lands, since the window the
    // user was looking at keeps the bar it opened with.
    crate::titlebar::apply(app, &window);
    fit_to_screen(&window);
    let placement = *life.placement.lock().unwrap();
    if let Some(placement) = placement {
        placement.apply(&window);
    }
    #[cfg(any(windows, target_os = "linux"))]
    watch_engine(&window);
    life.reopened.store(true, Ordering::SeqCst);
    tracing::info!("window: main window rebuilt");
    Ok(window)
}

fn release_after() -> Duration {
    // For trying the release by hand without the wait.
    std::env::var("HOARD_RELEASE_HIDDEN_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs)
        .unwrap_or(RELEASE_AFTER)
}

fn release_later(app: AppHandle, label: &'static str, epoch: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(release_after()).await;
        let life = app.state::<WindowLife>();
        if life.main_epoch.load(Ordering::SeqCst) != epoch {
            return;
        }
        // The window stays while a game is on and a shortcut can call it, so the
        // next Alt+H is instant; `hotkey::game_stopped` arms this again when the
        // last one ends.
        if life.games.load(Ordering::SeqCst) > 0 && life.hotkey_accel.lock().unwrap().is_some() {
            return;
        }
        let Some(window) = app.get_webview_window(label) else {
            return;
        };
        if window.is_visible().unwrap_or(true) {
            return;
        }
        if life
            .releasing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        // Re-check after claiming `releasing` so a concurrent `reveal()` that
        // bumped `main_epoch` or showed the window cannot have its window killed.
        if life.main_epoch.load(Ordering::SeqCst) != epoch || window.is_visible().unwrap_or(true) {
            life.releasing.store(false, Ordering::SeqCst);
            return;
        }
        tracing::info!(
            label,
            "window: dropping a webview that has been hidden for a while"
        );
        #[cfg(target_os = "linux")]
        end_web_process(&window);
        if window.destroy().is_err() {
            life.releasing.store(false, Ordering::SeqCst);
        }
    });
}

#[cfg(windows)]
fn set_backgrounded(window: &WebviewWindow, background: bool) {
    let _ = window.with_webview(move |webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;
        let controller = webview.controller();
        let _ = controller.SetIsVisible(!background);
        let level = if background {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // A runtime too old for `_19` doesn't know the knob and keeps its memory.
        if let Ok(core) = controller
            .CoreWebView2()
            .and_then(|c| c.cast::<ICoreWebView2_19>())
        {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
}

#[cfg(not(windows))]
fn set_backgrounded(_window: &WebviewWindow, _background: bool) {}

/// Kills the web process under `window` before the window, or the app, goes.
///
/// Let go on its own, WebKitGTK 2.52's web process runs its exit-time
/// destructors, and `GBMDevice::~GBMDevice` frees into Mesa's GBM teardown
/// (`_gbm_device_destroy`, `dri_destroy`) on a heap that is already damaged:
/// glibc aborts (`corrupted double-linked list`, `free(): corrupted unsorted
/// chunks`) and Ubuntu shows its crash dialog. Caught on an Intel + NVIDIA
/// laptop with Mesa 26.0.8 (25-11-2026): 2 of 2 quits from the tray, 1 of 5
/// hidden windows released, 1 of 9 scripted quits; Fedora has the same stack
/// against 2.52.3. Killed through WebKit's own API, which sends SIGKILL, those
/// destructors never run, and the page saves nothing on its way out.
#[cfg(target_os = "linux")]
pub(crate) fn end_web_process(window: &WebviewWindow) {
    use webkit2gtk::WebViewExt;
    if let Err(e) = window.with_webview(|webview| webview.inner().terminate_web_process()) {
        tracing::debug!(error = %e, "webkit: couldn't reach the webview to end it");
    }
}

/// [`end_web_process`] for every window, just before the app exits.
pub(crate) fn end_web_processes(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    for window in app.webview_windows().values() {
        end_web_process(window);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

/// Whether the page is painted without a GPU (`tagPaint`, `os.ts`). On Windows
/// the page finds out by itself, and a Mac always has one.
#[tauri::command]
pub async fn window_paints_on_cpu(window: WebviewWindow) -> bool {
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let asked = window.with_webview(move |webview| {
            let _ = tx.send(crate::graphics::paints_on_cpu(&webview.inner()));
        });
        let on_cpu = asked.is_ok() && rx.await.unwrap_or(false);
        tracing::info!(on_cpu, "graphics: asked who paints the page");
        on_cpu
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}

/// Reloads the main page when WebKitGTK's web process dies under it. WebKitGTK
/// does not bring a page back by itself: the window stays on its last frame, or
/// blank, until the user quits. The same budget as WebView2's recovery keeps an
/// engine that dies on every load from reloading in a loop.
///
/// The reload goes through a task, not the signal: this runs on the GTK thread,
/// where asking Tauri about a window waits on that same thread. And a window this
/// module dropped (`release_later`) is gone by then, so a web process that dies
/// on its way out is left alone.
#[cfg(target_os = "linux")]
pub(crate) fn watch_engine(window: &WebviewWindow) {
    use webkit2gtk::{WebProcessTerminationReason, WebViewExt};
    let app = window.app_handle().clone();
    let label = window.label().to_string();
    let watched = window.with_webview(move |webview| {
        let view = webview.inner();
        if label == MAIN_LABEL {
            crate::graphics::watch_paint(&view, app.clone());
        }
        view.connect_web_process_terminated(move |_, reason| {
            // Ours: `end_web_process`, on the way out.
            if reason == WebProcessTerminationReason::TerminatedByApi {
                tracing::debug!(window = %label, "webkit: web process ended");
                return;
            }
            tracing::warn!(window = %label, ?reason, "webkit: the web process died");
            if label != MAIN_LABEL {
                return;
            }
            let crashed = reason == WebProcessTerminationReason::Crashed;
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let life = app.state::<WindowLife>();
                let Some(window) = app.get_webview_window(MAIN_LABEL) else {
                    return;
                };
                if life.releasing.load(Ordering::SeqCst) {
                    return;
                }
                // Twice on the NVIDIA GPU path: off it, through a restart.
                if crashed
                    && crate::graphics::crash_counts()
                    && crate::graphics::fail_over(&app, "the web process crashed twice").await
                {
                    return;
                }
                if !life.recoveries.take(Instant::now()) {
                    tracing::error!(
                        "webkit: the web process keeps dying, leaving the window as it is"
                    );
                    return;
                }
                life.reopened.store(true, Ordering::SeqCst);
                match window.reload() {
                    Ok(()) => {
                        tracing::info!("webkit: page reloaded after its web process died")
                    }
                    Err(e) => tracing::error!(error = %e, "webkit: couldn't reload the page"),
                }
            });
        });
    });
    if let Err(e) = watched {
        tracing::warn!(error = %e, "webkit: couldn't reach the webview to watch it");
    }
}

/// Logs every WebView2 process that dies under `window`, with what the engine says
/// about it, and one line when the engine comes up. The deaths that take the window
/// down go on to [`recover`].
///
/// On 14-09 the browser process went two seconds after a start and the window stayed
/// black until the user quit. All the log had was a `0x8007139F` for each emit that
/// followed, and Crashpad had already uploaded its dump and deleted it: there was no
/// way left to tell which process died, or why.
#[cfg(windows)]
pub(crate) fn watch_engine(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let label = window.label().to_string();
    let watched = window.with_webview(move |webview| unsafe {
        let core = match webview.controller().CoreWebView2() {
            Ok(core) => core,
            Err(e) => {
                tracing::warn!(window = %label, error = %e, "webview2: no engine to watch");
                return;
            }
        };
        let mut browser_pid = 0u32;
        let _ = core.BrowserProcessId(&mut browser_pid);
        let mut version = windows_core::PWSTR::null();
        let version = match webview.environment().BrowserVersionString(&mut version) {
            Ok(()) => webview2_com::take_pwstr(version),
            Err(_) => String::new(),
        };
        tracing::info!(window = %label, browser_pid, %version, "webview2: engine up");

        let failed = label.clone();
        let handler =
            webview2_com::ProcessFailedEventHandler::create(Box::new(move |core, args| {
                if let Some(args) = args {
                    let kind = log_process_failed(&failed, &args);
                    recover(&app, &failed, kind, core);
                }
                Ok(())
            }));
        let mut token = 0i64;
        if let Err(e) = core.add_ProcessFailed(&handler, &mut token) {
            tracing::warn!(
                window = %label, error = %e,
                "webview2: couldn't watch the engine's processes"
            );
        }
    });
    if let Err(e) = watched {
        tracing::warn!(error = %e, "webview2: couldn't reach the webview to watch it");
    }
}

#[cfg(windows)]
fn log_process_failed(
    label: &str,
    args: &ICoreWebView2ProcessFailedEventArgs,
) -> COREWEBVIEW2_PROCESS_FAILED_KIND {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2ProcessFailedEventArgs2, ICoreWebView2ProcessFailedEventArgs3,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    use windows_core::Interface;

    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
    // Reason, exit code and module came with later runtimes; an old one only gives
    // the kind, and -1 keeps it from reading as a real reason.
    let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON(-1);
    let mut exit_code = 0i32;
    let mut process = String::new();
    let mut module = String::new();
    unsafe {
        let _ = args.ProcessFailedKind(&mut kind);
        if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
            let _ = args.Reason(&mut reason);
            let _ = args.ExitCode(&mut exit_code);
            let mut text = windows_core::PWSTR::null();
            if args.ProcessDescription(&mut text).is_ok() {
                process = webview2_com::take_pwstr(text);
            }
        }
        if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs3>() {
            let mut text = windows_core::PWSTR::null();
            if args.FailureSourceModulePath(&mut text).is_ok() {
                module = webview2_com::take_pwstr(text);
            }
        }
    }
    // The browser and the page's renderer take the window down with them; GPU,
    // utility and the rest the engine restarts on its own.
    let takes_the_window = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
        || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
    let exit_code = format!("0x{:08X}", exit_code as u32);
    let (name, reason) = (kind_name(kind), reason_name(reason));
    if takes_the_window {
        tracing::error!(
            window = label, kind = name, reason, %exit_code, %process, %module,
            "webview2: an engine process died"
        );
    } else {
        tracing::warn!(
            window = label, kind = name, reason, %exit_code, %process, %module,
            "webview2: an engine process died"
        );
    }
    kind
}

/// Brings the main window back from a dead engine process. WebView2 doesn't restart
/// its browser process by itself: left alone, the window stays black until the user
/// quits, and every emit fails with `0x8007139F`.
#[cfg(windows)]
fn recover(
    app: &AppHandle,
    label: &str,
    kind: COREWEBVIEW2_PROCESS_FAILED_KIND,
    core: Option<ICoreWebView2>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    let browser = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
    let renderer = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
    if label != MAIN_LABEL || !(browser || renderer) {
        return;
    }
    let life = app.state::<WindowLife>();
    if !life.recoveries.take(Instant::now()) {
        tracing::error!("webview2: the engine keeps dying, leaving the window as it is");
        return;
    }
    if renderer {
        // The browser lives on, and the window with it: a reload gets a new renderer.
        life.reopened.store(true, Ordering::SeqCst);
        life.page_ready.store(false, Ordering::SeqCst);
        match core.map(|core| unsafe { core.Reload() }) {
            Some(Ok(())) => tracing::info!("webview2: page reloaded after its renderer died"),
            Some(Err(e)) => tracing::error!(error = %e, "webview2: couldn't reload the page"),
            None => {}
        }
        return;
    }
    // Not from inside the engine's own callback: the window it came through is about
    // to go.
    let app = app.clone();
    tauri::async_runtime::spawn(async move { rebuild_dead_main(&app).await });
}

#[cfg(windows)]
async fn rebuild_dead_main(app: &AppHandle) {
    let life = app.state::<WindowLife>();
    let Some(dead) = app.get_webview_window(MAIN_LABEL) else {
        return;
    };
    if life
        .rebuilding
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let was_visible = dead.is_visible().unwrap_or(false);
    // The new window is not born full screen, whatever the shortcut had done.
    if was_visible && !life.hotkey_fullscreen.swap(false, Ordering::SeqCst) {
        *life.placement.lock().unwrap() = Placement::of(&dead);
    }
    life.releasing.store(true, Ordering::SeqCst);
    if let Err(e) = dead.destroy() {
        life.releasing.store(false, Ordering::SeqCst);
        life.rebuilding.store(false, Ordering::SeqCst);
        tracing::error!(error = %e, "webview2: couldn't drop the dead window");
        return;
    }
    // `destroy` only queues the close; the label stays taken until the event loop
    // gets to it, and building "main" before that fails.
    for _ in 0..40 {
        if app.get_webview_window(MAIN_LABEL).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // If the user opened Hoard during the wait, `reveal()` cleared `StartHidden`;
    // honour that instead of re-hiding based on the stale `was_visible`.
    let stay_hidden = !was_visible && app.state::<StartHidden>().get();
    let app_for_build = app.clone();
    let rebuilt = tauri::async_runtime::spawn_blocking(move || rebuild_main(&app_for_build))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    life.rebuilding.store(false, Ordering::SeqCst);
    match rebuilt {
        Ok(window) if stay_hidden => background(app, &window, MAIN_LABEL),
        Ok(window) => put_in_front(app, &window, false, false),
        Err(e) => tracing::error!(error = %e, "window: couldn't rebuild the main window"),
    }
    // Spent already if the dead window was the last one; if the HUD outlived it, it
    // wasn't.
    life.releasing.store(false, Ordering::SeqCst);
}

#[cfg(windows)]
fn kind_name(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> &'static str {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "browser",
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "renderer",
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "renderer unresponsive",
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "frame renderer",
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "gpu",
        COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED => "utility",
        COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED => "sandbox helper",
        _ => "other",
    }
}

#[cfg(windows)]
fn reason_name(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> &'static str {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    match reason {
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED => "unexpected",
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => "unresponsive",
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => "terminated",
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => "crashed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => "launch failed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => "out of memory",
        COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => "profile deleted",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        fitted, Placement, RecoveryBudget, StartHidden, WindowLife, MAX_RECOVERIES, OPEN_SIZE,
        RECOVERY_WINDOW,
    };
    use std::time::{Duration, Instant};
    use tauri::{PhysicalPosition, PhysicalSize};

    #[test]
    fn recoveries_run_out_and_come_back() {
        let budget = RecoveryBudget::default();
        let start = Instant::now();
        for _ in 0..MAX_RECOVERIES {
            assert!(budget.take(start));
        }
        assert!(!budget.take(start + Duration::from_secs(1)));
        // Once the first ones fall out of the window there is room again.
        assert!(budget.take(start + RECOVERY_WINDOW));
    }

    #[test]
    fn the_window_opens_big_and_only_shrinks_to_fit() {
        assert_eq!(fitted((1920.0, 1080.0)), (1600.0, 1000.0));
        assert_eq!(fitted((2560.0, 1400.0)), (1600.0, 1000.0));
        // A Deck, and a 4K TV at 300 %.
        assert_eq!(fitted((1280.0, 800.0)), (1216.0, 760.0));
        assert_eq!(fitted((1280.0, 720.0)), (1216.0, 684.0));
        // A screen that reports nothing keeps the size.
        assert_eq!(fitted((0.0, 0.0)), OPEN_SIZE);
    }

    #[test]
    fn a_window_goes_back_only_to_a_screen_that_is_still_there() {
        let at = |x, y| Placement {
            position: PhysicalPosition::new(x, y),
            size: PhysicalSize::new(1600, 1000),
            maximized: false,
        };
        let main = (PhysicalPosition::new(0, 0), PhysicalSize::new(1920, 1080));
        let left = (
            PhysicalPosition::new(-2560, 0),
            PhysicalSize::new(2560, 1440),
        );
        assert!(at(160, 40).is_on(&[main]));
        // Maximized windows hang a few pixels over the edges on Windows.
        assert!(at(-8, -8).is_on(&[main]));
        assert!(at(-2400, 100).is_on(&[main, left]));
        assert!(!at(-2400, 100).is_on(&[main]));
        assert!(!at(160, 40).is_on(&[]));
    }

    #[test]
    fn start_hidden_defaults_to_showing_the_window() {
        assert!(!StartHidden::default().get());
    }

    #[test]
    fn start_hidden_round_trips() {
        let flag = StartHidden::default();
        flag.set(true);
        assert!(flag.get());
        flag.set(false);
        assert!(!flag.get());
    }

    #[test]
    fn a_release_armed_before_the_window_was_used_again_is_stale() {
        let life = WindowLife::default();
        let armed = life.bump();
        // Shown and hidden again before the timer fired: a newer epoch.
        life.bump();
        assert_ne!(
            life.main_epoch.load(std::sync::atomic::Ordering::SeqCst),
            armed
        );
    }
}
