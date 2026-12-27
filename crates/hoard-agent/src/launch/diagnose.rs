//! Why a game does not start, or will not: `hoard launch diagnose`.
//!
//! Made for whoever has to fix it next, a person or an agent. Every finding
//! carries a stable `code` to act on, a sentence to show, and when there is
//! one, the `hoard` command that fixes it. Nothing here starts the game: it
//! reads what [`super::info`] knows, the last runs `hoard run` kept
//! ([`super::history`]), Proton's own log when there is one, and the system.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::compat::Compat;
use super::history::{self, Launch};
use super::{GameLaunch, Opener};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// `error` (it will not start, or did not), `warn` (it starts, but not as
    /// asked) or `info`.
    pub level: String,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// The values in `message`, by name, for a window that words it itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagnosis {
    pub slug: String,
    /// No finding at `error`.
    pub ok: bool,
    pub findings: Vec<Finding>,
    /// The last runs through `hoard run`, newest first.
    pub runs: Vec<Launch>,
    /// The stderr of the last run, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compat: Option<Compat>,
}

/// A run this short that ended badly is a game that failed to start.
const FAST_FAIL_SECS: u64 = 20;

struct Out<'a> {
    slug: &'a str,
    findings: Vec<Finding>,
}

impl Out<'_> {
    fn add(&mut self, level: &str, code: &str, message: String, fix: Option<String>) -> &mut Self {
        self.findings.push(Finding {
            level: level.into(),
            code: code.into(),
            message,
            fix: fix.map(|f| f.replace("<slug>", self.slug)),
            params: BTreeMap::new(),
        });
        self
    }

    /// Names a value of the finding just added.
    fn with(&mut self, key: &str, value: impl ToString) -> &mut Self {
        if let Some(f) = self.findings.last_mut() {
            f.params.insert(key.into(), value.to_string());
        }
        self
    }
}

/// Everything that can be told without the network.
pub fn check(info: &GameLaunch) -> Diagnosis {
    let mut out = Out {
        slug: &info.slug,
        findings: Vec::new(),
    };
    opener(info, &mut out);
    steam_side(info, &mut out);
    options(info, &mut out);
    let runs = history::recent(Some(&info.slug), 5);
    last_run(info, runs.first(), &mut out);
    if info.os == "linux" {
        system(&mut out);
    }
    let log = history::log_path(&info.slug)
        .ok()
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned());
    let mut d = Diagnosis {
        slug: info.slug.clone(),
        ok: true,
        findings: out.findings,
        runs,
        log,
        compat: None,
    };
    d.ok = !d.findings.iter().any(|f| f.level == "error");
    d
}

/// Whether other players' reports apply: a game through Proton or Wine on
/// Linux, not a native one.
pub fn wants_compat(info: &GameLaunch) -> bool {
    info.os == "linux" && !matches!(info.opener, Opener::Program { wine: false, .. })
}

/// What other players found, folded in as findings.
pub fn add_compat(d: &mut Diagnosis, compat: Compat) {
    let mut out = Out {
        slug: &d.slug,
        findings: Vec::new(),
    };
    if let Some(ac) = &compat.anticheat {
        let which = ac.anticheats.join(", ");
        match ac.status.as_str() {
            "denied" => {
                out.add(
                "error",
                "anticheat_denied",
                format!("Its anti-cheat ({which}) is kept off Linux by the publisher: online play will not work"),
                None,
            ).with("anticheats", &which);
            }
            "broken" => {
                out.add(
                    "error",
                    "anticheat_broken",
                    format!("Its anti-cheat ({which}) does not work under Proton"),
                    None,
                )
                .with("anticheats", &which);
            }
            _ => {}
        }
    }
    if let Some(p) = &compat.protondb {
        if p.tier == "borked" {
            out.add(
                "warn",
                "protondb_borked",
                format!("ProtonDB players rate it borked ({} reports)", p.reports),
                None,
            )
            .with("reports", p.reports);
        }
    }
    d.findings.extend(out.findings);
    d.ok = !d.findings.iter().any(|f| f.level == "error");
    d.compat = Some(compat);
}

