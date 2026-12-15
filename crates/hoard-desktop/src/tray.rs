//! The system tray: the always-visible "Hoard is alive" surface.
//!
//! We render a 32×32 monochrome icon with a small status dot in the
//! bottom-right corner. The dot is colour-coded so the user can glance at the
//! menu bar / system tray and immediately know what the agent is doing:
//!
//! - **idle** (zinc): agent is up, nothing in flight.
//! - **running** (sky): the user is playing a tracked game.
//! - **uploading** (amber): a backup is in progress.
//! - **ok** (emerald): a backup just succeeded; reverts to idle after a beat.
//! - **error** (red): the last backup failed.
//!
//! The base image is the bundled app icon (embedded at compile time), so the
//! tray always matches the current branding. The status dot is composited
//! onto it at runtime in the bottom-right quarter. On macOS the icon is
//! registered as a *template* (the OS paints only its alpha, in the menu bar's
//! text colour), so it gets a glyph of its own, [`MENU_BAR_PNG`], the dot is
//! skipped there and the state lives in the tooltip instead.
//!
//! At Christmas the icon wears the same hat as the H inside the app, or the
//! Three Kings' crown on the 5th and 6th of January, and so does the window's
//! own icon (the taskbar's, Alt+Tab's). The UI decides when, since the season
//! and the user's switch for it live there, and says so with `set_dress`.
//!
//! The tray menu carries: Show Hoard, Back up everything now, Open Settings,
//! Sign out, Quit, in the user's language (`tray_text`). Left-click the icon to
//! toggle the main window.

use std::sync::Mutex;

use hoardd::notify::text::Lang;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{image::Image, AppHandle, Manager};

use crate::tray_text::{self, TrayText};

/// State the tray icon can display. A single enum keeps the colour table in
/// one place and out of the rendering helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Idle,
    Running,
    Uploading,
    Ok,
    Error,
    Offline,
}

impl TrayState {
    /// RGBA tuple for the status dot. Picked to match Tailwind's 400-weight
    /// palette so the desktop chrome and the in-app pills feel consistent.
    fn dot_rgba(self) -> [u8; 4] {
        match self {
            // zinc-500
            TrayState::Idle => [113, 113, 122, 255],
            // sky-400
            TrayState::Running => [56, 189, 248, 255],
            // amber-400
            TrayState::Uploading => [251, 191, 36, 255],
            // emerald-400
            TrayState::Ok => [52, 211, 153, 255],
            // red-400
            TrayState::Error => [248, 113, 113, 255],
            // zinc-700, duller than idle so it reads as "asleep"
            TrayState::Offline => [63, 63, 70, 255],
        }
    }
}

/// What the icon wears over the H.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dress {
    #[default]
    Plain,
    Christmas,
    Kings,
}

impl Dress {
    fn tray_png(self) -> &'static [u8] {
        match self {
            Dress::Plain => ICON_PNG,
            Dress::Christmas => include_bytes!("../icons/seasonal/christmas-64.png"),
            Dress::Kings => include_bytes!("../icons/seasonal/kings-64.png"),
        }
    }

    fn window_png(self) -> Option<&'static [u8]> {
        match self {
            Dress::Plain => None,
            Dress::Christmas => Some(include_bytes!("../icons/seasonal/christmas-256.png")),
            Dress::Kings => Some(include_bytes!("../icons/seasonal/kings-256.png")),
        }
    }
}

/// Slot the live `TrayIcon` lives in once the app has launched. We hold it
/// behind a Mutex so the agent forwarder can mutate the icon from any thread
/// when state changes; AppHandle is `Clone`, so we don't store it here.
pub struct TrayController {
    inner: Mutex<Option<tauri::tray::TrayIcon>>,
    /// The last state and dress, so a change of either redraws with the other.
    look: Mutex<(TrayState, Dress)>,
    /// What the menu and the tooltip speak.
    lang: Mutex<Lang>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
            look: Mutex::new((TrayState::Offline, Dress::Plain)),
            lang: Mutex::new(Lang::En),
        }
    }
}

impl TrayController {
    /// Replace the tray icon's appearance to reflect the given state.
    /// Cheap (a few hundred bytes of RGBA), so safe to call on every event.
    pub fn set_state(&self, state: TrayState) {
        let dress = {
            let mut look = self.look.lock().unwrap();
            look.0 = state;
            look.1
        };
        let Some(tray) = self.inner.lock().unwrap().clone() else {
            // No tray yet (we're still inside `setup`, or running on a
            // platform that didn't grant us one). Drop the update silently:
            // the next `set_state` will reflect the latest value.
            return;
        };
        // macOS renders the icon as a fixed template silhouette, so pushing a
        // re-rendered bitmap is pointless (and resets the template flag on
        // some Tauri versions), so only the tooltip changes there.
        if !cfg!(target_os = "macos") {
            match render_icon(state, dress) {
                Ok(img) => {
                    if let Err(e) = tray.set_icon(Some(img)) {
                        tracing::warn!(error = %e, "couldn't update tray icon");
                    }
                }
                Err(e) => tracing::warn!(error = %e, "tray icon render failed"),
            }
        }
        let text = tray_text::for_lang(*self.lang.lock().unwrap());
        if let Err(e) = tray.set_tooltip(Some(text.tooltip(state))) {
            tracing::warn!(error = %e, "couldn't update tray tooltip");
        }
    }

