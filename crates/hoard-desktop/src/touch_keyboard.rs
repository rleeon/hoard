//! Windows' touch keyboard, asked for by a program.
//!
//! `InputPane` is the documented way: it belongs to one window, and Windows puts
//! up the keyboard it already has running. Starting `TabTip.exe` instead, as most
//! programs do, brought the keyboard up on Windows 11 25H2 and with it an
//! "Unknown Hard Error" box over the game being played (27-12-2026). It is never
//! started from here.
//!
//! Where that shows nothing, the old accessibility keyboard (`osk.exe`), through
//! the shell: `CreateProcess` (what `Command` uses) refuses to start
//! accessibility programs with error 740.

use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::WinRT::IInputPaneInterop;
use windows::Win32::UI::Shell::{FrameworkInputPane, IFrameworkInputPane, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::UI::ViewManagement::InputPane;
use windows_core::{factory, w, Result, PCWSTR};

/// COM for this thread, let go of with it.
struct Com(bool);

impl Com {
    fn start() -> Self {
        // SAFETY: paired with the `CoUninitialize` below, on the same thread.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: only after a `CoInitializeEx` that worked.
            unsafe { CoUninitialize() };
        }
    }
}

/// `window` is the top-level window being typed in.
pub fn show(window: HWND) -> Result<()> {
    let _com = Com::start();
    if visible() {
        return Ok(());
    }
    match ask(window) {
        // It says yes before anything is on screen, and also when the user's
        // settings then keep the keyboard away.
        Ok(true) => {
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(100));
                if visible() {
                    return Ok(());
                }
            }
            tracing::info!("the touch keyboard was asked for and did not come up");
        }
        Ok(false) => tracing::info!("Windows would not show the touch keyboard"),
        Err(e) => tracing::info!(error = %e, "no touch keyboard to ask"),
    }
    open(w!("osk.exe"))
}

fn ask(window: HWND) -> Result<bool> {
    let panes = factory::<InputPane, IInputPaneInterop>()?;
    // SAFETY: a plain COM call; a window that is gone comes back as an error.
    let pane: InputPane = unsafe { panes.GetForWindow(window) }?;
    pane.TryShow()
}

/// The keyboard takes up some of the screen. One that cannot be asked counts as
/// not there.
fn visible() -> bool {
    // SAFETY: plain COM calls on a thread that started COM.
    unsafe {
        CoCreateInstance::<_, IFrameworkInputPane>(&FrameworkInputPane, None, CLSCTX_INPROC_SERVER)
            .and_then(|pane| pane.Location())
            .is_ok_and(|r| r.right > r.left && r.bottom > r.top)
    }
}

fn open(program: PCWSTR) -> Result<()> {
    // SAFETY: the strings are static and end in a zero.
    let started = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            program,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Above 32 it worked; below, it is not a handle but the reason.
    if started.0 as usize > 32 {
        Ok(())
    } else {
        Err(windows_core::Error::from_thread())
    }
}
