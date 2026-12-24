//! Did this program write this folder? Asked before a save is tied to a process.
//!
//! The process model says a program is a game, and the saves model that a folder
//! holds saves, but neither sees the other half: with Rust the only game open, a
//! touch on `My Games/Fallout4/Saves` filed Fallout 4 under `RustClient.exe`
//! (24-11-2026), and of 21 folders that Windows had learned, five were like it.
//! This reads the pair. The catalogue goes first, for the folders under a codename
//! (Trek to Yomi saves in `Ronin`); then the head trained on right and crossed pairs.
//!
//! In doubt nothing is tied: a save goes on without a process, and a wrong one counts
//! its hours and holds its restores.

pub mod features;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use hoard_manifest::ludusavi::{self, LudusaviEntry};

use self::features::{folder_segments, pair_features, program_ids, FEATURE_COUNT};
use crate::ai_triage::explore::normalize_catalog_template;
use crate::ai_triage::features::{canonicalize_path, fnv1a_32};
use crate::ai_triage::model::{read_ensemble, sigmoid_f64, FlatEnsemble};

const SCHEMA_VERSION: u32 = 1;
const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../../data/hoard_writer.bin");
const HEADER: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Fits,
    Doubt,
    Foreign,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WriterVerdict {
    pub fit: Fit,
    /// `None` when the catalogue settled it.
    pub p: Option<f32>,
}

#[derive(Debug)]
pub struct WriterModel {
    pub build_id: u32,
    platt: (f32, f32),
    tau_fits: f32,
    tau_foreign: f32,
    ensemble: FlatEnsemble,
}

impl WriterModel {
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() < HEADER || &b[..4] != b"HWRT" {
            return Err("not a writer model".into());
        }
        let u = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let f = |at: usize| f32::from_bits(u(at));
        if u(4) != SCHEMA_VERSION {
            return Err(format!(
                "writer model schema {}, wanted {SCHEMA_VERSION}",
                u(4)
            ));
        }
        let (trees, nodes) = (u(28) as usize, u(32) as usize);
        if b.len() != HEADER + trees * 4 + nodes * 12 {
            return Err("writer model: wrong size".into());
        }
        let mut at = HEADER;
        let ensemble = read_ensemble(b, &mut at, trees, nodes)?;
        let sound = ensemble
            .nodes
            .iter()
            .all(|n| n.feature == 255 || (n.feature as usize) < FEATURE_COUNT);
        if !sound {
            return Err("writer model: a node reads a feature that isn't there".into());
        }
        Ok(Self {
            build_id: u(8),
            platt: (f(12), f(16)),
            tau_fits: f(20),
            tau_foreign: f(24),
            ensemble,
        })
    }

    fn probability(&self, exe: &str, title: Option<&str>, segs: &[String]) -> f32 {
        let raw = self.ensemble.predict_raw(&pair_features(exe, title, segs));
        sigmoid_f64(self.platt.0 as f64 * raw + self.platt.1 as f64) as f32
    }
}

fn model() -> &'static WriterModel {
    static MODEL: OnceLock<WriterModel> = OnceLock::new();
    MODEL.get_or_init(|| {
        WriterModel::from_bytes(EMBEDDED_MODEL_BYTES).expect("embedded hoard_writer.bin must parse")
    })
}

pub fn build_id() -> u32 {
    model().build_id
}

type Asked = (PathBuf, PathBuf, String);
const ASKED_CAP: usize = 512;

/// Whether `exe` is the game that writes `dir`. `save_name` is the game the folder is
/// already tracked as, empty when nobody tracks it: the program may be named like the
/// game while the folder isn't.
///
/// `None` with the process model switched off: then nothing changes, as in 1.3.
pub fn judge(exe: &Path, dir: &Path, save_name: &str) -> Option<WriterVerdict> {
    if !crate::ai::process::is_enabled() {
        return None;
    }
    static ASKED: OnceLock<Mutex<HashMap<Asked, WriterVerdict>>> = OnceLock::new();
    // The catalogue is ~50 MB and a poll must not be the one to load it. Without it
    // the answer is the head's alone, and is asked again once it is there.
    let book = ludusavi::is_loaded();
    let key = (exe.to_path_buf(), dir.to_path_buf(), save_name.to_string());
    let asked = ASKED.get_or_init(Default::default);
    let share = |v: &WriterVerdict| {
        crate::ai::report::writer(exe, dir, save_name, format!("{:?}", v.fit), v.p, build_id())
    };
    let known = asked.lock().ok().and_then(|m| m.get(&key).copied());
    if let Some(v) = known {
        share(&v);
        return Some(v);
    }
    let v = ask(exe, dir, save_name, book);
    if !book {
        tracing::debug!(
            exe = %exe.display(),
            dir = %dir.display(),
            fit = ?v.fit,
            p = v.p,
            "ai: writer asked before the catalogue was there"
        );
        return Some(v);
    }
    tracing::info!(
        exe = %exe.display(),
        dir = %dir.display(),
        fit = ?v.fit,
        p = v.p,
        "ai: is this program the one that writes this folder"
    );
    if let Ok(mut m) = asked.lock() {
        if m.len() >= ASKED_CAP {
            m.clear();
        }
        m.insert(key, v);
    }
    share(&v);
    Some(v)
}

