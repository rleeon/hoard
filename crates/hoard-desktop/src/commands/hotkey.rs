//! The shortcut that brings Hoard over a game and sends it back (Alt+H out of
//! the box): the first press shows the app full screen and focused, the next one
//! hides it in the tray and the game is in front again.
//!
//! Registered from here and not from the page: the page is the main window's,
//! and on Linux that window is dropped while hidden, which is exactly when the
//! shortcut is needed. On Wayland a global shortcut only fires while an X11
//! window has the focus, which a game under Proton or Wine is.

use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager};

use crate::commands::window::{background, send_intent, stash_main, WindowLife, MAIN_LABEL};

/// Sets the shortcut, `None` for none. The previous one is released first.
#[tauri::command]
pub fn hotkey_bind(app: AppHandle, accel: Option<String>) -> Result<(), String> {
    let life = app.state::<WindowLife>();
    let mut current = life.hotkey_accel.lock().unwrap();
    let previous = current.take();
    register(&app, previous.as_deref(), accel.as_deref())?;
    *current = accel;
    Ok(())
}

#[cfg(target_os = "linux")]
fn register(app: &AppHandle, _previous: Option<&str>, accel: Option<&str>) -> Result<(), String> {
    let app = app.clone();
    crate::x11_shortcut::bind(accel, move || hotkey_toggle(app.clone()))
        .map_err(|e| format!("{e:#}"))
}

#[cfg(not(target_os = "linux"))]
fn register(app: &AppHandle, previous: Option<&str>, accel: Option<&str>) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    if let Some(old) = previous {
        let _ = app.global_shortcut().unregister(old);
    }
    let Some(accel) = accel else {
        return Ok(());
    };
    app.global_shortcut()
        .on_shortcut(accel, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                hotkey_toggle(app.clone());
            }
        })
        .map_err(|e| e.to_string())
}

/// Over the game or back to it. Also what the console's "Back to the game"
/// does, so both leave the window in the same state.
#[tauri::command]
pub fn hotkey_toggle(app: AppHandle) {
    let shown = app
        .get_webview_window(MAIN_LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    if shown {
        // `stash_main` leaves full screen when it was this module that went there.
        stash_main(&app);
        return;
    }
    // As a tray action, so a window rebuilt for this still hears it once its UI
    // is up: the UI goes to the console and offers the way back to the game.
    send_intent(&app, "over-game");
    let Some(window) = app.get_webview_window(MAIN_LABEL) else {
        return;
    };
    let was_fullscreen = window.is_fullscreen().unwrap_or(false);
    if !was_fullscreen && window.set_fullscreen(true).is_ok() {
        app.state::<WindowLife>()
            .hotkey_fullscreen
            .store(true, Ordering::SeqCst);
    }
    let _ = window.set_focus();
}

/// A game started. While one runs, and a shortcut is set, the hidden main
/// window is kept loaded so the shortcut shows it at once instead of starting
/// a webview in front of the game (`window::release_later` checks this).
pub fn game_started(app: &AppHandle) {
    app.state::<WindowLife>()
        .games
        .fetch_add(1, Ordering::SeqCst);
}

/// A game ended. With none left, a hidden window may go once it has been hidden
/// a while, so the release is armed again.
pub fn game_stopped(app: &AppHandle) {
    let life = app.state::<WindowLife>();
    let _ = life
        .games
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            Some(n.saturating_sub(1))
        });
    if life.games.load(Ordering::SeqCst) > 0 {
        return;
    }
    if let Some(w) = app.get_webview_window(MAIN_LABEL) {
        if !w.is_visible().unwrap_or(true) {
            background(app, &w, MAIN_LABEL);
        }
    }
}
