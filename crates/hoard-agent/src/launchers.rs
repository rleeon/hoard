//! Enumerators for games installed by non-Steam launchers.
//!
//! Three sources, all Windows-native:
//!
//! - **Epic Games**: JSON `.item` manifests under
//!   `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests\`.
//! - **GOG Galaxy**: sqlite database at
//!   `%LOCALAPPDATA%\GOG.com\Galaxy\storage\galaxy-2.0.db`. Schema drifts
//!   between Galaxy releases, so the reader probes several known tables
//!   in order and returns whatever the first match yields.
//! - **Microsoft Store / Xbox Game Pass**: registry under
//!   `HKCU\Software\Microsoft\GamingServices\PackageRepository\Package`.
//!
//! The public surface is OS-agnostic: each function takes an `Os` and
//! returns `Vec::new()` on non-Windows. Epic and GOG perform their
//! filesystem / sqlite work in OS-agnostic Rust so the readers can be
//! exercised cross-platform with synthetic fixtures (test runs on Linux
//! still verify the parsers). The Microsoft Store reader requires the
//! Windows registry, so its real implementation lives under
//! `#[cfg(windows)]` while the non-Windows build gets a vec-empty stub.

use std::path::PathBuf;

use serde::Deserialize;

use crate::manifest::Os;

/// Which launcher discovered the game. Mirrors the `LauncherKind`
/// terminology used in the §4.2 plan: Steam stays in `steam.rs`, the
/// rest land here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherKind {
    Epic,
    Gog,
    MicrosoftStore,
}

/// One installed game discovered through a non-Steam launcher.
///
/// `app_id` is the launcher's stable identifier (Epic CatalogItemId, GOG
/// productId stringified, MS package family name), used as the key when
/// merging into the by-slug map in `detect_all`. `install_dir` is the
/// path the launcher itself recorded; the aggressive walker scans it for
/// save files in step 5 of the pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherApp {
    pub launcher: LauncherKind,
    pub app_id: String,
    pub name: String,
    pub install_dir: PathBuf,
    /// What the launcher itself starts, when it says.
    pub exe: Option<PathBuf>,
    /// How the launcher is asked to start it (sign-in, overlay and its own
    /// cloud included), when it has a way.
    pub uri: Option<String>,
}

// ---- Epic Games --------------------------------------------------------

/// JSON shape of an Epic `.item` manifest, trimmed to the fields we need.
///
/// Epic ships many additional fields per manifest (LaunchExecutable,
/// AppCategories, FormatVersion and so on); `serde` ignores unknown fields
/// by default so this minimal struct survives schema additions.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicManifest {
    install_location: Option<String>,
    display_name: Option<String>,
    catalog_item_id: Option<String>,
    catalog_namespace: Option<String>,
    app_name: Option<String>,
    launch_executable: Option<String>,
    /// Some entries (DLCs, prereqs) populate `MainGameAppName` instead of
    /// `CatalogItemId`; we fall back to it when the catalog id is empty.
    main_game_app_name: Option<String>,
}

