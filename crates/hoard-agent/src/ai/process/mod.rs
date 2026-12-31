//! Is this running process a game? The second of Hoard's local models.
//!
//! It answers where the agent asks that question about a live process (the heavy
//! process that would trigger a scan, the processes a save write is attributed to,
//! the list the user picks a game's process from). What it is sure about it decides;
//! in its band of doubt, or when the AI channel switches it off, the name lists in
//! `correlation` decide as before. Where the agent acts on its own, one answer is not
//! enough: the process is [`watch`]ed until it has earned "game".

pub mod features;
pub mod model;
pub mod watch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use self::features::{host_os_kind, scan_exe_dir, ExeDirContext, ProcessInput, OS_WINDOWS};
pub use self::model::{ProcDecision, ProcModel, Verdict};

pub const SCHEMA_VERSION: u32 = features::PROC_SCHEMA_VERSION;

pub(crate) const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../../data/hoard_proc.bin");

static ENABLED: AtomicBool = AtomicBool::new(true);
static ACTIVE: OnceLock<RwLock<Arc<ProcModel>>> = OnceLock::new();

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

fn embedded_model() -> ProcModel {
    ProcModel::from_bytes(EMBEDDED_MODEL_BYTES).expect("embedded hoard_proc.bin must parse cleanly")
}

pub fn active_model() -> Arc<ProcModel> {
    let lock = ACTIVE.get_or_init(|| RwLock::new(Arc::new(embedded_model())));
    lock.read()
        .map(|g| Arc::clone(&g))
        .unwrap_or_else(|e| Arc::clone(&e.into_inner()))
}

pub fn reload_from_bytes(bytes: &[u8]) -> Result<u32, String> {
    let model = ProcModel::from_bytes(bytes)?;
    let build = model.build_id;
    let lock = ACTIVE.get_or_init(|| RwLock::new(Arc::new(embedded_model())));
    if let Ok(mut guard) = lock.write() {
        *guard = Arc::new(model);
    }
    Ok(build)
}

pub fn active_build_id() -> u32 {
    active_model().build_id
}

/// What the poll knows about a live process when it asks.
pub struct LiveProcess<'a> {
    pub name: &'a str,
    pub exe: &'a Path,
    pub parent_name: Option<&'a str>,
    /// sysinfo's figure: 100.0 is one busy core.
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub age_after_boot_secs: Option<u64>,
}

/// What a folder next to an executable says does not change while the game runs,
/// and reading it on every tick of the poll would be the cost of the whole model.
#[derive(Clone)]
struct ExeFacts {
    dir: Option<ExeDirContext>,
    size: f64,
}

static EXE_FACTS: OnceLock<Mutex<HashMap<PathBuf, ExeFacts>>> = OnceLock::new();
const EXE_FACTS_CAP: usize = 512;

fn exe_facts(exe: &Path) -> ExeFacts {
    let cache = EXE_FACTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(exe).cloned()) {
        return hit;
    }
    let facts = ExeFacts {
        dir: scan_exe_dir(exe),
        size: std::fs::metadata(exe)
            .map(|m| m.len() as f64)
            .unwrap_or(f64::NAN),
    };
    if let Ok(mut c) = cache.lock() {
        if c.len() >= EXE_FACTS_CAP {
            c.clear();
        }
        c.insert(exe.to_path_buf(), facts.clone());
    }
    facts
}

fn input_for(p: &LiveProcess<'_>) -> ProcessInput {
    let os_kind = host_os_kind();
    let exe_str = p.exe.to_string_lossy().to_string();
    let low = exe_str.replace('\\', "/").to_lowercase();
    let facts = exe_facts(p.exe);
    // The catalogue is ~50 MB: a poll must not be the one to load it, so the flag
    // is unknown until something else has.
    let in_catalog = if hoard_manifest::ludusavi::is_loaded() {
        if hoard_manifest::ludusavi::find_by_exe(&exe_str).is_some() {
            1.0
        } else {
            0.0
        }
    } else {
        f64::NAN
    };
    ProcessInput {
        proc_name: p.name.to_string(),
        exe_path: Some(exe_str),
        parent_name: p.parent_name.map(str::to_string),
        os_kind,
        cpu_pct: p.cpu_pct as f64,
        mem_mb: p.mem_bytes as f64 / (1024.0 * 1024.0),
        age_after_boot_secs: p.age_after_boot_secs.map(|s| s as f64).unwrap_or(f64::NAN),
        is_wine_or_proton: os_kind != OS_WINDOWS && low.ends_with(".exe"),
        is_thread: false,
        exe_size_bytes: facts.size,
        in_ludusavi_launch: in_catalog,
        in_emulator_list: if crate::emulators::by_process(p.name).is_some() {
            1.0
        } else {
            0.0
        },
        in_steam_index: if low.contains("steamapps/common") {
            1.0
        } else {
            0.0
        },
        dir_ctx: facts.dir,
    }
}