fn opener(info: &GameLaunch, out: &mut Out) {
    match &info.opener {
        Opener::Nothing => match info.candidates.first() {
            Some(best) => {
                out.add(
                    "error",
                    "no_program",
                    format!(
                        "Nothing starts it yet; the likeliest program is {}",
                        best.path
                    ),
                    Some(format!("hoard launch set <slug> program=\"{}\"", best.path)),
                )
                .with("program", &best.path);
            }
            None => {
                out.add(
                    "error",
                    "no_program",
                    "Nothing starts it yet and no install folder was found".into(),
                    Some("hoard launch set <slug> program=<path to the game>".into()),
                );
            }
        },
        Opener::Steam {
            installed: false, ..
        } => {
            out.add(
                "error",
                "not_installed",
                "Steam knows it but has no copy installed here".into(),
                Some(
                    "hoard launch set <slug> program=<path>, if it is installed from elsewhere"
                        .into(),
                ),
            );
        }
        Opener::Program {
            program,
            wine,
            guessed,
            ..
        } => {
            let p = Path::new(program);
            let exists = p.is_file() || (info.os == "macos" && super::is_mac_app_bundle(p));
            if !exists {
                out.add(
                    "error",
                    "program_missing",
                    format!("{program} is not there any more"),
                    Some("hoard launch set <slug> program= (back to automatic)".into()),
                )
                .with("program", program);
            } else if *guessed {
                out.add(
                    "info",
                    "program_guessed",
                    format!("Hoard picked {program} on its own"),
                    Some("hoard launch set <slug> program=<another one>".into()),
                )
                .with("program", program);
            }
            if *wine && !info.tools.umu && !info.tools.wine {
                let fix = if super::compat_tools::python() {
                    "hoard compat install umu"
                } else {
                    "install python3, then: hoard compat install umu"
                };
                out.add(
                    "error",
                    "no_wine",
                    "It is a Windows program and neither umu nor Wine is installed".into(),
                    Some(fix.into()),
                );
            } else if *wine
                && info.tools.umu
                && !info.config.env.contains_key("PROTONPATH")
                && super::compat_tools::newest_proton().is_none()
            {
                out.add(
                    "warn",
                    "umu_downloads_proton",
                    "umu will download a Proton of its own the first time (about 600 MB)".into(),
                    Some("hoard compat install ge-proton".into()),
                );
            }
        }
        Opener::Store {
            uri: None,
            exe: Some(exe),
            ..
        } if !Path::new(exe).is_file() => {
            out.add(
                "error",
                "program_missing",
                format!("{exe}, which its launcher says starts it, is not there"),
                Some("hoard launch set <slug> program=<path>".into()),
            )
            .with("program", exe);
        }
        _ => {}
    }
}

fn runner_side(info: &GameLaunch, steam: &super::SteamSide, out: &mut Out) {
    if let Some((runner, slug)) = super::steam::wrapped_runner(&steam.launch_options) {
        if !Path::new(runner).is_file() {
            out.add(
                "error",
                "runner_missing",
                format!("Steam starts it through {runner}, which is gone: the game will not start"),
                Some(
                    "hoard launch steam <slug> --runner on --close-steam (or --runner off)".into(),
                ),
            )
            .with("runner", runner);
        } else if super::runner_binary().is_ok_and(|now| !same_file(&now, Path::new(runner))) {
            out.add(
                "warn",
                "runner_elsewhere",
                format!("Steam starts it through {runner}, not the Hoard installed now"),
                Some("hoard launch steam <slug> --runner on --close-steam".into()),
            )
            .with("runner", runner);
        }
        if slug != info.slug {
            out.add(
                "warn",
                "runner_other_game",
                format!("Steam hands it to Hoard as `{slug}`, so that game's options apply"),
                Some("hoard launch steam <slug> --runner on --close-steam".into()),
            )
            .with("game", slug);
        }
    } else if info.config.needs_runner() {
        out.add(
            "warn",
            "options_not_applied",
            "Its options only reach it with Hoard in front of it in Steam".into(),
            Some("hoard launch steam <slug> --runner on --close-steam".into()),
        );
    }
}

