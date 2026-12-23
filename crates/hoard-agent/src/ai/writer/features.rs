//! What the writer head reads of a (program, folder) pair, 1:1 with
//! `writer/features.py` in the hoard-ai repository.
//!
//! Only names: the executable's path, its catalogue title when there is one, and the
//! folder's path. No file is opened.

use std::collections::{BTreeSet, HashSet};

use crate::ai_triage::features::canonicalize_path;

pub const FEATURE_COUNT: usize = 12;

/// Folders every install or save path has; they say nothing of which game it is.
#[rustfmt::skip]
const GENERIC: &[&str] = &[
    "app", "appdata", "applicationsupport", "autosave", "backup", "backups", "bin", "bin64",
    "binaries", "build", "cache", "common", "config", "content", "data", "default",
    "desktop", "documents", "downloads", "drivec", "epic", "epicgames", "files", "game",
    "games", "gog", "goggames", "home", "launcher", "library", "linux", "local",
    "localcache", "locallow", "macos", "media", "mnt", "mygames", "opt", "packages",
    "players", "profile", "profiles", "programfiles", "programfilesx86", "public",
    "release", "remote", "resources", "retail", "roaming", "run", "save", "saved",
    "savedata", "savedgames", "savegame", "savegames", "saves", "settings", "slot", "slots",
    "steam", "steamapps", "steamcloud", "steamlibrary", "storage", "systemappdata", "user",
    "users", "usr", "wgs", "win32", "win64", "windows", "x64", "x86",
];

/// Pieces of an executable's name that describe the build.
#[rustfmt::skip]
const BUILD: &[&str] = &[
    "32", "32bit", "64", "64bit", "client", "dx11", "dx12", "dx9", "final", "linux",
    "release", "retail", "shipping", "vulkan", "win32", "win64", "winx64", "x64", "x86",
];

#[rustfmt::skip]
const FILLER: &[&str] = &[
    "a", "an", "and", "complete", "definitive", "deluxe", "demo", "edition", "game", "goty",
    "hd", "in", "launcher", "of", "remastered", "the", "to", "version", "year",
];

const EXE_EXT: &[&str] = &[
    ".exe",
    ".x86_64",
    ".x86",
    ".x64",
    ".sh",
    ".appimage",
    ".bin",
];

fn roman(w: &str) -> Option<&'static str> {
    Some(match w {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "xi" => "11",
        "xii" => "12",
        "xiii" => "13",
        _ => return None,
    })
}

fn squash(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// `SpaceEngineers2` is space, engineers, 2.
fn words(s: &str) -> Vec<String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in cs.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(cur.to_lowercase());
                cur.clear();
            }
            continue;
        }
        if !cur.is_empty() {
            let p = cs[i - 1];
            let low_next = cs.get(i + 1).is_some_and(|n| n.is_lowercase());
            let digit = |c: char| c.is_numeric();
            if (c.is_uppercase()
                && (p.is_lowercase() || ((p.is_uppercase() || digit(p)) && low_next)))
                || (digit(c) && p.is_lowercase())
                || (c.is_alphabetic() && digit(p) && !c.is_uppercase())
            {
                out.push(cur.to_lowercase());
                cur.clear();
            }
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur.to_lowercase());
    }
    out
}

fn numbers(ws: &[String]) -> BTreeSet<String> {
    ws.iter()
        .filter_map(|w| match roman(w) {
            Some(n) => Some(n.to_string()),
            None if all_digits(w) && w.len() <= 4 => {
                let n = w.trim_start_matches('0');
                Some(if n.is_empty() { "0" } else { n }.to_string())
            }
            None => None,
        })
        .collect()
}

fn grams(s: &[char]) -> HashSet<[char; 3]> {
    s.windows(3).map(|w| [w[0], w[1], w[2]]).collect()
}

fn common_run(a: &[char], b: &[char]) -> usize {
    let mut best = 0;
    let mut prev = vec![0usize; b.len() + 1];
    for x in a {
        let mut cur = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            if x == y {
                cur[j + 1] = prev[j] + 1;
                best = best.max(cur[j + 1]);
            }
        }
        prev = cur;
    }
    best
}

fn exe_stem(file: &str) -> String {
    let low = file.to_lowercase();
    let cut = EXE_EXT
        .iter()
        .find(|e| low.ends_with(*e))
        .map_or(0, |e| e.len());
    let file = file.get(..file.len() - cut).unwrap_or(file);
    let parts: Vec<&str> = file
        .split(['-', '_', ' ', '.'])
        .filter(|p| !p.is_empty())
        .collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !BUILD.contains(&p.to_lowercase().as_str()))
        .collect();
    if kept.is_empty() { parts } else { kept }.join(" ")
}