/// The model's word on a live process, or `None` when the channel has it off.
pub fn decide(p: &LiveProcess<'_>) -> Option<ProcDecision> {
    if !is_enabled() {
        return None;
    }
    Some(active_model().classify(&input_for(p)))
}

/// [`decide`] on a process sysinfo listed. Memory is read for this one process: the
/// engine's poll leaves it out on purpose (re-reading it for every process each
/// tick was most of its idle CPU), and the model never saw a game at zero bytes.
pub fn decide_sysinfo(
    sys: &sysinfo::System,
    pid: sysinfo::Pid,
    proc: &sysinfo::Process,
    name: &str,
    exe: &Path,
) -> Option<ProcDecision> {
    if !is_enabled() {
        return None;
    }
    let parent = proc
        .parent()
        .and_then(|pp| sys.process(pp))
        .map(|pp| pp.name().to_string_lossy().into_owned());
    let started = proc.start_time();
    let boot = sysinfo::System::boot_time();
    let live = LiveProcess {
        name,
        exe,
        parent_name: parent.as_deref(),
        cpu_pct: proc.cpu_usage(),
        mem_bytes: resident_bytes(pid.as_u32()).unwrap_or_else(|| proc.memory()),
        age_after_boot_secs: (started > 0 && boot > 0).then(|| started.saturating_sub(boot)),
    };
    let decision = decide(&live);
    if let Some(d) = decision.as_ref().filter(|_| super::report::sharing()) {
        super::report::process(
            &super::report::Process {
                name,
                exe,
                parent: parent.as_deref(),
                cpu_pct: live.cpu_pct,
                mem_bytes: live.mem_bytes,
                age_secs: proc.run_time(),
                lists: crate::correlation::is_game_like(name, Some(exe)),
            },
            d,
            active_build_id(),
        );
    }
    decision
}

