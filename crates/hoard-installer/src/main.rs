//! **Hoard Setup**: the window, and the thread that does the work behind it.
//!
//! There is no webview here on purpose. This is the first thing that runs on a
//! machine where nothing is installed, so it cannot depend on WebView2 or
//! WebKitGTK being present: those are among the things it is here to install.
//! Slint compiles the UI into this binary and the software renderer draws it
//! without asking the GPU for anything, which is what makes it start inside a
//! VM, over RDP, and on a handheld in whatever mode it happens to be in.
//!
//! The split is the usual one and it is not negotiable: Slint's event loop owns
//! the main thread, so the install runs on a Tokio runtime on another one and
//! reports back through [`slint::Weak::upgrade_in_event_loop`].

#![cfg_attr(windows, windows_subsystem = "windows")]

mod steps;
#[cfg(windows)]
mod updater_parent;

use std::sync::Arc;

use hoardd::setup::Want;

slint::include_modules!();

/// The eight the app itself speaks, in the order the picker lists them.
///
/// `(tag, badge, name)`: the tag selects the bundled `.po`, the badge is what
/// the button shows, and the name is the language written in itself, since somebody
/// looking for Deutsch is not helped by the word "German" in a language they
/// don't read.
const LANGUAGES: [(&str, &str, &str); 8] = [
    ("en", "EN", "English"),
    ("es", "ES", "Español"),
    ("fr", "FR", "Français"),
    ("de", "DE", "Deutsch"),
    ("pt", "PT", "Português"),
    ("it", "IT", "Italiano"),
    ("ja", "JA", "日本語"),
    ("zh", "ZH", "中文"),
];

