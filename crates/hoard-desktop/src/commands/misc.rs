//! Miscellaneous commands used by the dev scaffolding.

/// Round-trips a name through the Rust backend so the UI can prove the
/// `invoke()` plumbing works end-to-end.
#[tauri::command]
pub fn greet(name: &str) -> String {
    format!("Hello from Rust, {name}! 🪙")
}

/// Open a web URL in the user's default browser with a **sanitized** child
/// environment. Replaces the frontend `@tauri-apps/plugin-shell` `open` for
/// every outward link (OAuth sign-in, upgrade/billing pages, terms).
///
/// Why not just use the plugin: inside an AppImage, `AppRun` exports
/// `LD_LIBRARY_PATH` / `LD_PRELOAD` / `GTK_PATH` / … pointing at Hoard's bundled
/// libraries. A browser spawned via the plugin inherits them and loads our
/// (version-mismatched) Wayland/EGL libs instead of the host's; on SteamOS and
/// Bazzite it then dies before drawing a window, so the "Sign in" button opened
/// *nothing* even though the loopback listener was already up. We strip those
/// vars (restoring `*_ORIG` if AppRun saved them) so the browser starts against
/// the system libraries. On macOS/Windows there's no such pollution; we just
/// hand the URL to the platform opener.
#[tauri::command]
pub async fn open_external(url: String) -> Result<(), String> {
    // Never feed an arbitrary string to a shell or opener: web schemes only.
    let allowed =
        url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:");
    if !allowed {
        return Err("refusing to open non-web URL".into());
    }

    #[cfg(not(target_os = "windows"))]
    let cmd = opener(std::ffi::OsStr::new(&url));

    #[cfg(target_os = "windows")]
    let cmd = {
        // Do NOT route through `cmd /C start`: cmd re-parses its command line
        // and treats every `&` in the URL as a command separator, so an OAuth
        // sign-in URL like `.../login?desktop=1&port=65491&state=<nonce>` was
        // truncated at the first `&`, so the browser only ever received
        // `?desktop=1`, dropping the loopback port and the CSRF nonce. The
        // callback then reached the app with no `state`, and every desktop
        // sign-in failed with "auth callback state mismatch". rundll32 is not a
        // shell: it hands the URL to the registered protocol handler verbatim.
        let mut c = tokio::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", &url]);
        c
    };

    let site = site_of(&url);
    let opened = run_opener(cmd, site).await;
    #[cfg(target_os = "linux")]
    if opened.is_err() && phone_opener(&url, site).await {
        return Ok(());
    }
    opened
}

/// Waited on, so a failure reaches the caller. Started and forgotten, it hid
/// every one: on DroidDeck (#115) "Continue to sign in" did nothing visible and
/// left nothing in the log, and the sign-in had no way to offer the link.
async fn run_opener(mut cmd: tokio::process::Command, site: &str) -> Result<(), String> {
    let opener = cmd.as_std().get_program().to_string_lossy().into_owned();
    let mut child = cmd.spawn().map_err(|e| {
        tracing::warn!(%site, %opener, error = %e, "browser opener did not start");
        format!("could not open browser: {e}")
    })?;
    match tokio::time::timeout(OPENER_WAIT, child.wait()).await {
        Ok(Ok(status)) if status.success() => {
            tracing::info!(%site, %opener, "browser opener done");
            Ok(())
        }
        Ok(Ok(status)) => {
            tracing::warn!(%site, %opener, %status, "browser opener failed");
            Err(format!("the browser opener failed ({status})"))
        }
        Ok(Err(e)) => {
            tracing::warn!(%site, %opener, error = %e, "browser opener lost");
            Err(format!("could not open browser: {e}"))
        }
        Err(_) => {
            tracing::info!(%site, %opener, "browser opener still running, taken as opened");
            Ok(())
        }
    }
}

/// What DroidDeck (SteamOS inside an Android app) gives its games as their
/// `xdg-open`: it leaves the address in the session's launch directory and the
/// Android side opens it in the phone's browser. Its desktop doesn't get it, and
/// that desktop is where "Continue to sign in" opened nothing (#115).
#[cfg(target_os = "linux")]
const PHONE_OPENER: &str = "/usr/local/bin/droiddeck-open-url";