fn steam_side(info: &GameLaunch, out: &mut Out) {
    let Some(steam) = &info.steam else {
        return;
    };
    // A change waiting for Steam to close already answers these.
    let waiting = steam.waiting.clone().unwrap_or_default();
    if waiting.runner.is_none() {
        runner_side(info, steam, out);
    }
    if let Some(tool) = steam
        .compat_tool
        .as_ref()
        .filter(|_| waiting.proton.is_none())
    {
        if !steam.compat_tools.is_empty() && !steam.compat_tools.iter().any(|t| &t.name == tool) {
            out.add(
                "error",
                "proton_missing",
                format!("Steam is set to run it with {tool}, which is not installed"),
                Some("hoard launch steam <slug> --proton default --close-steam".into()),
            )
            .with("tool", tool);
        }
    }
}

fn options(info: &GameLaunch, out: &mut Out) {
    let c = &info.config;
    for (on, have, name) in [
        (c.gamemode, info.tools.gamemode, "gamemode"),
        (c.mangohud, info.tools.mangohud, "mangohud"),
        (c.gamescope, info.tools.gamescope, "gamescope"),
    ] {
        if on && !have {
            out.add(
                "warn",
                "tool_missing",
                format!("{name} is on but not installed; the game starts without it"),
                Some(format!(
                    "hoard launch set <slug> {name}=off, or install {name}"
                )),
            )
            .with("tool", name);
        }
    }
    for (line, which) in [(&c.before, "before"), (&c.after, "after")] {
        let Some(first) = line
            .as_deref()
            .map(super::split_args)
            .and_then(|a| a.into_iter().next())
        else {
            continue;
        };
        if !runs(&first) {
            out.add(
                "warn",
                "side_program_missing",
                format!("The program to run {which} the game, {first}, cannot be found"),
                Some(format!("hoard launch set <slug> {which}=")),
            )
            .with("program", &first)
            .with("which", which);
        }
    }
}

fn last_run(info: &GameLaunch, last: Option<&Launch>, out: &mut Out) {
    let Some(run) = last else {
        return;
    };
    if run.declined {
        return;
    }
    if let Some(error) = &run.error {
        out.add("error", "did_not_start", error.clone(), None);
        return;
    }
    let failed = run.code.is_some_and(|c| c != 0) && run.secs < FAST_FAIL_SECS;
    if !failed {
        return;
    }
    out.add(
        "error",
        "crashed_at_start",
        format!(
            "The last start ended after {}s with code {}",
            run.secs,
            run.code.unwrap_or(1)
        ),
        (!info.config.proton.log && info.os == "linux")
            .then(|| "hoard launch set <slug> proton.log=on, start it once, diagnose again".into()),
    )
    .with("secs", run.secs)
    .with("code", run.code.unwrap_or(1));
    let mut text: Vec<String> = run.tail.clone();
    if let Some(log) = proton_log(info, run.at) {
        text.extend(history::tail_of(&log));
    }
    read_errors(&text, out);
}

/// Proton writes `steam-<appid>.log` to the home folder when asked to log.
fn proton_log(info: &GameLaunch, since: u64) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let id = info.steam_app_id.or(match info.steam.as_ref()?.key {
        super::SteamKey::App(id) => Some(id),
        super::SteamKey::Shortcut(id) => Some(u64::from(id)),
    })?;
    let path = home.join(format!("steam-{id}.log"));
    let modified = std::fs::metadata(&path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (modified >= since).then_some(path)
}

