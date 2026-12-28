//! What the local models decided, sent to Hoard so a person can say if it was right.
//!
//! One row per decision: the folder, process or file, what the model said and how
//! sure it was, what Hoard would have said without it, and a listing of the folder,
//! because a path alone does not tell a save folder from a cache. Names, sizes and
//! dates; never what a file holds.
//!
//! It goes with the diagnostics switch, once this machine has shown what that covers
//! (`prefs.ai_notice_seen`), and only to Hoard One: a self-hosted server never gets it. The OS user's name, Steam
//! ids and e-mail addresses are masked before a row leaves this module, and a folder
//! the user excluded is never listed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::process::ProcDecision;
use crate::ai_triage::explore::{ExploreOutcome, SeenFolder};

/// The process poll asks every few seconds, and the answer lives in a file.
const CONSENT_TTL: Duration = Duration::from_secs(15);
const LOCAL_TTL: Duration = Duration::from_secs(5 * 60);
/// A decision already sent is sent again after this, in case the disk changed.
const FORGET_AFTER_SECS: u64 = 60 * 24 * 60 * 60;
/// A save is uploaded many times a day and each upload says much the same.
const FILE_AGAIN_SECS: u64 = 6 * 60 * 60;
const SAVE_SEEN_EVERY: Duration = Duration::from_secs(60);
const SEEN_FILENAME: &str = "ai-report-seen.json";
const MAX_SEEN: usize = 20_000;
const MAX_ROWS_PER_HOUR: usize = 600;
/// Folders in one walk; the rest go out with the next one.
const MAX_FOLDERS_PER_WALK: usize = 120;
/// Below this the model never hesitated: the path goes, the listing does not.
const LISTING_FLOOR: f32 = 0.15;
const TREE_ENTRIES: usize = 150;
const TREE_DEPTH: usize = 4;
const QUEUE: usize = 256;

// ---- consent

static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// The person has just answered: the next decision asks the file again.
pub(crate) fn answer_changed() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether decisions are being collected: the person shares them, the session is a
/// Hoard One one and that server takes them.
pub fn sharing() -> bool {
    if cfg!(test) || !crate::logship::ships_ai() {
        return false;
    }
    if crate::credentials::lent_cloud().is_none() {
        return false;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, yes)) = *last {
        if at.elapsed() < CONSENT_TTL {
            return yes;
        }
    }
    let yes = crate::prefs::shares_ai_decisions();
    *last = Some((Instant::now(), yes));
    yes
}

// ---- the reporter thread

type Job = Box<dyn FnOnce(&mut Reporter) + Send + 'static>;

/// Listing a folder is disk work, and the callers are a process poll and the
/// compression worker. They leave the job here and go on; a full queue drops it.
fn queue(job: Job) {
    static TX: OnceLock<SyncSender<Job>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = sync_channel::<Job>(QUEUE);
        let _ = std::thread::Builder::new()
            .name("hoard-ai-report".into())
            .spawn(move || {
                let mut reporter = Reporter::new();
                while let Ok(job) = rx.recv() {
                    // One bad folder must not silence the reporter until a restart.
                    let _ = catch_unwind(AssertUnwindSafe(|| job(&mut reporter)));
                    reporter.save_seen(false);
                }
            });
        tx
    });
    let _ = tx.try_send(job);
}

struct Reporter {
    seen: HashMap<String, u64>,
    dirty: bool,
    saved_at: Instant,
    window: (Instant, usize),
    local: Option<(Instant, Local)>,
}

/// What this machine tracks and what the user keeps Hoard out of.
#[derive(Default, Clone)]
struct Local {
    saves: HashMap<String, (String, PathBuf)>,
    excluded: Vec<PathBuf>,
}