    /// Re-reads the language and puts the menu and the tooltip in it. Called when
    /// the user picks another language in Settings.
    pub fn retitle(&self, app: &AppHandle) {
        let lang = tray_text::current_lang();
        *self.lang.lock().unwrap() = lang;
        let Some(tray) = self.inner.lock().unwrap().clone() else {
            return;
        };
        let text = tray_text::for_lang(lang);
        match build_menu(app, text) {
            Ok(menu) => {
                if let Err(e) = tray.set_menu(Some(menu)) {
                    tracing::warn!(error = %e, "couldn't relabel the tray menu");
                }
            }
            Err(e) => tracing::warn!(error = %e, "couldn't build the tray menu"),
        }
        let state = self.look.lock().unwrap().0;
        let _ = tray.set_tooltip(Some(text.tooltip(state)));
    }

    /// Put the hat (or the crown) on, or take it off: the tray icon keeps its
    /// status dot, and the main window's icon goes along. Not on macOS, where
    /// the tray is a template silhouette and the window has no icon of its own.
    pub fn set_dress(&self, app: &AppHandle, dress: Dress) {
        if cfg!(target_os = "macos") {
            return;
        }
        let state = {
            let mut look = self.look.lock().unwrap();
            if look.1 == dress {
                return;
            }
            look.1 = dress;
            look.0
        };
        if let Some(tray) = self.inner.lock().unwrap().clone() {
            match render_icon(state, dress) {
                Ok(img) => {
                    if let Err(e) = tray.set_icon(Some(img)) {
                        tracing::warn!(error = %e, "couldn't dress tray icon");
                    }
                }
                Err(e) => tracing::warn!(error = %e, "tray icon render failed"),
            }
        }
        let Some(window) = app.get_webview_window(crate::commands::window::MAIN_LABEL) else {
            return;
        };
        let icon = match dress.window_png() {
            Some(png) => Image::from_bytes(png).map(Some),
            None => Ok(app.default_window_icon().cloned()),
        };
        match icon {
            Ok(Some(img)) => {
                if let Err(e) = window.set_icon(img) {
                    tracing::warn!(error = %e, "couldn't dress window icon");
                }
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "window icon decode failed"),
        }
    }
}

/// Build the tray once on startup. The returned icon is stored on
/// `TrayController` so later state updates can mutate it. We register click
/// and menu handlers here too; everything in those closures is just a Tauri
/// event emit, with no business logic, so the rest of the app can subscribe.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let lang = tray_text::current_lang();
    *app.state::<TrayController>().lang.lock().unwrap() = lang;
    let text = tray_text::for_lang(lang);
    let menu = build_menu(app, text)?;

    let icon = render_icon(TrayState::Offline, Dress::Plain)?;
    #[allow(unused_mut)]
    let mut builder = TrayIconBuilder::with_id("hoard-tray")
        .icon(icon)
        .tooltip(text.tooltip(TrayState::Offline))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(handle_icon_event);
    // macOS: register as a template so the menu bar paints the glyph's alpha
    // in its own text colour, matching light/dark mode (Apple HIG); the
    // status dot is skipped there (see `render_icon`).
    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_as_template(true);
    }
    let tray = builder.build(app)?;

    // Stash the handle so other modules can recolour later.
    let controller = app.state::<TrayController>();
    *controller.inner.lock().unwrap() = Some(tray);
    Ok(())
}

fn build_menu(app: &AppHandle, text: &TrayText) -> tauri::Result<Menu<tauri::Wry>> {
    let show = MenuItem::with_id(app, "tray::show", text.show, true, None::<&str>)?;
    let backup_all =
        MenuItem::with_id(app, "tray::backup-all", text.backup_all, true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "tray::settings", text.settings, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sign_out = MenuItem::with_id(app, "tray::sign-out", text.sign_out, true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "tray::quit", text.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &backup_all,
            &settings,
            &sep1,
            &sign_out,
            &sep2,
            &quit,
        ],
    )?;
    // Only on the NVIDIA GPU path, the one that can leave a window blank. The
    // tray is native, so it still works when the window doesn't.
    #[cfg(target_os = "linux")]
    if crate::graphics::gpu_path() {
        let safe = MenuItem::with_id(
            app,
            "tray::safe-graphics",
            text.safe_graphics,
            true,
            None::<&str>,
        )?;
        menu.insert(&safe, 6)?;
    }
    Ok(menu)
}