/// The phone's browser, for when the desktop's opener failed. It shares this
/// device's loopback, so the sign-in still comes back to our listener. Web
/// addresses only: anything else it passes to the same `xdg-open` that failed.
#[cfg(target_os = "linux")]
async fn phone_opener(url: &str, site: &str) -> bool {
    let web = url.starts_with("https://") || url.starts_with("http://");
    if !web || !std::path::Path::new(PHONE_OPENER).is_file() {
        return false;
    }
    let mut c = tokio::process::Command::new(PHONE_OPENER);
    c.arg(url);
    host_env(&mut c);
    run_opener(c, site).await.is_ok()
}

/// How long the opener gets to say whether it worked. `xdg-open`, `open` and
/// rundll32 hand the address over and return in well under a second. One still
/// running past this is the browser itself in the foreground (what `xdg-open`
/// does outside GNOME and KDE), so it is left alone and counted as opened; the
/// sign-in's own wait covers a browser that never shows.
const OPENER_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

/// What the log may say about an address: scheme and host. Never the query (the
/// sign-in URL carries the CSRF nonce) nor a mailto recipient.
fn site_of(url: &str) -> &str {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            &url[..scheme.len() + 3 + host]
        }
        None => url.split(':').next().unwrap_or_default(),
    }
}

/// Show a folder in the system's file manager: where a version downloaded
/// from History landed.
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    // A game that shares its folder has no folder of its own: the shared one.
    let path = hoard_agent::filegroup::folder_of(std::path::Path::new(&path));
    // A folder and nothing else: an opener handed a file runs it.
    if !path.is_dir() {
        return Err(format!("{} isn't a folder", path.display()));
    }

    #[cfg(not(target_os = "windows"))]
    let mut cmd = opener(path.as_os_str());

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("explorer.exe");
        c.arg(explorer_path(&path));
        c
    };

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open {}: {e}", path.display()))
}

/// The path as Explorer reads it: backslashes only, without the `\\?\` prefix.
/// Save folders on Windows mix both slashes (`Documents\My Games/Fallout3/Saves`,
/// a manifest template joined onto a known folder), and Explorer handed a
/// forward slash does not fail: it opens Documents, or the Desktop for
/// `/select,` (tried on his Windows, 13-12-2026).
#[cfg(any(target_os = "windows", test))]
fn explorer_path(path: &std::path::Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    if let Some(share) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

/// Show a path the window printed in the system's file manager. The window has
/// already put the path on the clipboard, so an `Err` only means nothing opened:
/// the user can still paste it.
///
/// A folder opens. A file is shown selected in its folder, never opened: an
/// opener handed a file runs it, and some of these are game executables. A path
/// that is gone (an export moved away, a save folder the game deleted) opens the
/// nearest folder above it that is still there.
#[tauri::command]
pub async fn reveal_path(path: String) -> Result<(), String> {
    use std::path::PathBuf;
    #[cfg(target_os = "windows")]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(target_os = "windows"))]
    let home = std::env::var_os("HOME");
    let home = home.filter(|h| !h.is_empty()).map(PathBuf::from);

    let wanted = expand_home(path.trim(), home.as_deref())
        .ok_or_else(|| format!("{path} isn't a path on this device"))?;
    let target = wanted
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| format!("nothing of {} is left", wanted.display()))?;
    if target.is_dir() {
        show_folder(target).await
    } else {
        show_file(target).await
    }
}

/// `~` and `~/…`, as some screens print the home folder, made whole. `None` for
/// what is still not absolute after that: a path from another device's system
/// (`C:\Users\…` on Linux) is relative here, and would resolve against wherever
/// the app was started.
fn expand_home(path: &str, home: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let full = match path.strip_prefix('~') {
        Some("") => home?.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => home?.join(&rest[1..]),
        _ => std::path::PathBuf::from(path),
    };
    full.is_absolute().then_some(full)
}

#[cfg(target_os = "windows")]
async fn show_folder(dir: &std::path::Path) -> Result<(), String> {
    // explorer.exe exits with 1 even when its window opened: only a start that
    // failed says anything.
    let mut c = tokio::process::Command::new("explorer.exe");
    c.arg(explorer_path(dir));
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open {}: {e}", dir.display()))
}