impl Reporter {
    fn new() -> Self {
        let seen = seen_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            seen,
            dirty: false,
            saved_at: Instant::now(),
            window: (Instant::now(), 0),
            local: None,
        }
    }

    fn local(&mut self) -> Local {
        if let Some((at, l)) = &self.local {
            if at.elapsed() < LOCAL_TTL {
                return l.clone();
            }
        }
        let l = crate::state::CliState::load_default()
            .map(|(s, _)| Local {
                saves: s
                    .saves
                    .iter()
                    .map(|(id, v)| (id.clone(), (v.game_slug.clone(), v.local_path.clone())))
                    .collect(),
                excluded: s.excluded_paths.clone(),
            })
            .unwrap_or_default();
        self.local = Some((Instant::now(), l.clone()));
        l
    }

    /// Whether `key` still has to be sent, `again` seconds after the last time.
    fn is_new(&self, key: &str, again: u64) -> bool {
        self.seen
            .get(&digest(key))
            .is_none_or(|at| now_secs().saturating_sub(*at) >= again)
    }

    /// Sends one row and remembers it. A row that did not get into the queue is not
    /// remembered, so the next decision like it tries again.
    fn send(&mut self, key: &str, message: &str, row: Value) -> bool {
        if self.window.0.elapsed() >= Duration::from_secs(3600) {
            self.window = (Instant::now(), 0);
        }
        if self.window.1 >= MAX_ROWS_PER_HOUR {
            return false;
        }
        if !crate::logship::submit_ai(message, clean(row, &user_names())) {
            return false;
        }
        self.window.1 += 1;
        self.seen.insert(digest(key), now_secs());
        self.dirty = true;
        true
    }

    fn save_seen(&mut self, now: bool) {
        if !self.dirty || (!now && self.saved_at.elapsed() < SAVE_SEEN_EVERY) {
            return;
        }
        let oldest = now_secs().saturating_sub(FORGET_AFTER_SECS);
        self.seen.retain(|_, at| *at >= oldest);
        if self.seen.len() > MAX_SEEN {
            self.seen.clear();
        }
        if let (Some(p), Ok(bytes)) = (seen_path(), serde_json::to_vec(&self.seen)) {
            let _ = crate::atomic_write::write_atomic(&p, &bytes);
        }
        self.dirty = false;
        self.saved_at = Instant::now();
    }
}

fn seen_path() -> Option<PathBuf> {
    crate::config::CliConfig::cache_dir()
        .ok()
        .map(|d| d.join(SEEN_FILENAME))
}

/// The file on disk holds digests: a list of every program somebody opened is not
/// something to leave lying in a cache folder.
fn digest(key: &str) -> String {
    hex::encode(&Sha256::digest(key.as_bytes())[..10])
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn permille(p: f32) -> i32 {
    if p.is_finite() {
        (p * 1000.0).round() as i32
    } else {
        -1
    }
}

// ---- Ariadne: folders, and who writes them

/// Every folder one walk looked at. `hoard` is what the heuristic detector found on
/// its own, by game, before the model had a say.
pub(crate) fn walk(
    outcome: std::sync::Arc<ExploreOutcome>,
    hoard: Vec<(String, PathBuf)>,
    tracked: Vec<PathBuf>,
    build: u32,
    mode: &'static str,
) {
    if !sharing() {
        return;
    }
    queue(Box::new(move |r| {
        let excluded = r.local().excluded;
        let real = |p: &PathBuf| folder_judged(p);
        let hoard: Vec<(String, PathBuf)> =
            hoard.iter().map(|(s, p)| (s.clone(), real(p))).collect();
        let tracked = Tracked::new(&tracked);
        let mut left = MAX_FOLDERS_PER_WALK;

        for f in &outcome.seen {
            if left == 0 {
                break;
            }
            let theirs = hoard.iter().find(|(_, p)| *p == f.real);
            let facts = Folder {
                decision: f.decision,
                said_by_hoard: theirs.map(|(s, _)| s.as_str()),
                tracked: tracked.covers(&f.real, f.decision),
            };
            left -= usize::from(folder(r, &outcome, f, &facts, build, mode, &excluded));
        }
        // What Hoard found and the walk never reached: a miss nobody would see
        // otherwise.
        for (slug, path) in &hoard {
            if left == 0 {
                break;
            }
            if outcome.seen.iter().any(|f| f.real == *path) {
                continue;
            }
            let unseen = SeenFolder {
                real: path.clone(),
                decision: "UNSEEN",
                outcome: "",
                p: f32::NAN,
                guard: None,
            };
            let facts = Folder {
                decision: "UNSEEN",
                said_by_hoard: Some(slug),
                tracked: tracked.covers(path, "UNSEEN"),
            };
            left -= usize::from(folder(r, &outcome, &unseen, &facts, build, mode, &excluded));
        }
        r.save_seen(true);
    }));
}

/// The folder the model judges for a save at `path`, links resolved. For a game kept
/// as its files, the shared folder they are in.
fn folder_judged(path: &Path) -> PathBuf {
    let dir = crate::filegroup::folder_of(path);
    dir.canonicalize().unwrap_or(dir)
}

/// The folders this machine tracks, whole or game by game.
struct Tracked {
    folders: HashSet<PathBuf>,
    /// The folders over a console's, where the games of a shared folder are often
    /// one level below the one the model named.
    over_games: HashSet<PathBuf>,
}

impl Tracked {
    fn new(paths: &[PathBuf]) -> Self {
        let over = |p: &PathBuf| Some(folder_judged(p).parent()?.to_path_buf());
        Self {
            folders: paths.iter().map(|p| folder_judged(p)).collect(),
            over_games: paths
                .iter()
                .filter(|p| crate::filegroup::FileGroup::of(p).is_some())
                .filter_map(over)
                .collect(),
        }
    }

    fn covers(&self, folder: &Path, decision: &str) -> bool {
        self.folders.contains(folder) || decision != "REJECT" && self.over_games.contains(folder)
    }
}

struct Folder<'a> {
    decision: &'static str,
    said_by_hoard: Option<&'a str>,
    tracked: bool,
}