fn ask(exe: &Path, dir: &Path, save_name: &str, book: bool) -> WriterVerdict {
    let settled = |fit| WriterVerdict { fit, p: None };
    if exe
        .parent()
        .is_some_and(|home| home.components().count() > 3 && dir.starts_with(home))
    {
        return settled(Fit::Fits);
    }
    let exe_str = exe.to_string_lossy();
    let known = if book {
        catalogued(&exe_str)
    } else {
        Vec::new()
    };
    let canon = canonicalize_path(&dir.to_string_lossy()).canonical_str;
    if known.iter().any(|e| writes_there(e, &canon, dir)) {
        return settled(Fit::Fits);
    }
    let title = known.first().map(|e| e.display_name.as_str());
    let m = model();
    let mut p = m.probability(&exe_str, title, &folder_segments(&dir.to_string_lossy()));
    // A saga is where names mislead: `CivilizationV.exe` reads 0.71 on Civilization
    // VI's folder. If the catalogue gives this very folder to other games, they win.
    if p >= m.tau_fits && !known.is_empty() && someone_elses(&canon) {
        return settled(Fit::Foreign);
    }
    if !save_name.is_empty() {
        p = p.max(m.probability(&exe_str, title, &[save_name.to_string()]));
    }
    let fit = if p >= m.tau_fits {
        Fit::Fits
    } else if p < m.tau_foreign {
        Fit::Foreign
    } else {
        Fit::Doubt
    };
    WriterVerdict { fit, p: Some(p) }
}

/// The catalogue's games this program can be: by its executable when one game claims
/// that name, and by the folders it runs from.
fn catalogued(exe: &str) -> Vec<&'static LudusaviEntry> {
    let mut out: Vec<&'static LudusaviEntry> = ludusavi::find_by_exe(exe).into_iter().collect();
    for folder in program_ids(exe).iter().skip(1) {
        if let Some(e) = ludusavi::find_by_canon_name(folder) {
            if !out.iter().any(|o| o.slug == e.slug) {
                out.push(e);
            }
        }
    }
    out
}

fn templates(e: &LudusaviEntry) -> impl Iterator<Item = String> + '_ {
    [&e.paths.windows, &e.paths.linux, &e.paths.mac]
        .into_iter()
        .flatten()
        .filter_map(|p| normalize_catalog_template(&p.path))
        // `<gamedir>/save` names no game: every title has one.
        .filter(|(t, _)| !t.starts_with("<gamedir>"))
        .map(|(t, _)| t)
}

/// The entry keeps its saves in this folder, above it or below it, or the folder goes
/// by its Steam id (`Steam/RUNE/427520`, `userdata/1/427520`).
fn writes_there(e: &LudusaviEntry, canon: &str, dir: &Path) -> bool {
    let under =
        |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'));
    if templates(e).any(|t| under(canon, &t) || (canon.contains('/') && under(&t, canon))) {
        return true;
    }
    e.steam_app_id.iter().chain(&e.steam_extra_ids).any(|id| {
        let id = id.to_string();
        dir.components()
            .any(|c| c.as_os_str().to_str() == Some(id.as_str()))
            || dir.join(&id).is_dir()
    })
}