#[cfg(not(target_os = "windows"))]
async fn show_folder(dir: &std::path::Path) -> Result<(), String> {
    settle(opener(dir.as_os_str()), OPENER_WAIT, true)
        .await
        .map_err(|e| format!("could not open {}: {e}", dir.display()))
}

#[cfg(target_os = "windows")]
async fn show_file(file: &std::path::Path) -> Result<(), String> {
    // Explorer reads its own command line: the quotes go around the path, after
    // the comma, which the standard quoting of a whole argument does not do.
    let mut c = tokio::process::Command::new("explorer.exe");
    c.raw_arg(format!("/select,\"{}\"", explorer_path(file)));
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("could not show {}: {e}", file.display()))
}

#[cfg(target_os = "macos")]
async fn show_file(file: &std::path::Path) -> Result<(), String> {
    let mut c = tokio::process::Command::new("open");
    c.arg("-R").arg(file);
    settle(c, OPENER_WAIT, true)
        .await
        .map_err(|e| format!("could not show {}: {e}", file.display()))
}

#[cfg(target_os = "linux")]
async fn show_file(file: &std::path::Path) -> Result<(), String> {
    // The file manager's own "show this item", which Nautilus, Dolphin, Nemo,
    // Caja and Thunar answer on the session bus.
    let mut c = tokio::process::Command::new("dbus-send");
    c.args([
        "--session",
        "--print-reply",
        "--dest=org.freedesktop.FileManager1",
        "--type=method_call",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1.ShowItems",
    ])
    .arg(format!("array:string:{}", file_uri(file)))
    .arg("string:")
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    host_env(&mut c);
    // A file manager that answers does so at once. One that hangs never came
    // up (started by the bus without a display, say), so it is not waited for.
    c.kill_on_drop(true);
    if settle(c, std::time::Duration::from_secs(3), false)
        .await
        .is_ok()
    {
        return Ok(());
    }
    // Nobody on the bus answers it, or there is no dbus-send (a Flatpak
    // runtime): the folder, without the file picked out.
    show_folder(file.parent().unwrap_or(file)).await
}

/// `file://` plus the path with every byte outside the unreserved set escaped.
/// `dbus-send` splits an `array:` on commas, so a comma in a folder name has to
/// arrive as `%2C`.
#[cfg(target_os = "linux")]
fn file_uri(path: &std::path::Path) -> String {
    use std::fmt::Write as _;
    use std::os::unix::ffi::OsStrExt as _;
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            uri.push(char::from(b));
        } else {
            let _ = write!(uri, "%{b:02X}");
        }
    }
    uri
}

/// The opener, waited on for `wait`: `xdg-open`, `open` and `dbus-send` answer
/// at once, and a non-zero answer is a failure the window can tell. One still
/// running after that is, for an opener, the file manager itself in the
/// foreground (`still_running_ok`); for `dbus-send`, nobody answering.
#[cfg(not(target_os = "windows"))]
async fn settle(
    mut cmd: tokio::process::Command,
    wait: std::time::Duration,
    still_running_ok: bool,
) -> Result<(), String> {
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    match tokio::time::timeout(wait, child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Ok(status)) => Err(format!("the opener failed ({status})")),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) if still_running_ok => Ok(()),
        Err(_) => Err("no answer".into()),
    }
}

/// The platform's opener for `target`, on Linux with what the AppImage did to
/// the environment undone (see [`open_external`]).
#[cfg(not(target_os = "windows"))]
fn opener(target: &std::ffi::OsStr) -> tokio::process::Command {
    use tokio::process::Command;

    #[cfg(target_os = "linux")]
    let cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        host_env(&mut c);
        c
    };

    #[cfg(target_os = "macos")]
    let cmd = {
        let mut c = Command::new("open");
        c.arg(target);
        c
    };

    cmd
}

#[cfg(target_os = "linux")]
const APPIMAGE_GTK: &[&str] = &[
    "GTK_EXE_PREFIX",
    "GTK_IM_MODULE_FILE",
    "GTK_DATA_PREFIX",
    "GTK_THEME",
    "GI_TYPELIB_PATH",
];