impl Folder<'_> {
    fn wants_listing(&self, p: f32) -> bool {
        self.decision != "REJECT"
            || self.said_by_hoard.is_some()
            || self.tracked
            || p >= LISTING_FLOOR
    }
}

fn folder(
    r: &mut Reporter,
    outcome: &ExploreOutcome,
    f: &SeenFolder,
    facts: &Folder<'_>,
    build: u32,
    mode: &'static str,
    excluded: &[PathBuf],
) -> bool {
    if is_inside(&f.real, excluded) {
        return false;
    }
    let path = f.real.to_string_lossy();
    let key = format!(
        "dir|{build}|{path}|{}|{}|{}|{}",
        facts.decision,
        f.outcome,
        facts.said_by_hoard.unwrap_or(""),
        facts.tracked
    );
    if !r.is_new(&key, FORGET_AFTER_SECS) {
        return false;
    }
    let mut row = json!({
        "ai": "ariadne",
        "what": "folder",
        "build": build,
        "mode": mode,
        "path": path,
        "decision": facts.decision,
        "walk": f.outcome,
        "p": permille(f.p),
        "guard": f.guard,
        "hoard": facts.said_by_hoard,
        "tracked": facts.tracked,
    });
    if let Some(found) = outcome
        .findings
        .iter()
        .find(|x| x.path == f.real || x.path.canonicalize().is_ok_and(|p| p == f.real))
    {
        merge(
            &mut row,
            json!({
                "game": found.slug,
                "exact": found.is_catalog_exact,
                "from_catalog": found.from_catalog,
                "peek": found.peek_tag,
                "discard": found.discard_reason,
                "files": found.files,
                "bytes": found.total_bytes,
            }),
        );
    }
    if facts.wants_listing(f.p) {
        merge(&mut row, listing(&f.real, excluded));
    }
    r.send(&key, "ai: a folder", row)
}

