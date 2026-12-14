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
pub async fn system_keyboard() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let touch =
            std::path::Path::new(r"C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe");
        let program = if touch.is_file() {
            touch.as_os_str()
        } else {
            std::ffi::OsStr::new("osk.exe")
        };
        std::process::Command::new(program)
            .spawn()
            .map(|_| ())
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