/// `command` with what the AppImage did to the environment undone, for a host
/// program: see [`open_external`].
#[cfg(target_os = "linux")]
pub(crate) fn host_env(c: &mut tokio::process::Command) {
    host_env_std(c.as_std_mut());
}

/// Same AppImage environment scrub as [`host_env`] for `std::process::Command`.
#[cfg(target_os = "linux")]
pub(crate) fn host_env_std(c: &mut std::process::Command) {
    // AppImage-injected loader/toolkit vars: restore the pre-AppImage value
    // if AppRun stashed it as `<VAR>_ORIG`, otherwise drop it entirely so
    // the child falls back to the host defaults.
    const POLLUTED: &[&str] = &[
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "GTK_PATH",
        "GDK_PIXBUF_MODULE_FILE",
        "GIO_MODULE_DIR",
        "GST_PLUGIN_SYSTEM_PATH",
        "GSETTINGS_SCHEMA_DIR",
    ];
    for var in POLLUTED {
        match std::env::var_os(format!("{var}_ORIG")) {
            Some(orig) => {
                c.env(var, orig);
            }
            None => {
                c.env_remove(var);
            }
        }
    }
    for var in crate::graphics::ours() {
        c.env_remove(var);
    }
    // The AppImage also rewrites `XDG_DATA_DIRS`, which decides which
    // `.desktop` file wins the `https` handler. Its GTK hook puts
    // `/usr/share` ahead of the Flatpak export dirs, and SteamOS ships a stub
    // `/usr/share/applications/firefox.desktop` that opens Discover to
    // install Firefox: with the Flatpak Firefox already installed, every
    // "Sign in" still landed in Discover. Hand the program the session's order.
    if let Some(appdir) = std::env::var_os("APPDIR") {
        let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
        match host_data_dirs(&dirs, std::path::Path::new(&appdir)) {
            Some(host) => {
                c.env("XDG_DATA_DIRS", host);
            }
            None => {
                c.env_remove("XDG_DATA_DIRS");
            }
        }
        // The rest of what the GTK hook exports points into the bundle too.
        // A Flatpak browser never sees it, but a native GTK one (DroidDeck's
        // Firefox, #115) loads the bundle's input-method modules and our
        // forced light theme. The hook keeps no copy of the session's value,
        // so dropping them is as close to the host as we can get.
        for var in APPIMAGE_GTK {
            c.env_remove(var);
        }
    }
}

/// `XDG_DATA_DIRS` as the session had it before the AppImage launched us, or
/// `None` when it had none.
///
/// Nothing saves the original, but what the AppImage does to it is
/// reversible: `AppRun` prepends `$APPDIR/usr/share/` and the linuxdeploy GTK
/// hook prepends `$APPDIR/usr/share:/usr/share:`. So the session's value is
/// whatever follows the leading `$APPDIR` entries and the hook's `/usr/share`.
/// Deduplicating instead could not tell that `/usr/share` from the session's
/// own, and with no session value it handed the browser `/usr/share` alone,
/// dropping `/usr/local/share` from the defaults.
#[cfg(any(target_os = "linux", test))]
fn host_data_dirs(dirs: &str, appdir: &std::path::Path) -> Option<String> {
    let ours = |d: &&str| std::path::Path::new(d).starts_with(appdir);
    let entries: Vec<&str> = dirs.split(':').filter(|d| !d.is_empty()).collect();
    let lead = entries.iter().take_while(|d| ours(d)).count();
    let mut rest = &entries[lead..];
    if lead > 0
        && rest
            .first()
            .is_some_and(|d| d.trim_end_matches('/') == "/usr/share")
    {
        rest = &rest[1..];
    }
    let host: Vec<&str> = rest.iter().copied().filter(|d| !ours(d)).collect();
    (!host.is_empty()).then(|| host.join(":"))
}

#[cfg(test)]
mod tests {
    use super::host_data_dirs;
    use std::path::Path;

    const APPDIR: &str = "/tmp/.mount_HoardAbc123";

    #[cfg(target_os = "linux")]
    #[test]
    fn what_we_set_for_our_webkit_stays_out_of_the_browser() {
        crate::graphics::put("HOARD_TEST_RENDER_VAR", "x11");
        let mut c = tokio::process::Command::new("xdg-open");
        super::host_env(&mut c);
        assert!(c
            .as_std()
            .get_envs()
            .any(|(k, v)| k == "HOARD_TEST_RENDER_VAR" && v.is_none()));
    }