/// Whether this program is the one that writes this folder.
pub(crate) fn writer(
    exe: &Path,
    dir: &Path,
    save_name: &str,
    fit: String,
    p: Option<f32>,
    build: u32,
) {
    if !sharing() || !first_look(&format!("{}|{}", exe.display(), dir.display()), "writer") {
        return;
    }
    let (exe, dir, save_name) = (exe.to_path_buf(), dir.to_path_buf(), save_name.to_string());
    queue(Box::new(move |r| {
        let excluded = r.local().excluded;
        if is_inside(&exe, &excluded) || is_inside(&dir, &excluded) {
            return;
        }
        let key = format!("writer|{build}|{}|{}|{fit}", exe.display(), dir.display());
        if !r.is_new(&key, FORGET_AFTER_SECS) {
            return;
        }
        let mut row = json!({
            "ai": "ariadne",
            "what": "writer",
            "build": build,
            "exe": exe.to_string_lossy(),
            "path": dir.to_string_lossy(),
            "game": save_name,
            "decision": fit,
            "p": p.map_or(-1, permille),
        });
        merge(&mut row, listing(&dir, &excluded));
        r.send(&key, "ai: who writes a folder", row);
    }));
}

// ---- Lynceus: processes

pub(crate) struct Process<'a> {
    pub name: &'a str,
    pub exe: &'a Path,
    pub parent: Option<&'a str>,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub age_secs: u64,
    /// What the name lists say on their own.
    pub lists: bool,
}

pub(crate) fn process(p: &Process<'_>, d: &ProcDecision, build: u32) {
    if !sharing() || !first_look(&p.exe.to_string_lossy(), d.verdict.as_str()) {
        return;
    }
    let verdict = d.verdict.as_str();
    let exe = p.exe.to_path_buf();
    let wants_listing = verdict != "NON_GAME" || p.lists;
    let mut row = json!({
        "ai": "lynceus",
        "what": "process",
        "build": build,
        "name": p.name,
        "exe": exe.to_string_lossy(),
        "parent": p.parent,
        "cpu": p.cpu_pct.round() as i64,
        "mem_mb": p.mem_bytes / (1024 * 1024),
        "age_s": p.age_secs,
        "decision": verdict,
        "p": permille(d.p_game as f32),
        "p_name": permille(d.p_text as f32),
        "guard": d.guard,
        "hoard": p.lists,
    });
    queue(Box::new(move |r| {
        let excluded = r.local().excluded;
        let key = format!("proc|{build}|{}|{verdict}", exe.display());
        if is_inside(&exe, &excluded) || !r.is_new(&key, FORGET_AFTER_SECS) {
            return;
        }
        if let Some(dir) = exe.parent().filter(|_| wants_listing) {
            merge(&mut row, listing(dir, &excluded));
        }
        r.send(&key, "ai: a process", row);
    }));
}

/// The process kept looking like a game long enough to be treated as one.
pub(crate) fn game_running(name: &str, exe: &Path) {
    if !sharing() || !first_look(&exe.to_string_lossy(), "held") {
        return;
    }
    let (name, exe) = (name.to_string(), exe.to_path_buf());
    queue(Box::new(move |r| {
        let build = super::process::active_build_id();
        let key = format!("held|{build}|{}", exe.display());
        if is_inside(&exe, &r.local().excluded) || !r.is_new(&key, FORGET_AFTER_SECS) {
            return;
        }
        let row = json!({
            "ai": "lynceus",
            "what": "game_running",
            "build": build,
            "name": name,
            "exe": exe.to_string_lossy(),
            "decision": "GAME",
        });
        r.send(&key, "ai: a game is running", row);
    }));
}

/// Once per program and run, so the poll does not ask the model again every few seconds.
pub(crate) fn wants_pick(exe: &Path, slug: &str) -> bool {
    sharing() && first_look(&format!("{slug}|{}", exe.display()), "picked")
}

/// The program somebody chose for a game's Play button, with what the model says of it.
pub(crate) fn picked(name: &str, exe: &Path, slug: &str, d: &ProcDecision, build: u32) {
    let verdict = d.verdict.as_str();
    let row = json!({
        "ai": "lynceus",
        "what": "picked",
        "build": build,
        "name": name,
        "exe": exe.to_string_lossy(),
        "game": slug,
        "decision": verdict,
        "p": permille(d.p_game as f32),
        "guard": d.guard,
    });
    let key = format!("picked|{build}|{}|{slug}|{verdict}", exe.display());
    let exe = exe.to_path_buf();
    queue(Box::new(move |r| {
        if !is_inside(&exe, &r.local().excluded) && r.is_new(&key, FORGET_AFTER_SECS) {
            r.send(&key, "ai: a picked program", row);
        }
    }));
}