/// The executable's name first, then up to three folders above it, nearest first.
pub fn program_ids(exe: &str) -> Vec<String> {
    let parts: Vec<&str> = exe.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let Some((file, folders)) = parts.split_last() else {
        return Vec::new();
    };
    let mut out = vec![exe_stem(file)];
    for (i, p) in folders.iter().enumerate().rev() {
        if out.len() == 4 {
            break;
        }
        let k = squash(p);
        let owner = i > 0 && matches!(folders[i - 1].to_lowercase().as_str(), "users" | "home");
        if k.chars().count() < 2
            || GENERIC.contains(&k.as_str())
            || p.ends_with(':')
            || owner
            || all_digits(&k)
        {
            continue;
        }
        out.push(p.to_string());
    }
    out
}

/// The folder's own names, the system's and the generic ones out.
pub fn folder_segments(folder: &str) -> Vec<String> {
    canonicalize_path(folder)
        .raw_segments
        .into_iter()
        .filter(|s| {
            let k = squash(s);
            !(s.starts_with('<')
                || k.is_empty()
                || GENERIC.contains(&k.as_str())
                || (all_digits(&k) && k.len() >= 5))
        })
        .collect()
}

/// dice, longest run over the shorter name, that run, folder words covered, program
/// words covered, acronym, saga numbers (1 the same, -1 another, -0.5 only one has it).
fn compare(pid: &str, seg: &str) -> [f64; 7] {
    let (a, b) = (squash(pid), squash(seg));
    let (aw, bw) = (words(pid), words(seg));
    let sig: Vec<String> = aw
        .iter()
        .filter(|w| !FILLER.contains(&w.as_str()))
        .cloned()
        .collect();
    let (ac, bc): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (ga, gb) = (grams(&ac), grams(&bc));
    let dice = 2.0 * ga.intersection(&gb).count() as f64 / (ga.len() + gb.len()).max(1) as f64;
    let run = common_run(&ac, &bc);
    let short = ac.len().min(bc.len());
    let rel = if short >= 3 {
        run as f64 / short as f64
    } else {
        0.0
    };
    let covered = |of: &[String], by: &[String], text: &str| {
        let hits = of
            .iter()
            .filter(|w| by.contains(w) || (w.chars().count() >= 4 && text.contains(w.as_str())))
            .count();
        hits as f64 / of.len().max(1) as f64
    };
    let mut acronym = 0.0;
    for ws in [&aw, &sig] {
        let ini: String = ws
            .iter()
            .map(|w| {
                if all_digits(w) {
                    w.clone()
                } else {
                    w.chars().take(1).collect()
                }
            })
            .collect();
        let n = ini.chars().count();
        if n >= 2
            && bc.len() >= 2
            && (b == ini
                || (bc.len() >= 3 && ini.starts_with(&b))
                || (n >= 3 && b.starts_with(&ini)))
        {
            acronym = 1.0;
        }
    }
    let (na, nb) = (numbers(&aw), numbers(&bw));
    let num = match (na.is_empty(), nb.is_empty()) {
        (true, true) => 0.0,
        _ if na == nb => 1.0,
        (false, false) => -1.0,
        _ => -0.5,
    };
    [
        dice,
        rel,
        run.min(20) as f64,
        covered(&bw, &aw, &a),
        covered(&sig, &bw, &b),
        acronym,
        num,
    ]
}

fn rank(c: &[f64; 7]) -> f64 {
    c[0] + c[1] + c[5] + 0.25 * c[6] + 0.01 * c[2]
}

pub fn pair_features(exe: &str, title: Option<&str>, segs: &[String]) -> [f32; FEATURE_COUNT] {
    let mut best = [0.0f64; 7];
    let mut top = f64::NEG_INFINITY;
    let mut near_by = [0.0, 0.0, f64::NAN];
    let mut agree = 0.0f32;
    let mut named: Vec<(usize, String)> = program_ids(exe)
        .into_iter()
        .enumerate()
        .map(|(i, p)| (i.min(1), p))
        .collect();
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        named.push((2, t.to_string()));
        near_by[2] = 0.0;
    }
    for (kind, pid) in &named {
        let mut near = 0.0f64;
        for s in segs {
            let c = compare(pid, s);
            near = near.max(c[1]).max(c[5]);
            if rank(&c) > top {
                top = rank(&c);
                best = c;
            }
        }
        near_by[*kind] = near_by[*kind].max(near);
        if near >= 0.8 {
            agree += 1.0;
        }
    }
    let mut out = [0.0f32; FEATURE_COUNT];
    for (o, v) in out.iter_mut().zip(best.iter().chain(&near_by)) {
        *o = *v as f32;
    }
    out[10] = agree;
    out[11] = segs.len().min(6) as f32;
    out
}