    #[test]
    fn restores_the_steamos_session_order() {
        // What SteamOS's Plasma session has, with the Flatpak exports first.
        let session = "/home/deck/.local/share/flatpak/exports/share:\
                       /var/lib/flatpak/exports/share:/usr/local/share:/usr/share";
        // `AppRun` on top of the GTK hook on top of the session.
        let inside = format!("{APPDIR}/usr/share/:{APPDIR}/usr/share:/usr/share:{session}");
        assert_eq!(
            host_data_dirs(&inside, Path::new(APPDIR)).as_deref(),
            Some(session)
        );
    }

    #[test]
    fn no_session_value_means_none() {
        // The GTK hook over an unset variable: its `/usr/share` and a trailing `:`.
        let inside = format!("{APPDIR}/usr/share/:{APPDIR}/usr/share:/usr/share:");
        assert_eq!(host_data_dirs(&inside, Path::new(APPDIR)), None);
    }

    #[test]
    fn a_session_of_just_usr_share_keeps_it() {
        let inside = format!("{APPDIR}/usr/share/:{APPDIR}/usr/share:/usr/share:/usr/share");
        assert_eq!(
            host_data_dirs(&inside, Path::new(APPDIR)).as_deref(),
            Some("/usr/share")
        );
    }

    #[test]
    fn the_session_order_is_kept_verbatim() {
        let session = "/usr/share:/opt/extra/share:/usr/local/share";
        let inside = format!("{APPDIR}/usr/share:/usr/share:{session}");
        assert_eq!(
            host_data_dirs(&inside, Path::new(APPDIR)).as_deref(),
            Some(session)
        );
    }