/// The poll comes back to the same process, and the engine to the same pair, for as
/// long as they live; only the first time is worth a trip to the reporter.
fn first_look(about: &str, what: &'static str) -> bool {
    type Looked = HashSet<(String, &'static str)>;
    static LOOKED: OnceLock<Mutex<Looked>> = OnceLock::new();
    let mut looked = LOOKED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if looked.len() >= 4096 {
        looked.clear();
    }
    looked.insert((about.to_string(), what))
}

// ---- Proteus: files

pub(crate) struct File<'a> {
    pub save_id: &'a str,
    pub rel: &'a str,
    pub size_bytes: u64,
    pub tried: &'a str,
    pub used: &'a str,
    /// What was stored over what there was.
    pub ratio: f32,
    pub magic_tag: u8,
}

pub(crate) fn file(f: &File<'_>) {
    if !sharing() {
        return;
    }
    let build = super::compress::current_model().build_id;
    let (save_id, rel) = (f.save_id.to_string(), f.rel.to_string());
    let key = format!("file|{save_id}|{rel}|{}|{}", f.tried, f.used);
    let mut row = json!({
        "ai": "proteus",
        "what": "file",
        "build": build,
        "save_id": save_id,
        "file": rel,
        "size": f.size_bytes,
        "stored": (f.size_bytes as f64 * f64::from(f.ratio)).round() as u64,
        "tried": f.tried,
        "decision": f.used,
        "magic": f.magic_tag,
        "ms": super::compress::worker::elapsed_ms(),
        "playing": super::compress::is_game_active(),
        "small_machine": super::compress::is_constrained_device(),
    });
    queue(Box::new(move |r| {
        if !r.is_new(&key, FILE_AGAIN_SECS) {
            return;
        }
        if let Some((slug, dir)) = r.local().saves.get(&save_id) {
            merge(
                &mut row,
                json!({ "game": slug, "path": dir.to_string_lossy() }),
            );
        }
        r.send(&key, "ai: a file", row);
    }));
}

// ---- listing a folder

fn is_inside(path: &Path, excluded: &[PathBuf]) -> bool {
    excluded.iter().any(|e| path.starts_with(e))
}

/// `tree`: one `[path, bytes, modified]` per entry, a folder ending in `/` and with
/// no size. `tree_more` counts what did not fit. Links are named, never followed.
fn listing(root: &Path, excluded: &[PathBuf]) -> Value {
    let mut out: Vec<(String, Value)> = Vec::new();
    let mut more = 0usize;
    let mut todo: VecDeque<(PathBuf, usize)> = VecDeque::from([(root.to_path_buf(), 0)]);
    // Level by level, so a folder with ten thousand files does not hide the others.
    while let Some((dir, depth)) = todo.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_inside(&path, excluded) {
                continue;
            }
            if out.len() >= TREE_ENTRIES {
                more += 1;
                if more >= 10_000 {
                    break;
                }
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let mut name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            let size = if meta.is_dir() {
                name.push('/');
                if depth + 1 < TREE_DEPTH {
                    todo.push_back((path, depth + 1));
                }
                None
            } else {
                Some(meta.len())
            };
            out.push((name.clone(), json!([name, size, modified])));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    let tree: Vec<Value> = out.into_iter().map(|(_, v)| v).collect();
    json!({ "tree": tree, "tree_more": more })
}

fn merge(row: &mut Value, extra: Value) {
    if let (Some(row), Value::Object(extra)) = (row.as_object_mut(), extra) {
        row.extend(extra);
    }
}

// ---- masking

/// Names that belong to the system rather than to a person.
const NOT_A_PERSON: &[&str] = &[
    "admin",
    "administrator",
    "deck",
    "game",
    "games",
    "gamer",
    "home",
    "owner",
    "player",
    "public",
    "root",
    "save",
    "saves",
    "steam",
    "steamuser",
    "user",
    "users",
    "usuario",
];

/// How the person is called on this machine. A game may name a save after them, and
/// `logship::redact` only covers the profile folder of a path.
fn user_names() -> Vec<String> {
    let home = directories::BaseDirs::new().and_then(|d| {
        d.home_dir()
            .file_name()
            .map(|n| n.to_string_lossy().trim().to_string())
    });
    let mut names: Vec<String> = [
        home,
        std::env::var("USER").ok(),
        std::env::var("USERNAME").ok(),
    ]
    .into_iter()
    .flatten()
    .map(|n| n.to_lowercase())
    .filter(|n| n.chars().count() >= 3 && !NOT_A_PERSON.contains(&n.as_str()))
    .collect();
    names.sort();
    names.dedup();
    names
}

fn clean(v: Value, names: &[String]) -> Value {
    match v {
        Value::String(s) => Value::String(mask(&s, names)),
        Value::Array(a) => Value::Array(a.into_iter().map(|x| clean(x, names)).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, x)| (k, clean(x, names)))
                .collect::<Map<_, _>>(),
        ),
        other => other,
    }
}

