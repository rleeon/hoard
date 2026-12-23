//! Starting a program Windows only runs as administrator.
//!
//! `Command` goes through `CreateProcess`, which cannot ask for permission: when the
//! program's manifest or its compatibility settings want administrator, it fails with
//! error 740. The Play button did nothing at all for GTA VI because of it, three times
//! (a Windows PC, Dec 2026). The shell can ask: it shows Windows' own prompt, the one a
//! double click brings up.
//!
//! A program started this way gets the folder and the arguments, but neither Hoard's
//! variables nor its stderr file: Windows starts it from its own service.

/// `CreateProcess` refused: the program wants administrator.
#[cfg(windows)]
pub(super) const ELEVATION_REQUIRED: i32 = 740;
/// The user answered no to Windows' prompt.
const CANCELLED: i32 = 1223;

pub(super) fn declined(e: &std::io::Error) -> bool {
    cfg!(windows) && e.raw_os_error() == Some(CANCELLED)
}

/// `args` as one command line that a Windows program splits back into the same ones:
/// a backslash only counts as an escape in front of a quote.
#[cfg(any(windows, test))]
fn command_line(args: &[String]) -> String {
    let mut out = String::new();
    for arg in args {
        if !out.is_empty() {
            out.push(' ');
        }
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            out.push_str(arg);
            continue;
        }
        out.push('"');
        let mut slashes = 0;
        for c in arg.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.extend(std::iter::repeat_n('\\', slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        out.extend(std::iter::repeat_n('\\', slashes));
        out.push('"');
    }
    out
}

#[cfg(windows)]
pub(super) use shell::{start, Elevated};

#[cfg(windows)]
mod shell {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;

    use windows_sys::Win32::Foundation::WAIT_FAILED;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_SHOWNORMAL};

    /// The started program. `None` when the shell handed it to one already open.
    pub struct Elevated(Option<OwnedHandle>);

    impl Elevated {
        /// Waits for it to close and answers its exit code.
        pub fn wait(&self) -> io::Result<Option<i32>> {
            let Some(process) = &self.0 else {
                return Ok(Some(0));
            };
            let mut code = 0u32;
            // SAFETY: the handle is ours and open until this is dropped.
            unsafe {
                if WaitForSingleObject(process.as_raw_handle(), INFINITE) == WAIT_FAILED
                    || GetExitCodeProcess(process.as_raw_handle(), &mut code) == 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(Some(code as i32))
        }
    }

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    /// Starts `program` in `dir` the way a double click does, prompt included, and
    /// returns once the user has answered it.
    pub fn start(program: &str, args: &[String], dir: &Path) -> io::Result<Elevated> {
        let file = wide(OsStr::new(program));
        let args = wide(OsStr::new(&super::command_line(args)));
        let dir = wide(dir.as_os_str());
        // The shell wants a single-threaded COM apartment, which a borrowed thread
        // may not be.
        std::thread::spawn(move || {
            // SAFETY: the strings are zero-ended and outlive the call; `info` is a
            // plain struct whose size field says which version it is.
            unsafe {
                let com = CoInitializeEx(
                    std::ptr::null(),
                    (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
                );
                let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
                info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
                // Without the window in front, the prompt waits blinking in the taskbar.
                info.hwnd = GetForegroundWindow();
                info.lpFile = file.as_ptr();
                info.lpParameters = args.as_ptr();
                info.lpDirectory = dir.as_ptr();
                info.nShow = SW_SHOWNORMAL;
                let started = if ShellExecuteExW(&mut info) == 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(Elevated(
                        (!info.hProcess.is_null())
                            .then(|| OwnedHandle::from_raw_handle(info.hProcess)),
                    ))
                };
                if com >= 0 {
                    CoUninitialize();
                }
                started
            }
        })
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("the shell's thread stopped")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_survive_the_trip_through_one_line() {
        let line =
            |args: &[&str]| command_line(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(line(&[]), "");
        assert_eq!(line(&["-windowed", "-w=800"]), "-windowed -w=800");
        assert_eq!(line(&[r"C:\My Games\", "x"]), r#""C:\My Games\\" x"#);
        assert_eq!(line(&[r"C:\Games\x"]), r"C:\Games\x");
        assert_eq!(line(&[r#"say "hi""#, ""]), r#""say \"hi\"" """#);
        assert_eq!(line(&[r#"a\"b"#]), r#""a\\\"b""#);
    }

    /// `cmd` wants no administrator, so nothing here ever shows a prompt.
    #[cfg(windows)]
    #[test]
    fn the_shell_starts_it_in_its_folder_and_tells_its_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = std::env::var("ComSpec").unwrap();
        std::fs::write(
            dir.path().join("go.bat"),
            "@echo %1> out.txt\r\n@exit 7\r\n",
        )
        .unwrap();
        let args = ["/d", "/c", "go.bat", "here"].map(String::from);
        let game = start(&cmd, &args, dir.path()).unwrap();
        assert_eq!(game.wait().unwrap(), Some(7));
        let said = std::fs::read_to_string(dir.path().join("out.txt")).unwrap();
        assert_eq!(said.trim(), "here");
        let gone = start(r"C:\nowhere\game.exe", &[], dir.path());
        assert_eq!(gone.err().unwrap().raw_os_error(), Some(2));
    }
}