/// Enumerate Epic Games Launcher installations.
///
/// Reads `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests\*.item` and
/// returns one entry per valid manifest. Manifests missing
/// `InstallLocation`, or pointing at a path that is not a directory, are
/// skipped. The reader is cross-platform, so tests can prepare a fixture
/// tree on Linux and call `list_installed_epic_games(Os::Windows)`.
pub fn list_installed_epic_games(os: Os) -> Vec<LauncherApp> {
    if !matches!(os, Os::Windows) {
        return Vec::new();
    }
    let Some(programdata) = std::env::var_os("PROGRAMDATA") else {
        return Vec::new();
    };
    let manifests_dir = PathBuf::from(programdata)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let entries = match std::fs::read_dir(&manifests_dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };

    let mut out: Vec<LauncherApp> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_item = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("item"));
        if !is_item {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    "Epic manifest unreadable; skipping"
                );
                continue;
            }
        };
        let manifest: EpicManifest = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    "Epic manifest parse failed; skipping"
                );
                continue;
            }
        };
        let install_location = match manifest.install_location {
            Some(s) if !s.is_empty() => PathBuf::from(s),
            _ => continue,
        };
        if !install_location.is_dir() {
            continue;
        }
        let app_id = manifest
            .catalog_item_id
            .clone()
            .filter(|s| !s.is_empty())
            .or(manifest.main_game_app_name)
            .unwrap_or_default();
        if app_id.is_empty() {
            continue;
        }
        let name = manifest.display_name.unwrap_or_else(|| app_id.clone());
        let exe = manifest
            .launch_executable
            .filter(|e| !e.is_empty())
            .map(|e| install_location.join(e));
        // The launcher's own link starts a game the way its desktop shortcut
        // does: namespace, item and app name, `:` escaped.
        let uri = manifest.app_name.filter(|a| !a.is_empty()).map(|app| {
            match (&manifest.catalog_namespace, &manifest.catalog_item_id) {
                (Some(ns), Some(item)) if !ns.is_empty() && !item.is_empty() => format!(
                    "com.epicgames.launcher://apps/{ns}%3A{item}%3A{app}?action=launch&silent=true"
                ),
                _ => format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"),
            }
        });
        out.push(LauncherApp {
            launcher: LauncherKind::Epic,
            app_id,
            name,
            install_dir: install_location,
            exe,
            uri,
        });
    }

    out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    out.dedup_by(|a, b| a.app_id == b.app_id);
    tracing::info!(apps = out.len(), "Epic Games scan complete");
    out
}

// ---- GOG Galaxy --------------------------------------------------------

/// Enumerate games installed from GOG (Galaxy database and Windows registry).
///
/// Checks both `%PROGRAMDATA%\GOG.com\Galaxy\storage\galaxy-2.0.db` (where
/// Galaxy 2.0 writes its database) and `%LOCALAPPDATA%` in read-only mode, and
/// on Windows also reads `HKLM\SOFTWARE\{WOW6432Node\,}GOG.com\Games` so games
/// installed without Galaxy are picked up directly with their `exe`. Returns
/// `Vec::new()` when nothing is present or readable, and never panics.
pub fn list_installed_gog_games(os: Os) -> Vec<LauncherApp> {
    if !matches!(os, Os::Windows) {
        return Vec::new();
    }
    #[cfg(any(windows, test))]
    {
        let mut out = Vec::new();
        for var in ["PROGRAMDATA", "LOCALAPPDATA"] {
            let Some(root) = std::env::var_os(var) else {
                continue;
            };
            let db = PathBuf::from(root)
                .join("GOG.com")
                .join("Galaxy")
                .join("storage")
                .join("galaxy-2.0.db");
            if db.is_file() {
                out.extend(gog_read_db(&db));
            }
        }
        #[cfg(windows)]
        out.extend(gog_read_registry());
        merge_gog_apps(out)
    }
    #[cfg(not(any(windows, test)))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn gog_read_registry() -> Vec<LauncherApp> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for root in [
        r"SOFTWARE\WOW6432Node\GOG.com\Games",
        r"SOFTWARE\GOG.com\Games",
    ] {
        let Ok(games_key) = hklm.open_subkey_with_flags(root, KEY_READ) else {
            continue;
        };
        for sub_name in games_key.enum_keys().flatten() {
            let Ok(sub) = games_key.open_subkey_with_flags(&sub_name, KEY_READ) else {
                continue;
            };
            // DLC keys share the base game's folder with an empty `exe` and link
            // back to it via `dependsOn`.
            if sub
                .get_value::<String, _>("dependsOn")
                .is_ok_and(|d| !d.trim().is_empty())
            {
                continue;
            }
            let Ok(raw_path) = sub.get_value::<String, _>("path") else {
                continue;
            };
            let trimmed_path = raw_path.trim();
            if trimmed_path.is_empty() {
                continue;
            }
            let install_dir = PathBuf::from(trimmed_path);
            if !install_dir.is_dir() {
                continue;
            }
            let app_id = sub
                .get_value::<String, _>("gameID")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(sub_name);
            let name = sub
                .get_value::<String, _>("gameName")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    install_dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| app_id.clone());
            let exe = sub
                .get_value::<String, _>("exe")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .or_else(|| crate::launch::stores::gog_primary_exe(&install_dir, &app_id));
            out.push(LauncherApp {
                launcher: LauncherKind::Gog,
                app_id,
                name,
                install_dir,
                exe,
                uri: None,
            });
        }
    }
    tracing::info!(apps = out.len(), "GOG registry scan complete");
    out
}

