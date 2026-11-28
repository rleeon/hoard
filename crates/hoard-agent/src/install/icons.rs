//! The icons the desktop shows for Hoard, kept in step with the version installed.
//!
//! An update is applied by the version it replaces ([`super::stage::apply`]), so a
//! new icon would reach an AppImage's menu one update late. On Windows the
//! shortcuts take theirs from the app's `.exe`, but Explorer remembers what it drew:
//! on 28-11-2026 a machine with the new `.exe` kept the old icon on its desktop
//! shortcut until the shell was told to look again.

use std::path::{Path, PathBuf};

/// Called on every service start, on a thread of its own, and silent on failure.
pub fn refresh() {
    // A side-by-side profile or a build out of `target/` is a build under test;
    // the menu and the shortcuts belong to the Hoard that is installed.
    if crate::config::profile_suffix().is_some() || !running_installed_core() {
        return;
    }
    #[cfg(target_os = "linux")]
    if installed_as_appimage() {
        super::fetch::refresh_menu_icon();
    }
    #[cfg(windows)]
    refresh_windows_shell();
}

fn running_installed_core() -> bool {
    std::env::current_exe().is_ok_and(|exe| super::layout::is_core(&exe))
}

/// Packages and the Flatpak bring their own menu entry; a leftover icon beside one isn't ours.
#[cfg(target_os = "linux")]
fn installed_as_appimage() -> bool {
    matches!(
        super::Manifest::load(),
        Ok(Some(m)) if m.delivery == Some(super::Delivery::AppImage)
    )
}

/// Beside the app, so the uninstall takes it along with the `.exe`.
pub(super) fn stamp_path(app: &Path) -> PathBuf {
    app.with_extension("icon")
}

/// The `.exe` on disk and not the icon this service carries: an update that failed
/// halfway, or Hoard Setup, can leave the two apart. Size and mtime because this
/// runs on every start and the `.exe` weighs tens of megabytes.
#[cfg(any(windows, test))]
fn stamp_of(app: &std::fs::Metadata) -> Option<String> {
    let modified = app
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(format!("{} {}", app.len(), modified.as_nanos()))
}

#[cfg(any(windows, test))]
fn needs_telling(stamp: Option<&str>, current: &str) -> bool {
    stamp.map(str::trim) != Some(current)
}

/// `SHCNE_ASSOCCHANGED` is the notice installers send after changing an icon:
/// Explorer drops the ones it holds and asks again.
#[cfg(windows)]
fn refresh_windows_shell() {
    use windows_sys::Win32::UI::Shell::{
        SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_FLUSHNOWAIT, SHCNF_IDLIST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetShellWindow;

    let Ok(app) = super::layout::app_path() else {
        return;
    };
    let Some(current) = std::fs::metadata(&app)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .and_then(|meta| stamp_of(&meta))
    else {
        return;
    };
    let stamp = stamp_path(&app);
    if !needs_telling(std::fs::read_to_string(&stamp).ok().as_deref(), &current) {
        return;
    }
    // A service started before the desktop has nobody to tell yet. No stamp
    // then, so the next start asks again.
    // SAFETY: takes nothing; null when there is no shell.
    if unsafe { GetShellWindow() }.is_null() {
        return;
    }
    // `FLUSH` would wait on a hung window for good.
    // SAFETY: `SHCNE_ASSOCCHANGED` takes no items, and both are null.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
    match std::fs::write(&stamp, current) {
        Ok(()) => tracing::info!("icons: told Explorer about the app's icon"),
        Err(e) => {
            tracing::warn!(error = %e, path = %stamp.display(), "icons: couldn't write the stamp")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_is_told_once_per_app_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("hoard-desktop.exe");
        std::fs::write(&app, b"app one").unwrap();
        let first = stamp_of(&std::fs::metadata(&app).unwrap()).unwrap();
        assert!(needs_telling(None, &first));
        assert!(!needs_telling(Some(&first), &first));
        assert!(!needs_telling(Some(&format!("{first}\n")), &first));

        std::fs::write(&app, b"the next app").unwrap();
        let second = stamp_of(&std::fs::metadata(&app).unwrap()).unwrap();
        assert!(needs_telling(Some(&first), &second));
    }

    /// Neither the `.exe` nor the `.old` an update leaves beside it.
    #[test]
    fn the_stamp_has_a_name_of_its_own() {
        let app = Path::new("C:/Users/u/AppData/Local/hoard/app/hoard-desktop.exe");
        let stamp = stamp_path(app);
        assert_eq!(stamp.parent(), app.parent());
        assert_ne!(stamp, app);
        assert_ne!(stamp, app.with_extension("old"));
    }

    #[test]
    fn a_build_out_of_the_tree_is_not_the_installed_core() {
        assert!(!running_installed_core());
    }
}