fn mask(text: &str, names: &[String]) -> String {
    let text = crate::logship::redact(text);
    // A name with a dot or a space in it is several words: look for it whole first.
    let mut whole = text.into_owned();
    for n in names
        .iter()
        .filter(|n| !n.chars().all(char::is_alphanumeric))
    {
        whole = replace_ignoring_case(&whole, n, "<user>");
    }
    let mut out = String::with_capacity(whole.len());
    let mut last_part = String::new();
    for part in whole.split_inclusive(['/', '\\']) {
        let steam_account = last_part.eq_ignore_ascii_case("userdata");
        let body = part.trim_end_matches(['/', '\\']);
        if steam_account && !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
            out.push_str("<steamid>");
        } else if looks_like_email(body) {
            out.push_str("<email>");
        } else {
            mask_words(body, names, &mut out);
        }
        out.push_str(&part[body.len()..]);
        last_part = body.to_string();
    }
    out
}

fn mask_words(body: &str, names: &[String], out: &mut String) {
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.len() == 17
            && word.starts_with("7656119")
            && word.bytes().all(|b| b.is_ascii_digit())
        {
            out.push_str("<steamid>");
        } else if !word.is_empty() && names.iter().any(|n| *n == word.to_lowercase()) {
            // Already masked by `redact`, whose token is this very word.
            out.push_str("<user>");
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in body.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, out);
            out.push(c);
        }
    }
    flush(&mut word, out);
}

fn looks_like_email(s: &str) -> bool {
    s.split_once('@').is_some_and(|(who, at)| {
        !who.is_empty() && at.contains('.') && !at.contains(char::is_whitespace)
    })
}

fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    let (hay, needle): (Vec<char>, Vec<char>) = (text.chars().collect(), needle.chars().collect());
    let same = |a: &char, b: &char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < hay.len() {
        let fits = i + needle.len() <= hay.len()
            && hay[i..i + needle.len()]
                .iter()
                .zip(&needle)
                .all(|(a, b)| same(a, b));
        if fits {
            out.push_str(with);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_folder_tracked_game_by_game_is_tracked() {
        let tmp = tempfile::tempdir().unwrap();
        let (flat, shelves) = (tmp.path().join("flat"), tmp.path().join("shelves"));
        std::fs::create_dir_all(&flat).unwrap();
        std::fs::create_dir_all(shelves.join("snes")).unwrap();
        let real = |p: &Path| p.canonicalize().unwrap();
        let t = Tracked::new(&[flat.join("Kirby.*"), shelves.join("snes/Zelda.*")]);
        assert!(t.covers(&real(&flat), "TRACK"));
        assert!(t.covers(&real(&shelves.join("snes")), "UNSEEN"));
        assert!(t.covers(&real(&shelves), "TRACK"));
        // The folder over them is no save folder of its own.
        assert!(!t.covers(&real(tmp.path()), "REJECT"));
        let whole = Tracked::new(std::slice::from_ref(&flat));
        assert!(whole.covers(&real(&flat), "TRACK"));
        assert!(!whole.covers(&real(tmp.path()), "TRACK"));
    }

    #[test]
    fn a_row_never_says_who_the_person_is() {
        let n = names(&["ana", "juan.perez"]);
        let m = |s: &str| mask(s, &n);
        assert_eq!(
            m("/home/ana/.config/StardewValley/Saves/Ana_1234/Ana_1234"),
            "/home/<user>/.config/StardewValley/Saves/<user>_1234/<user>_1234"
        );
        assert_eq!(
            m("C:\\Users\\ana\\Saved Games\\Juan.Perez\\slot1.sav"),
            "C:\\Users\\<user>\\Saved Games\\<user>\\slot1.sav"
        );
        // Part of a longer word is another word.
        assert_eq!(m("Banana/Anagram.sav"), "Banana/Anagram.sav");
        assert_eq!(
            m("/games/Steam/userdata/123456789/1245620/remote"),
            "/games/Steam/userdata/<steamid>/1245620/remote"
        );
        assert_eq!(
            m("EldenRing/76561198000000001/ER0000.sl2"),
            "EldenRing/<steamid>/ER0000.sl2"
        );
        assert_eq!(
            m("profiles/ana@example.com/a.sav"),
            "profiles/<email>/a.sav"
        );
        assert_eq!(m("Level 12 (2026)/día.sav"), "Level 12 (2026)/día.sav");
    }

    #[test]
    fn masking_reaches_every_text_in_the_row() {
        let row = json!({ "path": "Ana/x", "tree": [["Ana.sav", 3, null]], "n": 7 });
        assert_eq!(
            clean(row, &names(&["ana"])),
            json!({ "path": "<user>/x", "tree": [["<user>.sav", 3, null]], "n": 7 })
        );
    }

    #[test]
    fn a_listing_has_names_and_sizes_and_stays_out_of_excluded_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("slots")).unwrap();
        std::fs::create_dir_all(root.join("private")).unwrap();
        std::fs::write(root.join("slots/1.sav"), b"secret").unwrap();
        std::fs::write(root.join("private/diary.txt"), b"x").unwrap();
        let v = listing(root, &[root.join("private")]);
        let names: Vec<&str> = v["tree"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e[0].as_str().unwrap())
            .collect();
        assert_eq!(names, ["slots/", "slots/1.sav"]);
        assert_eq!(v["tree"][1][1], 6);
        assert_eq!(v["tree_more"], 0);
        assert!(!v.to_string().contains("secret"));
    }

    #[test]
    fn a_crowded_folder_is_cut_and_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..(TREE_ENTRIES + 25) {
            std::fs::write(tmp.path().join(format!("{i}.sav")), b"").unwrap();
        }
        let v = listing(tmp.path(), &[]);
        assert_eq!(v["tree"].as_array().unwrap().len(), TREE_ENTRIES);
        assert_eq!(v["tree_more"], 25);
    }

    #[test]
    fn a_folder_the_model_was_sure_about_goes_without_its_listing() {
        let f = |decision, said_by_hoard, tracked| Folder {
            decision,
            said_by_hoard,
            tracked,
        };
        assert!(!f("REJECT", None, false).wants_listing(0.02));
        assert!(f("REJECT", None, false).wants_listing(0.4));
        assert!(f("REJECT", Some("celeste"), false).wants_listing(0.02));
        assert!(f("REJECT", None, true).wants_listing(0.02));
        assert!(f("TRACK", None, false).wants_listing(0.9));
        assert!(f("UNSEEN", Some("celeste"), false).wants_listing(f32::NAN));
    }

    #[test]
    fn a_sent_decision_waits_before_it_is_sent_again() {
        let mut r = Reporter {
            seen: HashMap::new(),
            dirty: false,
            saved_at: Instant::now(),
            window: (Instant::now(), 0),
            local: None,
        };
        assert!(r.is_new("a", 60));
        r.seen.insert(digest("a"), now_secs());
        assert!(!r.is_new("a", 60));
        r.seen.insert(digest("a"), now_secs() - 61);
        assert!(r.is_new("a", 60));
    }
}