#[cfg(any(windows, test))]
fn merge_gog_apps(mut apps: Vec<LauncherApp>) -> Vec<LauncherApp> {
    let dir_key = |p: &std::path::Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    };
    apps.sort_by(|a, b| {
        a.app_id
            .cmp(&b.app_id)
            .then(a.exe.is_none().cmp(&b.exe.is_none()))
    });
    apps.dedup_by(|a, b| a.app_id == b.app_id);
    let dirs_with_exe: std::collections::HashSet<String> = apps
        .iter()
        .filter(|a| a.exe.is_some())
        .map(|a| dir_key(&a.install_dir))
        .collect();
    // Drop executable-less DLC rows that omit `dependsOn` when the base game
    // sharing that directory already resolved an executable.
    apps.retain(|a| a.exe.is_some() || !dirs_with_exe.contains(&dir_key(&a.install_dir)));
    apps
}

/// Open the Galaxy database read-only and try the known table shapes in
/// order. The first successful query wins. The function is OS-agnostic
/// because `rusqlite` with the `bundled` feature ships its own SQLite, so
/// the same code path runs on Linux test hosts and Windows targets.
#[cfg(any(windows, test))]
fn gog_read_db(db: &std::path::Path) -> Vec<LauncherApp> {
    use rusqlite::{Connection, OpenFlags};

    let conn = match Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(
                path = %db.display(),
                error = %e,
                "GOG Galaxy db open failed; skipping"
            );
            return Vec::new();
        }
    };

    // Candidate (productId, productName, installationPath) shapes. Galaxy
    // has shipped at least these tables over the years; we probe in this
    // order and stop at the first that yields rows.
    const QUERIES: &[&str] = &[
        "SELECT productId, productName, installationPath \
         FROM Builds WHERE installationPath IS NOT NULL AND installationPath <> ''",
        "SELECT productId, productName, installationPath \
         FROM InstalledExternalProducts \
         WHERE installationPath IS NOT NULL AND installationPath <> ''",
        "SELECT productId, productName, installationPath \
         FROM LimitedDetails WHERE installationPath IS NOT NULL AND installationPath <> ''",
    ];

    for sql in QUERIES {
        let mut stmt = match conn.prepare(sql) {
            Ok(s) => s,
            Err(e) => {
                tracing::debug!(error = %e, sql, "GOG Galaxy probe failed; trying next");
                continue;
            }
        };
        let rows = stmt.query_map([], |row| {
            let product_id: i64 = row.get(0)?;
            let name: String = row.get(1)?;
            let install_path: String = row.get(2)?;
            Ok((product_id, name, install_path))
        });
        let rows = match rows {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!(error = %e, sql, "GOG Galaxy query_map failed; trying next");
                continue;
            }
        };

        let mut out: Vec<LauncherApp> = Vec::new();
        for row in rows.flatten() {
            let (product_id, name, install_path) = row;
            let install_dir = PathBuf::from(&install_path);
            if !install_dir.is_dir() {
                continue;
            }
            let exe = crate::launch::stores::gog_primary_exe(&install_dir, &product_id.to_string());
            out.push(LauncherApp {
                launcher: LauncherKind::Gog,
                app_id: product_id.to_string(),
                name,
                install_dir,
                exe,
                uri: None,
            });
        }
        if !out.is_empty() {
            out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
            out.dedup_by(|a, b| a.app_id == b.app_id);
            tracing::info!(apps = out.len(), sql, "GOG Galaxy scan complete");
            return out;
        }
    }

    tracing::info!(
        path = %db.display(),
        "GOG Galaxy db opened but no known table yielded rows"
    );
    Vec::new()
}

// ---- Microsoft Store / Xbox Game Pass ---------------------------------

/// Enumerate games installed via Microsoft Store / Xbox Game Pass.
///
/// Each installed game has a subkey under
/// `HKCU\Software\Microsoft\GamingServices\PackageRepository\Package`
/// carrying a `Root` value with the install directory. The subkey name
/// is the package family name and doubles as the app id; without
/// AppxManifest metadata the display name falls back to that same value.
///
/// Unlike Epic and GOG this reader cannot be exercised cross-platform, because
/// `winreg::RegKey` does not compile on non-Windows targets, so the
/// real implementation is `#[cfg(windows)]` and the non-Windows build
/// gets a vec-empty stub.
pub fn list_installed_msstore_games(os: Os) -> Vec<LauncherApp> {
    if !matches!(os, Os::Windows) {
        return Vec::new();
    }
    msstore_impl()
}

