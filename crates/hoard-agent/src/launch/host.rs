//! Reaching past the Flatpak. Steam and the games run on the host, while the
//! sandbox has its own `/app/bin` and its own `/proc`: a path or a process looked
//! up from inside says nothing about them.

use std::ffi::OsStr;
use std::process::Command;

/// `program` as the host runs it. Outside a Flatpak that is a plain command.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    if !crate::install::running_under_flatpak() {
        return Command::new(program);
    }
    let mut c = Command::new("flatpak-spawn");
    c.arg("--host").arg(program);
    c
}

/// The names of the host's processes, or `None` when the host does not say.
/// Read with `cat`, which every distro has; `pgrep` is not a given.
pub fn process_names() -> Option<Vec<String>> {
    let out = command("sh")
        .args(["-c", "cat /proc/[0-9]*/comm 2>/dev/null"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    names_in(&String::from_utf8_lossy(&out.stdout))
}

/// The exit code is not looked at: a process that ends between the listing and
/// the read makes `cat` fail with everything else in its output.
fn names_in(out: &str) -> Option<Vec<String>> {
    let names: Vec<String> = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    (!names.is_empty()).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_host_is_not_a_host_without_processes() {
        assert_eq!(names_in(""), None);
        assert_eq!(names_in("\n \n"), None);
        assert_eq!(
            names_in("systemd\nsteam\n"),
            Some(vec!["systemd".to_string(), "steam".to_string()])
        );
    }
}