/// The program somebody picked for a game, seen open: their word next to the model's.
/// The pick already says which game it is, so nothing else puts that process to the
/// model, and its mistakes there would never be known.
pub fn compare_with_pick(
    sys: &sysinfo::System,
    pid: sysinfo::Pid,
    proc: &sysinfo::Process,
    name: &str,
    exe: &Path,
    slug: &str,
) {
    if !super::report::wants_pick(exe, slug) {
        return;
    }
    if let Some(d) = decide_sysinfo(sys, pid, proc, name, exe) {
        super::report::picked(name, exe, slug, &d, active_build_id());
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn resident_bytes(pid: u32) -> Option<u64> {
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    // SAFETY: sysconf only reads a constant of the running system.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    (page > 0).then(|| pages * page as u64)
}

#[cfg(target_os = "macos")]
fn resident_bytes(pid: u32) -> Option<u64> {
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: `info` is a zeroed `proc_taskinfo` and `size` is its exact size.
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTASKINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    (got == size).then_some(info.pti_resident_size)
}

#[cfg(windows)]
fn resident_bytes(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked before use and closed on every path; the
    // counters struct is zeroed and its size passed in `cb`.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = K32GetProcessMemoryInfo(handle, &mut counters, cb);
        CloseHandle(handle);
        (ok != 0).then_some(counters.WorkingSetSize as u64)
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    windows
)))]
fn resident_bytes(_pid: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::features::*;
    use super::*;

    #[derive(serde::Deserialize)]
    struct DirCtx {
        has_unity: bool,
        has_unreal: bool,
        has_game_sdk: bool,
        has_game_archives: bool,
        has_electron_browser: bool,
        has_dev_toolchain: bool,
        dll_so_count: u32,
        exe_sibling_count: u32,
        has_save_subdir: bool,
    }

    #[derive(serde::Deserialize)]
    struct Case {
        proc_name: String,
        exe_path: Option<String>,
        parent_name: Option<String>,
        os_kind: u8,
        cpu_pct: f64,
        mem_mb: f64,
        age_after_boot_secs: Option<f64>,
        is_wine_or_proton: bool,
        is_thread: bool,
        exe_size_bytes: Option<f64>,
        in_ludusavi_launch: Option<f64>,
        in_emulator_list: f64,
        in_steam_index: f64,
        dir_ctx: Option<DirCtx>,
        expected_p_text: f64,
        expected_p_game: f64,
        expected_decision: String,
        expected_guard: Option<String>,
    }

    /// Same inputs, same numbers as the Python reference that trained the model.
    #[test]
    fn matches_the_python_reference_on_its_fixtures() {
        let raw = include_str!("../../../tests/fixtures/proc_parity_fixtures.json");
        let cases: Vec<Case> = serde_json::from_str(raw).expect("fixtures parse");
        assert!(cases.len() >= 100);
        let model = embedded_model();
        let mut worst = 0.0f64;
        for c in cases {
            let inp = ProcessInput {
                proc_name: c.proc_name.clone(),
                exe_path: c.exe_path,
                parent_name: c.parent_name,
                os_kind: c.os_kind,
                cpu_pct: c.cpu_pct,
                mem_mb: c.mem_mb,
                age_after_boot_secs: c.age_after_boot_secs.unwrap_or(f64::NAN),
                is_wine_or_proton: c.is_wine_or_proton,
                is_thread: c.is_thread,
                exe_size_bytes: c.exe_size_bytes.unwrap_or(f64::NAN),
                in_ludusavi_launch: c.in_ludusavi_launch.unwrap_or(f64::NAN),
                in_emulator_list: c.in_emulator_list,
                in_steam_index: c.in_steam_index,
                dir_ctx: c.dir_ctx.map(|d| ExeDirContext {
                    has_unity: d.has_unity,
                    has_unreal: d.has_unreal,
                    has_game_sdk: d.has_game_sdk,
                    has_game_archives: d.has_game_archives,
                    has_electron_browser: d.has_electron_browser,
                    has_dev_toolchain: d.has_dev_toolchain,
                    dll_so_count: d.dll_so_count,
                    exe_sibling_count: d.exe_sibling_count,
                    has_save_subdir: d.has_save_subdir,
                }),
            };
            let d = model.classify(&inp);
            worst = worst
                .max((d.p_text - c.expected_p_text).abs())
                .max((d.p_game - c.expected_p_game).abs());
            assert_eq!(d.verdict.as_str(), c.expected_decision, "{}", c.proc_name);
            assert_eq!(
                d.guard.map(str::to_string),
                c.expected_guard,
                "{}",
                c.proc_name
            );
        }
        assert!(worst < 1e-4, "worst difference {worst}");
    }

    #[test]
    fn a_bad_model_is_refused_and_the_switch_turns_it_off() {
        let _switches = crate::ai::channel::switches_lock();
        assert!(reload_from_bytes(b"HPRC nonsense").is_err());
        assert_eq!(active_build_id(), embedded_model().build_id);
        set_enabled(false);
        let p = LiveProcess {
            name: "game.exe",
            exe: Path::new("/nowhere/game.exe"),
            parent_name: None,
            cpu_pct: 90.0,
            mem_bytes: 1 << 30,
            age_after_boot_secs: Some(5000),
        };
        assert!(decide(&p).is_none());
        set_enabled(true);
        assert!(decide(&p).is_some());
    }

    /// Read-only: what the model and the name lists say about the processes running
    /// now. `cargo test -p hoard-agent --lib -- --ignored live_processes --nocapture`
    #[test]
    #[ignore = "reads this machine's real processes"]
    fn live_processes() {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let kind = ProcessRefreshKind::new()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cpu();
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let started = std::time::Instant::now();
        let mut seen = 0;
        for (pid, proc) in sys.processes() {
            if proc.thread_kind().is_some() {
                continue;
            }
            let image = crate::process_image::Image::of(*pid, proc);
            let Some(exe) = image.exe() else { continue };
            let Some(d) = decide_sysinfo(&sys, *pid, proc, image.name(), exe) else {
                continue;
            };
            seen += 1;
            let lists = crate::correlation::is_game_like(image.name(), Some(exe));
            if d.verdict == Verdict::Game || lists {
                eprintln!(
                    "{:9} lists={lists:5} p={:.3} guard={:?} {}",
                    d.verdict.as_str(),
                    d.p_game,
                    d.guard,
                    exe.display()
                );
            }
        }
        eprintln!("{seen} processes in {} ms", started.elapsed().as_millis());
    }

    /// The model's word on executables on this disk, read where they live, as a
    /// program a build starts and ends before a poll would see it. One line per
    /// `path|parent` in `HOARD_PROC_PROBE`, separated by `;`.
    #[test]
    #[ignore = "reads executables named in HOARD_PROC_PROBE"]
    fn probe_paths() {
        let Ok(list) = std::env::var("HOARD_PROC_PROBE") else {
            return;
        };
        for item in list.split(';').filter(|s| !s.is_empty()) {
            let (path, parent) = item.split_once('|').unwrap_or((item, ""));
            let exe = Path::new(path);
            let name = exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            for (cpu, mem_mb) in [(12.0, 25u64), (60.0, 400)] {
                let d = decide(&LiveProcess {
                    name: &name,
                    exe,
                    parent_name: (!parent.is_empty()).then_some(parent),
                    cpu_pct: cpu,
                    mem_bytes: mem_mb << 20,
                    age_after_boot_secs: Some(9000),
                })
                .expect("the model is on");
                eprintln!(
                    "{:9} p={:.3} cpu={cpu} mem={mem_mb}MB parent={parent} {path}",
                    d.verdict.as_str(),
                    d.p_game
                );
            }
        }
    }
}