/// Screen indices, matching `installer.slint`.
const WELCOME: i32 = 0;
const ASK: i32 = 1;
const DOING: i32 = 2;
const DONE: i32 = 3;
const FAILED: i32 = 4;
const EXISTING: i32 = 5;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a.eq_ignore_ascii_case(name));
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let version = value("--version");
    // A folder of binaries to install instead of the release's: offline, or a
    // build being tried before it ships.
    let from = value("--from").map(std::path::PathBuf::from);
    // The app that opened this one, installed from its own file: it was
    // downloaded and run without Setup, and the same release needn't come down
    // again. Whoever passes it wants the app, whatever the machine looks like.
    let app = value("--app").map(std::path::PathBuf::from);

    // `/S` is what a Windows installer answers to, and this one should answer to
    // it too: it is how an unattended deployment drives any of them, and it is
    // how every Hoard up to 1.2.1 runs its update, since this program is
    // published under the old installer's name for exactly that.
    if flag("--silent") || flag("/S") || flag("--uninstall") {
        #[cfg(windows)]
        if let Some(code) = updater_parent::step_aside(&args) {
            std::process::exit(code);
        }
        let want = if app.is_some() {
            Want::Desktop
        } else if flag("--no-desktop") {
            Want::Headless
        } else {
            Want::Keep
        };
        return silent(flag("--uninstall"), want, version, from, app);
    }
    // Opened by the app to finish moving an older install, or by "Installed
    // apps" to remove this one.
    let repair = flag("--repair");
    let remove = flag("--remove");

    // Before the window exists, so the first frame is already in the right
    // language rather than flashing English and correcting itself.
    let start_lang = system_language();
    let _ = slint::select_bundled_translation(LANGUAGES[start_lang].0);

    let ui = Installer::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_language(start_lang as i32);
    ui.set_language_codes(slint::ModelRc::new(slint::VecModel::from(
        LANGUAGES
            .iter()
            .map(|(_, badge, _)| slint::SharedString::from(*badge))
            .collect::<Vec<_>>(),
    )));
    ui.set_language_names(slint::ModelRc::new(slint::VecModel::from(
        LANGUAGES
            .iter()
            .map(|(_, _, name)| slint::SharedString::from(*name))
            .collect::<Vec<_>>(),
    )));
    ui.on_pick_language(|index| {
        if let Some((tag, _, _)) = LANGUAGES.get(index as usize) {
            // Every `@tr` in the tree re-evaluates on its own from here.
            let _ = slint::select_bundled_translation(tag);
        }
    });

    // Slint owns the main thread from `run()` on, so every await lives here.
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    // And the main thread has to be inside it too. On Linux Slint's event loop
    // opens a D-Bus session to follow the desktop's colour scheme, and zbus is
    // built in its Tokio mode here (ashpd, through hoardd, asks for it), so
    // outside a runtime the installer panicked before drawing its first frame.
    let _runtime = rt.enter();

    // Ask the disk before showing anything: on a machine that already has
    // Hoard, "Continue" leads somewhere different, and finding that out after
    // the user has committed to installing would be finding it out too late.
    let found = rt.block_on(steps::detect());
    if let Some(existing) = &found {
        ui.set_installed(true);
        ui.set_installed_version(existing.version.clone().unwrap_or_default().into());
        ui.set_installed_has_desktop(existing.has_desktop());
    }
    let found = Arc::new(found);

    // Replace the compiled-in label with the release that will actually be
    // installed, as soon as GitHub answers.
    {
        let weak = ui.as_weak();
        rt.spawn(async move {
            if let Ok(version) = steps::latest_version().await {
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    // Which decides whether the button says Update or Reinstall.
                    ui.set_up_to_date(ui.get_installed_version() == version.as_str());
                    ui.set_version(version.into());
                });
            }
        });
    }

    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    ui.on_go_ask({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                // An install this machine already has is not a question about
                // which pieces it wants; it is a question about what to do next.
                ui.set_screen(if ui.get_installed() { EXISTING } else { ASK });
            }
        }
    });

    ui.on_go_back({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_screen(WELCOME);
            }
        }
    });

    ui.on_open_license(|| {
        open_url("https://www.gnu.org/licenses/agpl-3.0.html");
    });

    ui.on_start_install({
        let weak = ui.as_weak();
        let rt = rt.clone();
        let found = found.clone();
        let version = version.clone();
        let from = from.clone();
        let app = app.clone();
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            // On an update, what to install is what is already there, so the
            // toggle was never shown, so its default must not decide.
            let want = if app.is_some() {
                Want::Desktop
            } else if found.is_some() && ui.get_installed() {
                Want::Keep
            } else if ui.get_want_desktop() {
                Want::Desktop
            } else {
                Want::Headless
            };
            ui.set_message(Default::default());
            ui.set_prompt_dismissed(false);
            ui.set_kept_path(Default::default());
            ui.set_screen(DOING);

            let weak = weak.clone();
            let version = version.clone();
            let from = from.clone();
            let app = app.clone();
            rt.spawn(async move {
                let result = steps::run(want, version, from, app, true).await;
                if let Ok(outcome) = &result {
                    log_outcome(outcome);
                }
                let _ = weak.upgrade_in_event_loop(move |ui| match result {
                    Ok(outcome) => {
                        if let Some(app) = &outcome.app {
                            let path = hoardd::setup::launchable(app);
                            ui.set_launch_path(path.to_string_lossy().to_string().into());
                            ui.set_can_launch(true);
                            // A repair the app asked for closed the app; it comes
                            // back on its own rather than waiting for a click.
                            if repair && outcome.app_was_running {
                                hoardd::setup::reopen_app(app);
                                let _ = slint::quit_event_loop();
                                return;
                            }
                        }
                        ui.set_screen(DONE);
                    }
                    Err(err) => {
                        // The agent's messages are written for a person, so
                        // they go through unedited. `{err:#}` keeps the chain:
                        // "installing the desktop app: dpkg exited with 1" says
                        // where it broke, which "1" alone does not.
                        ui.set_message(format!("{err:#}").into());
                        ui.set_prompt_dismissed(prompt_dismissed(&err));
                        ui.set_screen(FAILED);
                    }
                });
            });
        }
    });

    ui.on_start_uninstall({
        let weak = ui.as_weak();
        let rt = rt.clone();
        let found = found.clone();
        move || {
            let (Some(ui), Some(_)) = (weak.upgrade(), found.as_ref()) else {
                return;
            };
            ui.set_message(Default::default());
            ui.set_prompt_dismissed(false);
            ui.set_screen(DOING);

            let weak = weak.clone();
            rt.spawn(async move {
                let result = steps::uninstall(true).await;
                let _ = weak.upgrade_in_event_loop(move |ui| match result {
                    Ok(kept) => {
                        ui.set_can_launch(false);
                        // The path only. The sentence around it is in the UI,
                        // where a translation can reach it.
                        if let Some(path) = kept.first() {
                            ui.set_kept_path(path.display().to_string().into());
                        }
                        ui.set_screen(DONE);
                    }
                    Err(err) => {
                        ui.set_message(format!("{err:#}").into());
                        ui.set_prompt_dismissed(prompt_dismissed(&err));
                        ui.set_screen(FAILED);
                    }
                });
            });
        }
    });

    ui.on_launch({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                let path = ui.get_launch_path().to_string();
                if !path.is_empty() {
                    spawn_detached(&path);
                }
                let _ = slint::quit_event_loop();
            }
        }
    });

    // A frameless window has no bar for the system to drag, so we move it.
    ui.on_drag({
        let weak = ui.as_weak();
        move |dx, dy| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let window = ui.window();
            let at = window.position().to_logical(window.scale_factor());
            window.set_position(slint::LogicalPosition::new(at.x + dx, at.y + dy));
        }
    });

    if remove && ui.get_installed() {
        ui.set_screen(EXISTING);
    } else if repair {
        ui.invoke_start_install();
    }

    present(ui.as_weak());
    ui.run()?;
    Ok(())
}