#[cfg(windows)]
fn msstore_impl() -> Vec<LauncherApp> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let root_key =
        match hkcu.open_subkey("Software\\Microsoft\\GamingServices\\PackageRepository\\Package") {
            Ok(k) => k,
            Err(e) => {
                tracing::debug!(
                    error = %e,
                    "MS Store registry root absent; nothing to enumerate"
                );
                return Vec::new();
            }
        };

    let mut out: Vec<LauncherApp> = Vec::new();
    for name in root_key.enum_keys().flatten() {
        let subkey = match root_key.open_subkey(&name) {
            Ok(k) => k,
            Err(e) => {
                tracing::debug!(
                    package = %name,
                    error = %e,
                    "MS Store subkey unreadable; skipping"
                );
                continue;
            }
        };
        let root_value: String = match subkey.get_value("Root") {
            Ok(v) => v,
            Err(_) => continue,
        };
        let install_dir = PathBuf::from(root_value);
        if !install_dir.is_dir() {
            continue;
        }
        let (display_name, uri) = msstore_appx_meta(&install_dir, &name);
        out.push(LauncherApp {
            launcher: LauncherKind::MicrosoftStore,
            app_id: name.clone(),
            name: display_name.unwrap_or(name),
            install_dir,
            exe: None,
            uri,
        });
    }

    out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    out.dedup_by(|a, b| a.app_id == b.app_id);
    tracing::info!(apps = out.len(), "Microsoft Store scan complete");
    out
}

#[cfg(not(windows))]
fn msstore_impl() -> Vec<LauncherApp> {
    Vec::new()
}