/// Map a menu click to a Tauri event the rest of the app can listen for.
/// Routing through events keeps Rust-side logic out of this file (we don't
/// want a tray module reaching into auth or agent state directly).
fn handle_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "tray::show" => show_main_window(app),
        // From May to November 2026 these two were emitted straight into the
        // webview and nothing listened: the items only opened the window.
        //
        // Backing up opens nothing now: the service answers with a notification
        // (see `tray_backup_all`).
        "tray::backup-all" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::commands::agent::tray_backup_all(&app).await;
            });
        }
        // Through `send_intent`, so it also survives a window that has to be
        // rebuilt first. App.svelte does the navigating.
        "tray::settings" => {
            crate::commands::window::send_intent(app, "open-settings");
        }
        "tray::sign-out" => {
            // The frontend confirms and calls `signOut()` from auth.ts.
            crate::commands::window::send_intent(app, "sign-out");
        }
        #[cfg(target_os = "linux")]
        "tray::safe-graphics" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::graphics::restart_safe(&app).await;
            });
        }
        "tray::quit" => {
            // Properly tear down rather than just app.exit so the agent gets
            // a chance to flush. The `WindowEvent::CloseRequested` path
            // we install elsewhere doesn't help us here: that's only for
            // window closes, not explicit quits.
            tracing::info!("user requested quit from tray");
            crate::commands::window::end_web_processes(app);
            app.exit(0);
        }
        other => tracing::debug!(item = other, "unhandled tray menu id"),
    }
}

/// Left-click toggles visibility, matching what users reflexively expect.
/// Right-click opens the menu (handled by the runtime).
fn handle_icon_event(tray: &tauri::tray::TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        toggle_main_window(tray.app_handle());
    }
}

fn show_main_window(app: &AppHandle) {
    crate::commands::window::reveal_main(app);
}

fn toggle_main_window(app: &AppHandle) {
    let visible = app
        .get_webview_window(crate::commands::window::MAIN_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if visible {
        // Already visible: clicking the tray on a visible window is the
        // user telling us they're done. Hide it; the agent keeps running.
        crate::commands::window::stash_main(app);
    } else {
        crate::commands::window::reveal_main(app);
    }
}

/// The bundled app icon, embedded at compile time. 64×64 (not 32) so HiDPI
/// trays don't upscale a soft bitmap; low-DPI trays downscale it cleanly.
/// Same asset family the window/taskbar uses, so a rebrand of `icons/`
/// updates the tray with no code change.
const ICON_PNG: &[u8] = include_bytes!("../icons/64x64.png");

/// The macOS menu bar glyph: the H alone, black on transparent, 36 px for the
/// bar's 18 pt at 2x. A template is drawn from its alpha alone, and the app icon
/// is an opaque square, so handed that one the bar showed a solid square in the
/// text colour, light or dark mode alike (#133).
const MENU_BAR_PNG: &[u8] = include_bytes!("../icons/macos-menubar.png");

/// Compose the tray icon: the app icon with a status-coloured dot in the
/// lower-right. On macOS, the menu bar glyph as it is: a template flattens
/// any colour, so the tooltip carries the state there.
fn render_icon(state: TrayState, dress: Dress) -> tauri::Result<Image<'static>> {
    if cfg!(target_os = "macos") {
        return Image::from_bytes(MENU_BAR_PNG);
    }
    let base = Image::from_bytes(dress.tray_png())?;
    let (w, h) = (base.width(), base.height());
    let mut buf = base.rgba().to_vec();

    // Geometry scales off the icon size, keeping the proportions of the
    // old 32px design: dot radius = w/8, centred 2r from the right/bottom
    // edges, with a 1-ish px dark ring so it reads on any artwork.
    let dot = state.dot_rgba();
    let ring_rgba = [24u8, 24, 27, 255];
    let r = (w / 8) as i32;
    let ring = r + (w / 32).max(1) as i32;
    let cx = w as i32 - 2 * r;
    let cy = h as i32 - 2 * r;
    for y in (cy - ring)..=(cy + ring) {
        for x in (cx - ring)..=(cx + ring) {
            let dx = x - cx;
            let dy = y - cy;
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                put_pixel(&mut buf, w, h, x, y, dot);
            } else if d2 <= ring * ring {
                put_pixel(&mut buf, w, h, x, y, ring_rgba);
            }
        }
    }

    Ok(Image::new_owned(buf, w, h))
}

#[inline]
fn put_pixel(buf: &mut [u8], w: u32, h: u32, x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    buf[i..i + 4].copy_from_slice(&rgba);
}