/// Some game in the catalogue keeps its saves in exactly this folder. Hashes, not
/// paths, so the whole catalogue stays under 1 MB.
fn someone_elses(canon: &str) -> bool {
    static OWNED: OnceLock<HashSet<u32>> = OnceLock::new();
    OWNED
        .get_or_init(|| {
            ludusavi::catalog()
                .iter()
                .flat_map(templates)
                .map(|t| fnv1a_32(t.as_bytes()))
                .collect()
        })
        .contains(&fnv1a_32(canon.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(exe: &str, dir: &str) -> f32 {
        model().probability(exe, None, &folder_segments(dir))
    }

    #[test]
    fn a_program_is_told_from_the_ones_that_only_ran_at_the_time() {
        let factorio = r"C:\Games\Factorio\bin\x64\factorio.exe";
        let docs = r"C:\Users\u\Documents";
        // The pairs a Windows had learned on its own by 23-12-2026.
        for (exe, dir) in [
            (
                factorio,
                r"C:\Users\u\AppData\Roaming\Factorio\saves".to_string(),
            ),
            (
                r"C:\Games\Stellaris\stellaris.exe",
                format!(r"{docs}\Paradox Interactive\Stellaris\save games"),
            ),
            (
                r"D:\Games\Age.of.Darkness.Final.Stand\game\Achilles\Binaries\Win64\Achilles-Win64-Shipping.exe",
                format!(r"{docs}\My Games\AgeOfDarkness\Saves"),
            ),
            (
                r"C:\Program Files (x86)\Surviving Mars Relaunched Machine Utopia\Mars.exe",
                r"C:\Users\u\Saved Games\Surviving Mars Relaunched".to_string(),
            ),
        ] {
            assert!(p(exe, &dir) >= model().tau_fits, "{exe} writes {dir}");
        }
        for (exe, dir) in [
            (
                r"C:\Program Files (x86)\Steam\steamapps\common\Rust\RustClient.exe",
                format!(r"{docs}\My Games\Fallout4\Saves"),
            ),
            (
                factorio,
                format!(r"{docs}\Paradox Interactive\Europa Universalis V\save games"),
            ),
            (factorio, format!(r"{docs}\My Games\Offworld\Saves")),
            (
                r"C:\Games\Fallout 3 Game of the Year Edition\Fallout3.exe",
                format!(r"{docs}\My Games\Fallout4\Saves"),
            ),
            (
                r"C:\Games\The Witcher 2\bin\witcher2.exe",
                format!(r"{docs}\The Witcher 3\gamesaves"),
            ),
        ] {
            assert!(
                p(exe, &dir) < model().tau_foreign,
                "{exe} doesn't write {dir}"
            );
        }
    }

    #[test]
    fn the_catalogue_settles_codenames_and_steam_ids() {
        let entry = |name: &str| {
            ludusavi::find_by_canon_name(name).unwrap_or_else(|| panic!("{name} in the catalogue"))
        };
        let canon = |d: &str| canonicalize_path(d).canonical_str;
        let ronin = r"C:\Users\u\AppData\Local\Ronin\Saved\SaveGames";
        assert!(p(r"C:\Games\Trek to Yomi\TrekToYomi.exe", ronin) < model().tau_fits);
        assert!(writes_there(
            entry("Trek to Yomi"),
            &canon(ronin),
            Path::new(ronin)
        ));

        let tmp = tempfile::tempdir().unwrap();
        let rune = tmp.path().join("Steam/RUNE");
        std::fs::create_dir_all(rune.join("427520/remote")).unwrap();
        assert!(writes_there(
            entry("Factorio"),
            &canon(&rune.to_string_lossy()),
            &rune
        ));
        assert!(!writes_there(
            entry("Stellaris"),
            &canon(&rune.to_string_lossy()),
            &rune
        ));
    }

    #[test]
    fn a_bad_model_is_refused() {
        assert!(WriterModel::from_bytes(b"HWRT").is_err());
        let mut b = EMBEDDED_MODEL_BYTES.to_vec();
        assert!(WriterModel::from_bytes(&b[..b.len() - 1]).is_err());
        b[4] = 9;
        assert!(WriterModel::from_bytes(&b).is_err());
    }

    /// Same answer as the trainer on every held-out pair. The pairs stay out of the
    /// repository: `HOARD_WRITER_PAIRS=<writer_parity_fixtures.json>`.
    #[test]
    #[ignore]
    fn it_answers_like_the_trainer() {
        let raw = std::fs::read(std::env::var("HOARD_WRITER_PAIRS").unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&raw).unwrap();
        let mut off = 0;
        let mut seen: HashMap<String, [u32; 3]> = HashMap::new();
        let t = std::time::Instant::now();
        for r in &rows {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let title = r["title"].as_str();
            let got = model().probability(&s("exe"), title, &folder_segments(&s("dir")));
            if (got as f64 - r["p"].as_f64().unwrap()).abs() > 1e-4 {
                off += 1;
                if off <= 5 {
                    eprintln!("{got} != {} {} -> {}", r["p"], s("exe"), s("dir"));
                }
            }
        }
        eprintln!(
            "{} pairs, {off} differ, {:?} each",
            rows.len(),
            t.elapsed() / rows.len() as u32
        );
        // And the whole question, catalogue included.
        ludusavi::catalog();
        let t = std::time::Instant::now();
        for r in &rows {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            for (n, name) in [String::new(), s("of")].iter().enumerate() {
                let fit = ask(Path::new(&s("exe")), Path::new(&s("dir")), name, true).fit;
                let e = seen
                    .entry(format!("{} {}", s("kind"), ["untracked", "tracked"][n]))
                    .or_default();
                e[0] += 1;
                e[1] += u32::from(fit == Fit::Fits);
                e[2] += u32::from(fit == Fit::Foreign);
            }
        }
        let mut seen: Vec<_> = seen.into_iter().collect();
        seen.sort();
        for (k, [n, fits, foreign]) in seen {
            let pc = |x: u32| 100.0 * x as f64 / n as f64;
            eprintln!(
                "{k:16} {n:5}  fits {:.1}%  foreign {:.1}%",
                pc(fits),
                pc(foreign)
            );
        }
        eprintln!(
            "{:?} each with the catalogue",
            t.elapsed() / (2 * rows.len()) as u32
        );
        assert!(off * 500 <= rows.len(), "{off} of {} differ", rows.len());
    }
}