    #[test]
    fn the_log_sees_only_the_site() {
        assert_eq!(
            super::site_of("https://hoard.services/login?desktop=1&port=41234&state=abc"),
            "https://hoard.services"
        );
        assert_eq!(
            super::site_of("https://hoard.services"),
            "https://hoard.services"
        );
        assert_eq!(super::site_of("mailto:someone@example.com"), "mailto");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_path_from_the_home_folder_is_made_whole() {
        use super::expand_home;
        use std::path::PathBuf;
        let home = Some(Path::new("/home/deck"));
        assert_eq!(expand_home("~", home), Some(PathBuf::from("/home/deck")));
        assert_eq!(
            expand_home("~/.local/share/x", home),
            Some(PathBuf::from("/home/deck/.local/share/x"))
        );
        assert_eq!(
            expand_home("/opt/game", home),
            Some(PathBuf::from("/opt/game"))
        );
        // Another device's path, someone else's home, or no home to expand to.
        assert_eq!(expand_home("C:\\Users\\x\\Saves", home), None);
        assert_eq!(expand_home("~other/saves", home), None);
        assert_eq!(expand_home("~/saves", None), None);
        assert_eq!(expand_home("", home), None);
    }

    #[test]
    fn explorer_gets_backslashes_only() {
        use super::explorer_path;
        // As `hoard saves` printed them on his Windows (13-12-2026).
        assert_eq!(
            explorer_path(Path::new(
                r"C:\Users\rl261\Documents\My Games/Fallout3/Saves"
            )),
            r"C:\Users\rl261\Documents\My Games\Fallout3\Saves"
        );
        assert_eq!(
            explorer_path(Path::new("c:/program files (x86)/steam\\steamapps\\common")),
            r"c:\program files (x86)\steam\steamapps\common"
        );
        assert_eq!(explorer_path(Path::new(r"\\?\C:\Games\x")), r"C:\Games\x");
        assert_eq!(
            explorer_path(Path::new(r"\\?\UNC\nas\games")),
            r"\\nas\games"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_comma_cannot_split_the_items_dbus_send_gets() {
        assert_eq!(
            super::file_uri(Path::new("/home/deck/My Games/Saves, old/ñ.sav")),
            "file:///home/deck/My%20Games/Saves%2C%20old/%C3%B1.sav"
        );
    }

    #[test]
    fn a_sibling_of_appdir_is_not_ours() {
        let sibling = format!("{APPDIR}-other/usr/share");
        let inside = format!("{APPDIR}/usr/share:{sibling}:/usr/share");
        assert_eq!(
            host_data_dirs(&inside, Path::new(APPDIR)),
            Some(format!("{sibling}:/usr/share"))
        );
    }
}

/// One line from the interface into the app's log, for what only the webview can
/// see: today, which display language it picked and why. Capped, so a runaway
/// caller can't flood the file.
#[tauri::command]
pub fn ui_log(window: tauri::Window, topic: String, message: String) {
    let topic: String = topic.chars().take(32).collect();
    let message: String = message.chars().take(400).collect();
    tracing::info!(window = window.label(), topic = %topic, "ui: {message}");
}

/// A product event from the interface. Fire-and-forget: an unknown name is
/// dropped by the agent, and an error would only ever reach a console.
#[tauri::command]
pub fn track_event(name: String, props: Option<serde_json::Value>) {
    hoard_agent::telemetry::app_event(&name, props.unwrap_or_default());
}

/// How the running app got onto this machine, shown under About. With the .deb
/// and the Flatpak installed side by side nothing in the window told them apart:
/// same version, same look, and the one difference was a path nobody sees.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallKind {
    Flatpak,
    // The spelling `install::Delivery` uses; `snake_case` would say `app_image`.
    #[serde(rename = "appimage")]
    AppImage,
    Deb,
    Rpm,
    /// Under `/usr` and not ours: a distro's own package.
    System,
    Msi,
    Nsis,
    /// The Windows app as Hoard Setup leaves it, in `%LOCALAPPDATA%\hoard\app`.
    Setup,
    MacApp,
    /// Straight out of a cargo `target/` directory.
    Dev,
    Unknown,
}

#[derive(Debug, serde::Serialize)]
pub struct InstallChannel {
    kind: InstallKind,
    /// What tells two installs apart: the Flatpak's app id, the AppImage file
    /// (its binary lives on a mount that changes every start), or the path.
    detail: String,
}

#[tauri::command]
pub fn app_install_channel() -> InstallChannel {
    let exe = std::env::current_exe().unwrap_or_default();
    let kind = install_kind(&exe);
    let detail = match kind {
        InstallKind::Flatpak => std::env::var("FLATPAK_ID").ok(),
        InstallKind::AppImage => std::env::var("APPIMAGE").ok(),
        _ => None,
    }
    .unwrap_or_else(|| exe.display().to_string());
    InstallChannel { kind, detail }
}

// `cfg!` rather than `#[cfg]` so every variant is built on every platform and
// none trips `dead_code` on the CI's Windows and macOS runs.
fn install_kind(exe: &std::path::Path) -> InstallKind {
    if exe.components().any(|c| c.as_os_str() == "target") {
        return InstallKind::Dev;
    }
    if cfg!(target_os = "windows") {
        if hoard_agent::install::layout::app_path().is_ok_and(|app| app == exe) {
            return InstallKind::Setup;
        }
        // The NSIS installer leaves its uninstaller next to the binary; an MSI
        // is removed through Windows Installer and leaves nothing there.
        return if exe.with_file_name("uninstall.exe").is_file() {
            InstallKind::Nsis
        } else {
            InstallKind::Msi
        };
    }
    if cfg!(target_os = "macos") {
        return InstallKind::MacApp;
    }
    if hoard_agent::install::running_under_flatpak() {
        return InstallKind::Flatpak;
    }
    if std::env::var_os("APPIMAGE").is_some() {
        return InstallKind::AppImage;
    }
    if !exe.starts_with("/usr") {
        return InstallKind::Unknown;
    }
    // dpkg keeps a plain list of the paths each package installed, so asking it
    // is one file read and no subprocess. rpm's database is binary, and its
    // presence is the best cheap signal there.
    let exe_str = exe.to_string_lossy();
    if std::fs::read_to_string("/var/lib/dpkg/info/hoard.list")
        .is_ok_and(|list| list.lines().any(|l| l == exe_str))
    {
        return InstallKind::Deb;
    }
    if std::path::Path::new("/var/lib/rpm").is_dir()
        || std::path::Path::new("/usr/lib/sysimage/rpm").is_dir()
    {
        return InstallKind::Rpm;
    }
    InstallKind::System
}
