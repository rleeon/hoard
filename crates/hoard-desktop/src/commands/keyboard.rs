//! The system's own on-screen keyboard, for whoever prefers it to the
//! console's (`console/Keyboard.svelte`), which is the one a controller gets
//! first. Typing goes to whatever has the focus, so the page puts it back on
//! the field before calling this.
//!
//! On Linux that is Steam's keyboard, which is what a Deck or a living-room PC
//! has; with no Steam to answer, `xdg-open` fails and the page says so. On
//! Windows the touch keyboard, or the old accessibility one where the touch
//! keyboard is not installed.

#[tauri::command]
#[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
pub async fn system_keyboard(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        // As a number: a window handle is a pointer, and those stay on their thread.
        let handle = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        tauri::async_runtime::spawn_blocking(move || crate::touch_keyboard::show(HWND(handle as _)))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("could not open the on-screen keyboard: {e}"))
    }
    #[cfg(target_os = "linux")]
    {
        super::launch::open_uri("steam://open/keyboard").await
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err("no on-screen keyboard to open on this system".into())
    }
}