/// What a game's last words say, in the shapes Wine, Proton and Vulkan use.
fn read_errors(lines: &[String], out: &mut Out) {
    let mut dlls: Vec<String> = Vec::new();
    let mut vulkan = false;
    let mut anticheat = false;
    let mut prefix = false;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = line.split("err:module:import_dll Library ").nth(1) {
            if let Some(dll) = rest.split_whitespace().next() {
                if !dlls.iter().any(|d| d.eq_ignore_ascii_case(dll)) {
                    dlls.push(dll.to_string());
                }
            }
        }
        vulkan |= lower.contains("vk_error_incompatible_driver")
            || (lower.contains("vkcreateinstance") && lower.contains("fail"));
        anticheat |= (lower.contains("easyanticheat") || lower.contains("battleye"))
            && (lower.contains("error")
                || lower.contains("fail")
                || lower.contains("not installed"));
        prefix |= lower.contains("wine: could not load kernel32")
            || lower.contains("wine client error")
            || lower.contains("wineserver") && lower.contains("version mismatch");
    }
    if !dlls.is_empty() {
        let runtime = dlls.iter().any(|d| {
            let d = d.to_ascii_lowercase();
            d.starts_with("msvcp") || d.starts_with("vcruntime") || d.starts_with("msvcr")
        });
        out.add(
            "error",
            "missing_dll",
            format!("Wine could not find {}", dlls.join(", ")),
            Some(if runtime {
                "winetricks -q vcrun2022 in the game's prefix, or try GE-Proton".into()
            } else {
                "try Proton Experimental or GE-Proton: hoard launch steam <slug> --proton <name> --close-steam".into()
            }),
        ).with("dlls", dlls.join(", "));
    }
    if vulkan {
        out.add(
            "error",
            "no_vulkan",
            "Vulkan did not start: the GPU driver lacks it, or the 32-bit one is missing".into(),
            Some("install the Vulkan driver (mesa-vulkan-drivers, or the NVIDIA one) with its 32-bit part".into()),
        );
    }
    if anticheat {
        out.add(
            "error",
            "anticheat_failed",
            "Its anti-cheat refused to start".into(),
            None,
        );
    }
    if prefix {
        out.add(
            "error",
            "prefix_broken",
            "Its Wine prefix looks broken or made by another Wine".into(),
            None,
        );
    }
}

fn system(out: &mut Out) {
    // Several big games (CS2, DayZ, Hogwarts Legacy) crash below this; SteamOS
    // and recent Fedora and Ubuntu ship far more.
    const WANTED: u64 = 1_048_576;
    if let Some(n) = std::fs::read_to_string("/proc/sys/vm/max_map_count")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        if n < WANTED {
            out.add(
                "info",
                "max_map_count",
                format!("vm.max_map_count is {n}; some big games crash below {WANTED}"),
                Some(format!("sudo sysctl -w vm.max_map_count={WANTED}")),
            )
            .with("now", n)
            .with("wanted", WANTED);
        }
    }
}

fn runs(program: &str) -> bool {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return p.is_file();
    }
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|d| d.join(program).is_file() || d.join(format!("{program}.exe")).is_file())
    })
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out() -> Out<'static> {
        Out {
            slug: "game",
            findings: Vec::new(),
        }
    }

    #[test]
    fn reads_wine_and_vulkan_errors() {
        let lines: Vec<String> = [
            "0024:err:module:import_dll Library MSVCP140.dll (which is needed by L\"C:\\\\g\\\\game.exe\") not found",
            "0024:err:module:import_dll Library MSVCP140.dll (which is needed by L\"x\") not found",
            "vkCreateInstance failed: VK_ERROR_INCOMPATIBLE_DRIVER",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let mut o = out();
        read_errors(&lines, &mut o);
        let codes: Vec<&str> = o.findings.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(codes, ["missing_dll", "no_vulkan"]);
        assert_eq!(o.findings[0].message, "Wine could not find MSVCP140.dll");
        assert!(o.findings[0].fix.as_deref().unwrap().contains("vcrun2022"));
    }

    #[test]
    fn fixes_name_the_game() {
        let mut o = out();
        o.add(
            "warn",
            "x",
            "m".into(),
            Some("hoard launch set <slug> a=b".into()),
        );
        assert_eq!(
            o.findings[0].fix.as_deref(),
            Some("hoard launch set game a=b")
        );
    }
}
