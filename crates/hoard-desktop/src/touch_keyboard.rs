//! Windows' touch keyboard, asked for by a program.
//!
//! `TabTip.exe` is an accessibility program, and `CreateProcess` (what `Command`
//! uses) refuses to start those with error 740: the "System" key did nothing at
//! all because of it. The shell can start it. Once it is running, starting it
//! again shows nothing: it is asked over COM, with the interface the taskbar's
//! own keyboard button uses. That one only toggles, so it is not asked while the
//! keyboard is already up.
//!
//! Where there is no touch keyboard, the old accessibility one (`osk.exe`),
//! which has the same refusal and the same way round it.

use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_HANDLER, CLSCTX_INPROC_SERVER,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{FrameworkInputPane, IFrameworkInputPane, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, SW_SHOWNORMAL};
use windows_core::{w, IUnknown, IUnknown_Vtbl, Result, GUID, HRESULT, PCWSTR};

/// `UIHostNoLaunch`: registered only while `TabTip.exe` runs.
const TIP_HOST: GUID = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);

/// One method after the three of `IUnknown`, called `Toggle` there.
#[windows_core::interface("37c994e7-432b-4834-a2f7-dce1f13b834b")]
unsafe trait ITipInvocation: IUnknown {
    fn toggle(&self, window: HWND) -> HRESULT;
}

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

pub fn show() -> Result<()> {
    let _com = Com::start();
    if visible() || toggle().is_ok() {
        return Ok(());
    }
    // Not running yet. Some versions of Windows show it when it starts and
    // others only leave it running, so it is given a moment before being asked.
    if open(w!(
        r"C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe"
    ))
    .is_ok()
    {
        for _ in 0..15 {
            std::thread::sleep(Duration::from_millis(100));
            if visible() {
                return Ok(());
            }
        }
        if toggle().is_ok() {
            return Ok(());
        }
    }
    open(w!("osk.exe"))
}

fn toggle() -> Result<()> {
    // SAFETY: plain COM calls on a thread that started COM.
    unsafe {
        let tip: ITipInvocation =
            CoCreateInstance(&TIP_HOST, None, CLSCTX_INPROC_HANDLER | CLSCTX_LOCAL_SERVER)?;
        tip.toggle(GetDesktopWindow()).ok()
    }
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