/// What the install left undone, beside the temp directory, for whoever has to
/// ask why. The window shows the outcome; this keeps the details.
fn log_outcome(outcome: &hoardd::setup::Outcome) {
    let mut text = format!("installed {}\n", outcome.version);
    for item in &outcome.left {
        text.push_str(&format!("left: {item}\n"));
    }
    for warning in &outcome.warnings {
        text.push_str(&format!("warning: {warning}\n"));
    }
    let _ = std::fs::write(std::env::temp_dir().join("hoard-setup.log"), text);
}

/// The password prompt closed unanswered, somewhere under whatever context the
/// steps wrapped it in.
fn prompt_dismissed(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|e| e.is::<hoard_agent::install::fetch::PromptDismissed>())
}

/// Puts the window in the middle of the screen and in front, once.
///
/// Once is the whole point. An installer that opens behind the browser that
/// downloaded it looks broken, and one that stays pinned above everything is
/// worse, since you can't put it aside to read anything while it runs. So it is
/// raised on the way in and dropped back to an ordinary window a moment later,
/// after which clicking any other window puts that one in front, as it should.
///
/// It waits on `winit_window()` rather than reaching for the window straight
/// away: Slint creates it when the event loop gets going, which is *after*
/// `show()` returns, so anything eager finds nothing there and silently does
/// nothing at all.
fn present(weak: slint::Weak<Installer>) {
    use slint::winit_030::{winit, WinitWindowAccessor};

    let _ = slint::spawn_local(async move {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let Ok(window) = ui.window().winit_window().await else {
            return;
        };

        // Centre on the monitor it actually landed on, not on the primary one:
        // with two screens, "the primary monitor" is the wrong answer half the
        // time.
        if let Some(monitor) = window
            .current_monitor()
            .or_else(|| window.primary_monitor())
        {
            let screen = monitor.size();
            let origin = monitor.position();
            let size = window.outer_size();
            window.set_outer_position(winit::dpi::PhysicalPosition::new(
                origin.x + (screen.width as i32 - size.width as i32) / 2,
                origin.y + (screen.height as i32 - size.height as i32) / 2,
            ));
        }

        window.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
        window.focus_window();

        // Back to an ordinary window. Long enough that the compositor has
        // actually raised it, short enough that nobody could have clicked past
        // it yet.
        slint::Timer::single_shot(std::time::Duration::from_millis(400), move || {
            window.set_window_level(winit::window::WindowLevel::Normal);
        });
    });
}