/// Reads the display name and first application id from `AppxManifest.xml`
/// (in the package root or `Content/` for GDK titles) so MS Store games match
/// by real title and open via `shell:AppsFolder\<pfn>!<app_id>`.
#[cfg_attr(not(windows), allow(dead_code))]
fn msstore_appx_meta(install_dir: &std::path::Path, pfn: &str) -> (Option<String>, Option<String>) {
    let xml = [
        install_dir.join("AppxManifest.xml"),
        install_dir.join("Content").join("AppxManifest.xml"),
    ]
    .into_iter()
    .find_map(|p| std::fs::read_to_string(p).ok());
    let Some(xml) = xml else {
        return (None, None);
    };
    let display = xml_tag_text(&xml, "DisplayName")
        .filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"));
    let app_id = xml_application_id(&xml);
    let uri = app_id.map(|id| format!("shell:AppsFolder\\{pfn}!{id}"));
    (display, uri)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)?;
    let text = xml[start..start + end]
        .trim()
        .replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&quot;", "\"");
    (!text.is_empty()).then_some(text)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn xml_application_id(xml: &str) -> Option<String> {
    let after = xml.split("<Application ").nth(1)?;
    let tag = after.split('>').next()?;
    for attr in ["Id=\"", "Id='"] {
        if let Some(rest) = tag.split(attr).nth(1) {
            let quote = attr.as_bytes()[3] as char;
            let val = rest.split(quote).next()?.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Run `f` with the named env var set to `value`, holding the
    /// crate's process-wide env lock so parallel tests don't race.
    /// Restores the previous value (or removes it if unset before).
    fn with_env<F: FnOnce()>(var: &str, value: &Path, f: F) {
        let _guard = crate::test_lock::ENV
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os(var);
        std::env::set_var(var, value);
        f();
        match prev {
            Some(v) => std::env::set_var(var, v),
            None => std::env::remove_var(var),
        }
    }

    // ---- Epic ----------------------------------------------------------

    #[test]
    fn epic_returns_empty_on_non_windows() {
        let tmp = tempfile::tempdir().unwrap();
        with_env("PROGRAMDATA", tmp.path(), || {
            assert!(list_installed_epic_games(Os::Linux).is_empty());
            assert!(list_installed_epic_games(Os::Mac).is_empty());
        });
    }

    #[test]
    fn epic_returns_empty_when_dir_missing() {
        let tmp = tempfile::tempdir().unwrap();
        // PROGRAMDATA exists but the Epic subtree does not.
        with_env("PROGRAMDATA", tmp.path(), || {
            assert!(list_installed_epic_games(Os::Windows).is_empty());
        });
    }

    #[test]
    fn epic_parses_item_manifests() {
        let tmp = tempfile::tempdir().unwrap();
        let programdata = tmp.path();
        let manifests = programdata
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        std::fs::create_dir_all(&manifests).unwrap();

        let install_dir = tmp.path().join("Games").join("Some Game");
        std::fs::create_dir_all(&install_dir).unwrap();

        let manifest_json = serde_json::json!({
            "FormatVersion": 0,
            "InstallLocation": install_dir.to_string_lossy(),
            "DisplayName": "Some Game",
            "CatalogItemId": "abc123",
            "CatalogNamespace": "ns9",
            "AppName": "SomeGame",
            "MainGameAppName": "SomeGame",
            "LaunchExecutable": "SomeGame.exe",
        });
        std::fs::write(
            manifests.join("SomeGame.item"),
            serde_json::to_string_pretty(&manifest_json).unwrap(),
        )
        .unwrap();

        // A second manifest whose InstallLocation does not exist must be
        // dropped (Epic occasionally leaves dangling manifests after
        // uninstall).
        let dangling = serde_json::json!({
            "InstallLocation": tmp.path().join("nonexistent").to_string_lossy(),
            "DisplayName": "Ghost",
            "CatalogItemId": "ghost",
        });
        std::fs::write(
            manifests.join("Ghost.item"),
            serde_json::to_string(&dangling).unwrap(),
        )
        .unwrap();

        // A non-`.item` file must be ignored.
        std::fs::write(manifests.join("README.txt"), "ignore me").unwrap();

        with_env("PROGRAMDATA", programdata, || {
            let apps = list_installed_epic_games(Os::Windows);
            assert_eq!(apps.len(), 1, "got {apps:?}");
            assert_eq!(apps[0].launcher, LauncherKind::Epic);
            assert_eq!(apps[0].app_id, "abc123");
            assert_eq!(apps[0].name, "Some Game");
            assert_eq!(apps[0].install_dir, install_dir);
            assert_eq!(apps[0].exe, Some(install_dir.join("SomeGame.exe")));
            assert_eq!(
                apps[0].uri.as_deref(),
                Some("com.epicgames.launcher://apps/ns9%3Aabc123%3ASomeGame?action=launch&silent=true")
            );
        });
    }

    // ---- GOG -----------------------------------------------------------

    #[test]
    fn gog_returns_empty_on_non_windows() {
        let tmp = tempfile::tempdir().unwrap();
        with_env("LOCALAPPDATA", tmp.path(), || {
            assert!(list_installed_gog_games(Os::Linux).is_empty());
        });
    }

    #[test]
    fn gog_returns_empty_when_db_missing() {
        let tmp = tempfile::tempdir().unwrap();
        with_env("LOCALAPPDATA", tmp.path(), || {
            assert!(list_installed_gog_games(Os::Windows).is_empty());
        });
    }

    #[test]
    fn gog_parses_synthetic_sqlite() {
        let tmp = tempfile::tempdir().unwrap();
        let localappdata = tmp.path();
        let db_dir = localappdata.join("GOG.com").join("Galaxy").join("storage");
        std::fs::create_dir_all(&db_dir).unwrap();
        let db_path = db_dir.join("galaxy-2.0.db");

        let install_dir = tmp.path().join("Games").join("Hyperdrive");
        std::fs::create_dir_all(&install_dir).unwrap();

        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "CREATE TABLE Builds (productId INTEGER, productName TEXT, installationPath TEXT)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Builds (productId, productName, installationPath) VALUES (?1, ?2, ?3)",
                rusqlite::params![1207659999_i64, "Hyperdrive", install_dir.to_string_lossy(),],
            )
            .unwrap();
            // A second row pointing at a path that does not exist must be
            // dropped: GOG sometimes keeps stale install rows after a
            // delete.
            conn.execute(
                "INSERT INTO Builds (productId, productName, installationPath) VALUES (?1, ?2, ?3)",
                rusqlite::params![9999_i64, "Ghost", tmp.path().join("nope").to_string_lossy(),],
            )
            .unwrap();
        }

        with_env("LOCALAPPDATA", localappdata, || {
            let apps = list_installed_gog_games(Os::Windows);
            assert_eq!(apps.len(), 1, "got {apps:?}");
            assert_eq!(apps[0].launcher, LauncherKind::Gog);
            assert_eq!(apps[0].app_id, "1207659999");
            assert_eq!(apps[0].name, "Hyperdrive");
            assert_eq!(apps[0].install_dir, install_dir);
        });
    }

    #[test]
    fn gog_returns_empty_when_no_known_table_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let localappdata = tmp.path();
        let db_dir = localappdata.join("GOG.com").join("Galaxy").join("storage");
        std::fs::create_dir_all(&db_dir).unwrap();
        let db_path = db_dir.join("galaxy-2.0.db");

        // Database opens fine but contains no table the reader knows
        // about, so it must collapse to an empty vec without a panic.
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute("CREATE TABLE Unrelated (x INTEGER)", [])
                .unwrap();
        }

        with_env("LOCALAPPDATA", localappdata, || {
            assert!(list_installed_gog_games(Os::Windows).is_empty());
        });
    }

    #[test]
    fn gog_merge_prefers_entry_with_exe_and_drops_sibling_dlcs() {
        let dir = PathBuf::from(r"C:\GOG Games\Offworld Trading Company");
        let exe = dir.join("Offworld.exe");
        let merged = merge_gog_apps(vec![
            LauncherApp {
                launcher: LauncherKind::Gog,
                app_id: "1094440425".into(),
                name: "Offworld DLC".into(),
                install_dir: dir.clone(),
                exe: None,
                uri: None,
            },
            LauncherApp {
                launcher: LauncherKind::Gog,
                app_id: "1574464714".into(),
                name: "Offworld Trading Company".into(),
                install_dir: dir.clone(),
                exe: None,
                uri: None,
            },
            LauncherApp {
                launcher: LauncherKind::Gog,
                app_id: "1574464714".into(),
                name: "Offworld Trading Company".into(),
                install_dir: dir,
                exe: Some(exe.clone()),
                uri: None,
            },
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].app_id, "1574464714");
        assert_eq!(merged[0].exe, Some(exe));
    }

    // ---- Microsoft Store ----------------------------------------------

    #[test]
    fn msstore_reads_appx_manifest_name_and_uri() {
        let tmp = tempfile::tempdir().unwrap();
        let content = tmp.path().join("Content");
        std::fs::create_dir_all(&content).unwrap();
        std::fs::write(
            content.join("AppxManifest.xml"),
            r#"<Package><Properties><DisplayName>Starfield</DisplayName></Properties>
               <Applications><Application Id="Game" Executable="Starfield.exe" /></Applications></Package>"#,
        )
        .unwrap();
        let (name, uri) = msstore_appx_meta(tmp.path(), "Bethesda.Starfield_abc");
        assert_eq!(name.as_deref(), Some("Starfield"));
        assert_eq!(
            uri.as_deref(),
            Some(r"shell:AppsFolder\Bethesda.Starfield_abc!Game")
        );
    }

    #[test]
    fn msstore_returns_empty_on_non_windows() {
        assert!(list_installed_msstore_games(Os::Linux).is_empty());
        assert!(list_installed_msstore_games(Os::Mac).is_empty());
    }

    /// On a real Windows host the user's `HKCU` may carry MS Store
    /// entries we cannot synthesise without writing to the real registry
    /// (which would pollute the user's machine). Ignored by default,
    /// run with `cargo test -- --ignored` on a Windows box that has at
    /// least one MS Store game installed to smoke-test the reader.
    #[cfg(windows)]
    #[test]
    #[ignore = "requires real HKCU MS Store packages; pollutes user registry to fixture"]
    fn msstore_returns_packages_on_windows_test_env() {
        let apps = list_installed_msstore_games(Os::Windows);
        // Cannot assert non-empty (CI machine may have zero packages),
        // but at least exercise the code path without panic.
        for app in &apps {
            assert_eq!(app.launcher, LauncherKind::MicrosoftStore);
            assert!(app.install_dir.is_dir());
        }
    }
}