/// The whole thing with no window: install, or take it off, and say what
/// happened in a log beside the temp directory.
///
/// A GUI binary on Windows has no console to print to, so the outcome goes to a
/// file and to the exit code. That is also what makes it usable from a script,
/// which is the reason installers have had a silent switch since forever.
fn silent(
    uninstall: bool,
    want: Want,
    version: Option<String>,
    from: Option<std::path::PathBuf>,
    app: Option<std::path::PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    let log = std::env::temp_dir().join("hoard-setup.log");
    let rt = tokio::runtime::Runtime::new()?;

    let outcome: Result<String, String> = rt.block_on(async {
        if uninstall {
            let kept = steps::uninstall(false)
                .await
                .map_err(|e| format!("{e:#}"))?;
            Ok(format!(
                "uninstalled. kept: {}",
                kept.iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        } else {
            let done = steps::run(want, version, from, app, false)
                .await
                .map_err(|e| format!("{e:#}"))?;
            let mut line = match &done.app {
                Some(path) => format!("installed {}. app at {}", done.version, path.display()),
                None => format!("installed {}. core only", done.version),
            };
            for item in &done.left {
                line.push_str(&format!("\nleft: {item}"));
            }
            for warning in &done.warnings {
                line.push_str(&format!("\nwarning: {warning}"));
            }
            // An update run by an older Hoard's updater closed the app it was
            // replacing; it comes back the way it was.
            if done.app_was_running {
                if let Some(app) = &done.app {
                    hoardd::setup::reopen_app(app);
                }
            }
            Ok(line)
        }
    });

    let (line, code) = match &outcome {
        Ok(msg) => (format!("OK: {msg}\n"), 0),
        Err(err) => (format!("FAILED: {err}\n"), 1),
    };
    let _ = std::fs::write(&log, &line);
    print!("{line}");
    std::process::exit(code);
}

/// Which of [`LANGUAGES`] this machine asks for, falling back to English.
///
/// Matched on the language part alone: `pt-BR` and `pt-PT` both get `pt`,
/// which is the honest resolution when only one Portuguese is bundled.
fn system_language() -> usize {
    let Some(locale) = sys_locale::get_locale() else {
        return 0;
    };
    language_index(&locale)
}

/// The matching half of [`system_language`], on a locale tag such as `pt-BR` or
/// `zh_CN`. Split out so it can be checked without the machine's own locale.
fn language_index(locale: &str) -> usize {
    let tag = locale
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    LANGUAGES
        .iter()
        .position(|(code, _, _)| *code == tag)
        .unwrap_or(0)
}

/// Starts the freshly installed app and lets go of it: the installer is about
/// to exit, and a child that dies with its parent would take the app with it.
fn spawn_detached(path: &str) {
    let mut command = std::process::Command::new(path);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Out of our process group, so it survives us.
        // SAFETY: `setsid` takes no arguments and only touches the child.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    let _ = command.spawn();
}

/// Opens a URL in whatever the system considers a browser.
fn open_url(url: &str) {
    #[cfg(target_os = "linux")]
    let (program, args) = ("xdg-open", vec![url]);
    #[cfg(target_os = "macos")]
    let (program, args) = ("open", vec![url]);
    // Not `cmd /C start`: a console flashed up behind Setup, and cmd splits the
    // URL at every `&`. rundll32 has no console and passes it on verbatim.
    #[cfg(target_os = "windows")]
    let (program, args) = ("rundll32.exe", vec!["url.dll,FileProtocolHandler", url]);

    let _ = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag_of(index: usize) -> &'static str {
        LANGUAGES[index].0
    }

    /// Index 0 is what every failed lookup returns, and the doc on
    /// [`system_language`] promises that fallback is English.
    #[test]
    fn english_is_first_because_it_is_the_fallback() {
        assert_eq!(tag_of(0), "en");
    }

    /// Two entries with one tag would leave the second unreachable, and two with
    /// one badge would draw two buttons nobody can tell apart.
    #[test]
    fn each_language_is_listed_once() {
        for (i, (tag, badge, _)) in LANGUAGES.iter().enumerate() {
            for (other_tag, other_badge, _) in &LANGUAGES[i + 1..] {
                assert_ne!(tag, other_tag, "tag {tag} listed twice");
                assert_ne!(badge, other_badge, "badge {badge} listed twice");
            }
        }
    }

    /// The picker offers what [`LANGUAGES`] lists, and choosing one selects the
    /// `.po` that `build.rs` bundled from `lang/<tag>/LC_MESSAGES/<crate>.po`. A
    /// tag with no file there is a button that silently does nothing. English
    /// is exempt: it is the source text, and Slint accepts `en` with no bundle.
    #[test]
    fn every_language_in_the_picker_has_a_bundled_translation() {
        let lang = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lang");
        for (tag, _, _) in LANGUAGES.iter().filter(|(tag, _, _)| *tag != "en") {
            let po = lang
                .join(tag)
                .join("LC_MESSAGES")
                .join(concat!(env!("CARGO_PKG_NAME"), ".po"));
            assert!(po.is_file(), "no translation for {tag} at {}", po.display());
        }
    }

    #[test]
    fn a_regional_locale_gets_its_language() {
        assert_eq!(tag_of(language_index("pt-BR")), "pt");
        assert_eq!(tag_of(language_index("pt-PT")), "pt");
        assert_eq!(tag_of(language_index("fr-CA")), "fr");
        assert_eq!(tag_of(language_index("zh-Hans-CN")), "zh");
    }

    /// POSIX spells it `de_DE`, and some systems shout it.
    #[test]
    fn underscores_and_case_do_not_hide_the_language() {
        assert_eq!(tag_of(language_index("de_DE")), "de");
        assert_eq!(tag_of(language_index("JA-jp")), "ja");
        assert_eq!(tag_of(language_index("it")), "it");
    }

    #[test]
    fn an_unknown_or_empty_locale_falls_back_to_english() {
        for locale in ["", "C", "xx-YY", "-", "_", "español"] {
            assert_eq!(tag_of(language_index(locale)), "en", "{locale:?}");
        }
    }

    /// The installer has no other window than this one, so the screen index is
    /// the whole navigation, and Slint only sees plain integers: a constant that
    /// drifts from the `if root.screen == N` it stands for shows the wrong
    /// screen without any error.
    #[test]
    fn screen_indices_match_the_slint_component() {
        let ui = include_str!("../ui/installer.slint");
        for (index, component) in [
            (WELCOME, "Welcome"),
            (ASK, "Ask"),
            (DOING, "Doing"),
            (DONE, "Done"),
            (FAILED, "Failed"),
            (EXISTING, "Existing"),
        ] {
            let branch = format!("if root.screen == {index}: {component} {{");
            assert!(ui.contains(&branch), "installer.slint has no `{branch}`");
        }
    }

    /// The failed screen offers to ask again only when the password prompt was
    /// dismissed, and by then the steps have wrapped that error in context.
    #[test]
    fn a_dismissed_prompt_is_found_under_context() {
        use anyhow::Context;
        use hoard_agent::install::fetch::PromptDismissed;

        let bare = anyhow::Error::new(PromptDismissed);
        assert!(prompt_dismissed(&bare));

        let wrapped = Err::<(), _>(PromptDismissed)
            .context("removing the old package")
            .context("installing the desktop app")
            .unwrap_err();
        assert!(prompt_dismissed(&wrapped));
    }

    /// It is decided by the type, so an error that only reads like it does not
    /// get the "try again" treatment.
    #[test]
    fn an_error_that_only_reads_like_a_dismissed_prompt_is_not_one() {
        let lookalike =
            anyhow::anyhow!("the password prompt closed before it was answered; try again");
        assert!(!prompt_dismissed(&lookalike));
        assert!(!prompt_dismissed(&anyhow::anyhow!("dpkg exited with 1")));
    }
}
