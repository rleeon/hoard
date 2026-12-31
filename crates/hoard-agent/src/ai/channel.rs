//! The signed channel that steers Hoard's local AI models.
//!
//! One small file in the hoard-ai repository, `channel/channel.json`, signed with the
//! release key, says how often to look again, what mode each model runs in and which
//! build of each model this Hoard should hold. Changing any of that is a commit to that
//! file: no Hoard release and no model release. The models are release assets pinned
//! by the sha256 the signed file carries, so they need no signature of their own.
//!
//! Each model is downloaded and proven whole before it goes in, and on its own: one that
//! is broken or missing keeps its last good build and holds back neither the other two
//! nor the switches.
//!
//! A build is a date, `202612302` for the second one of 30 Dec 2026, so the greater is
//! the newer. The built-in model is the floor: the channel can move a machine up from it
//! and back down to it, never below. Undoing a bad build a release carries takes the old
//! weights under a new number.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CHANNEL_URL_ENV: &str = "HOARD_AI_CHANNEL_URL";
pub const RELEASES_URL_ENV: &str = "HOARD_AI_RELEASES_URL";
const DEFAULT_CHANNEL_URL: &str =
    "https://raw.githubusercontent.com/rleeon/hoard-ai/main/channel/channel.json";
const DEFAULT_RELEASES_URL: &str = "https://github.com/rleeon/hoard-ai/releases";

/// Only this format is understood. A breaking change ships as a new file name, so
/// Hoards already out there keep reading the one they know.
const FORMAT: u32 = 1;

/// Bounds on the clock the channel sets: a typo of `0` must not turn every Hoard
/// into a poller, and a missing value must not leave a machine stuck for a month.
const MIN_EVERY_SECS: u64 = 15 * 60;
const MAX_EVERY_SECS: u64 = 7 * 24 * 60 * 60;
const DEFAULT_EVERY_SECS: u64 = 24 * 60 * 60;

const MAX_CHANNEL_BYTES: usize = 64 * 1024;
const MAX_SIG_BYTES: usize = 16 * 1024;
const MAX_MODEL_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SavesMode {
    /// The saves model does not run.
    Off,
    /// It runs next to the heuristic detector and only reports where they disagree.
    Judge,
    /// It decides what automatic mode tracks, and the heuristic only feeds it.
    Detector,
}

impl Default for SavesMode {
    /// What runs until the channel says otherwise. A release only reports, and the
    /// channel's `mode` and `percent` turn the detector on without a new one. A build
    /// for trying it out is compiled with `HOARD_AI_SAVES_MODE=detector`.
    fn default() -> Self {
        match option_env!("HOARD_AI_SAVES_MODE") {
            Some("detector") => SavesMode::Detector,
            _ => SavesMode::Judge,
        }
    }
}

impl SavesMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SavesMode::Off => "off",
            SavesMode::Judge => "judge",
            SavesMode::Detector => "detector",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    pub schema: u32,
    pub build: u32,
    /// Release of `rleeon/hoard-ai` that carries the file.
    pub tag: String,
    pub file: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavesEntry {
    #[serde(default)]
    pub mode: SavesMode,
    /// Share of machines (0-100) that run `detector`; the rest stay in `judge`.
    /// Absent means all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default)]
    pub models: Vec<ModelRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchedEntry {
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub models: Vec<ModelRef>,
}

fn enabled_by_default() -> bool {
    true
}

impl Default for SwitchedEntry {
    fn default() -> Self {
        Self {
            enabled: true,
            models: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Channel {
    pub format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_every_minutes: Option<u64>,
    #[serde(default)]
    pub saves: SavesEntry,
    #[serde(default)]
    pub process: SwitchedEntry,
    #[serde(default)]
    pub compress: SwitchedEntry,
}

impl Channel {
    pub fn every_secs(&self) -> u64 {
        self.check_every_minutes
            .map(|m| m.saturating_mul(60).clamp(MIN_EVERY_SECS, MAX_EVERY_SECS))
            .unwrap_or(DEFAULT_EVERY_SECS)
    }

    /// The model this binary can run for `kind`: the one built for the best feature
    /// schema it knows. A channel can list one per schema, so a newer Hoard with new
    /// features does not leave older ones without a model.
    pub fn model_for(&self, kind: Kind) -> Option<&ModelRef> {
        let list = match kind {
            Kind::Saves => &self.saves.models,
            Kind::Process => &self.process.models,
            Kind::Compress => &self.compress.models,
        };
        kind.schemas()
            .iter()
            .find_map(|s| list.iter().find(|m| m.schema == *s))
    }

    /// The one to hold instead of the built-in model, when there is a newer one.
    fn newer_for(&self, kind: Kind) -> Option<&ModelRef> {
        self.model_for(kind)
            .filter(|m| m.build > kind.built_in_build())
    }
}

fn saves_schemas(built_in: u32) -> Vec<u32> {
    let mut all = crate::ai_triage::SCHEMAS.to_vec();
    all.retain(|s| *s >= built_in);
    all
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Saves,
    Process,
    Compress,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Saves, Kind::Process, Kind::Compress];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Saves => "saves",
            Kind::Process => "process",
            Kind::Compress => "compress",
        }
    }

    /// Feature schemas this binary takes from the channel, best first. Never one below
    /// the built-in model's: that would swap it for one that sees less.
    pub fn schemas(self) -> Vec<u32> {
        match self {
            Kind::Saves => saves_schemas(crate::ai_triage::store::built_in_schema()),
            Kind::Process => vec![super::process::SCHEMA_VERSION],
            Kind::Compress => vec![super::compress::SCHEMA_VERSION],
        }
    }

    /// Parses without installing, so every model of a check can be proven good
    /// before any of them goes live.
    fn validate(self, bytes: &[u8]) -> Result<u32, String> {
        match self {
            Kind::Saves => {
                crate::ai_triage::model::TriageModel::from_bytes(bytes).map(|m| m.build_id)
            }
            Kind::Process => {
                super::process::model::ProcModel::from_bytes(bytes).map(|m| m.build_id)
            }
            Kind::Compress => {
                super::compress::model::CompressModel::from_bytes(bytes).map(|m| m.build_id)
            }
        }
    }

    fn install(self, bytes: &[u8]) -> Result<u32, String> {
        match self {
            Kind::Saves => crate::ai_triage::reload_from_bytes(bytes),
            Kind::Process => super::process::reload_from_bytes(bytes),
            Kind::Compress => super::compress::model::reload_from_bytes(bytes),
        }
    }

    fn built_in(self) -> &'static [u8] {
        match self {
            Kind::Saves => crate::ai_triage::store::EMBEDDED_MODEL_BYTES,
            Kind::Process => super::process::EMBEDDED_MODEL_BYTES,
            Kind::Compress => super::compress::model::EMBEDDED_MODEL_BYTES,
        }
    }

    /// The build this binary carries, at the same place in the header of the three.
    fn built_in_build(self) -> u32 {
        let b = self.built_in();
        u32::from_le_bytes([b[12], b[13], b[14], b[15]])
    }

    pub fn active_build(self) -> u32 {
        match self {
            Kind::Saves => crate::ai_triage::active_build_id(),
            Kind::Process => super::process::active_build_id(),
            Kind::Compress => super::compress::active_build_id(),
        }
    }
}

/// Where the channel keeps its copy and the models it pinned. The compression model
/// keeps the path its own loader already reads at start-up.
struct Store {
    ai: PathBuf,
    compress: PathBuf,
}

impl Store {
    fn here() -> Option<Self> {
        Some(Self {
            ai: ai_dir()?,
            compress: super::compress::model::model_cache_path()?,
        })
    }

    fn model(&self, kind: Kind) -> PathBuf {
        match kind {
            Kind::Compress => self.compress.clone(),
            _ => self.ai.join(format!("{}.bin", kind.name())),
        }
    }

    /// The signed channel that named the model on disk, and its signature.
    fn pin_files(&self, kind: Kind) -> (PathBuf, PathBuf) {
        let file = |end: &str| self.ai.join(format!("{}.channel.json{end}", kind.name()));
        (file(""), file(".minisig"))
    }

    fn pin(&self, kind: Kind, verify: &Verify) -> Option<Channel> {
        let (body, sig) = self.pin_files(kind);
        parse_verified(
            &std::fs::read(body).ok()?,
            &std::fs::read(sig).ok()?,
            verify,
        )
        .ok()
    }

    /// Drops the downloaded model, if there is one.
    fn forget(&self, kind: Kind) -> bool {
        let (pin, sig) = self.pin_files(kind);
        let _ = std::fs::remove_file(pin);
        let _ = std::fs::remove_file(sig);
        std::fs::remove_file(self.model(kind)).is_ok()
    }
}

// ---- live state

static LIVE: RwLock<Option<Channel>> = RwLock::new(None);
static LAST_REPORTED: Mutex<Option<String>> = Mutex::new(None);

/// One check at a time: the daily one and one somebody asked for could otherwise
/// both download a model and race to write the same file.
static CHECKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn ai_dir() -> Option<PathBuf> {
    Some(crate::config::CliConfig::cache_dir().ok()?.join("ai"))
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Meta {
    checked_at: u64,
}

fn meta_path() -> Option<PathBuf> {
    Some(ai_dir()?.join("channel.meta.json"))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_meta() -> Meta {
    meta_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_meta(meta: &Meta) {
    let Some(path) = meta_path() else { return };
    if let Ok(bytes) = serde_json::to_vec(meta) {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
        let _ = crate::atomic_write::write_atomic(&path, &bytes);
    }
}

/// The channel in force: the last one that verified, or the defaults before any did.
pub fn current() -> Channel {
    LIVE.read()
        .ok()
        .and_then(|c| c.clone())
        .unwrap_or_else(|| Channel {
            format: FORMAT,
            ..Channel::default()
        })
}

/// True when the clock the channel set has run out since the last check.
pub fn is_due() -> bool {
    let meta = read_meta();
    now_secs().saturating_sub(meta.checked_at) >= current().every_secs()
}

/// The saves mode on this machine once the rollout share is applied: a machine
/// outside `percent` stays in `judge`.
pub fn effective_saves_mode(ch: &Channel) -> SavesMode {
    mode_for(ch, SavesMode::default())
}

/// `built_in` is what this binary was compiled to do. One built to decide keeps
/// deciding while the channel only asks for `judge`; `off` still turns it off.
fn mode_for(ch: &Channel, built_in: SavesMode) -> SavesMode {
    let mode = ch.saves.mode;
    if mode == SavesMode::Off {
        return mode;
    }
    if built_in == SavesMode::Detector || mode == SavesMode::Judge {
        return built_in;
    }
    match ch.saves.percent {
        Some(p) if p < 100 && rollout_bucket() >= p => SavesMode::Judge,
        _ => mode,
    }
}

/// A stable 0-99 for this machine, from the same fingerprint the device list uses.
fn rollout_bucket() -> u8 {
    static BUCKET: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *BUCKET.get_or_init(|| {
        let fp = crate::logship::device_identity().fingerprint;
        let digest = Sha256::digest(format!("ai-saves-rollout|{fp}").as_bytes());
        (u16::from_le_bytes([digest[0], digest[1]]) % 100) as u8
    })
}

fn apply_switches(ch: &Channel) {
    crate::ai_triage::set_mode(effective_saves_mode(ch));
    super::process::set_enabled(ch.process.enabled);
    super::compress::set_enabled(ch.compress.enabled);
}

fn set_live(ch: Channel) {
    apply_switches(&ch);
    if let Ok(mut live) = LIVE.write() {
        *live = Some(ch);
    }
    report_status();
}

// ---- status and telemetry

#[derive(Debug, Clone, Serialize)]
pub struct ChannelStatus {
    pub every_minutes: u64,
    pub saves_mode: &'static str,
    pub saves_build: u32,
    pub process_enabled: bool,
    pub process_build: u32,
    pub compress_enabled: bool,
    pub compress_build: u32,
    pub checked_at: u64,
}

pub fn status() -> ChannelStatus {
    let ch = current();
    ChannelStatus {
        every_minutes: ch.every_secs() / 60,
        saves_mode: effective_saves_mode(&ch).as_str(),
        saves_build: Kind::Saves.active_build(),
        process_enabled: ch.process.enabled,
        process_build: Kind::Process.active_build(),
        compress_enabled: ch.compress.enabled,
        compress_build: Kind::Compress.active_build(),
        checked_at: read_meta().checked_at,
    }
}

/// One telemetry row per change of state, not per check: with the clock at an hour
/// a row per check would be 24 identical rows a day per machine.
fn report_status() {
    let s = status();
    let key = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        s.every_minutes,
        s.saves_mode,
        s.saves_build,
        s.process_enabled,
        s.process_build,
        s.compress_enabled,
        s.compress_build
    );
    if let Ok(mut last) = LAST_REPORTED.lock() {
        if last.as_deref() == Some(key.as_str()) {
            return;
        }
        *last = Some(key);
    }
    tracing::info!(
        target: hoard_core::wire::TELEMETRY_TARGET,
        verdict = "ai_channel",
        every_min = s.every_minutes,
        saves_mode = s.saves_mode,
        saves_build = s.saves_build,
        process_on = s.process_enabled,
        process_build = s.process_build,
        compress_on = s.compress_enabled,
        compress_build = s.compress_build,
        "ai channel state"
    );
}

// ---- verification

type Verify = dyn Fn(&[u8], &str) -> Result<()> + Sync;

fn parse_verified(body: &[u8], sig: &[u8], verify: &Verify) -> Result<Channel> {
    verify(body, &String::from_utf8_lossy(sig)).context("channel signature")?;
    let ch: Channel = serde_json::from_slice(body).context("channel is not valid JSON")?;
    if ch.format != FORMAT {
        bail!("channel format {} (this Hoard reads {FORMAT})", ch.format);
    }
    for kind in Kind::ALL {
        if let Some(m) = ch.model_for(kind) {
            check_ref(m).with_context(|| format!("{} model entry", kind.name()))?;
        }
    }
    Ok(ch)
}

/// Even from a signed file, a name that could climb out of the release folder or
/// a hash that is not one is refused.
fn check_ref(m: &ModelRef) -> Result<()> {
    let plain = |s: &str| {
        !s.is_empty()
            && !s.contains("..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    if !plain(&m.tag) || !plain(&m.file) {
        bail!("tag or file name is not a plain name");
    }
    if m.sha256.len() != 64 || !m.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("sha256 is not 64 hex digits");
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn file_sha(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha256_hex(&b))
}

// ---- boot

/// Loads the last verified channel and the models it pinned, before the first check
/// of this run. Called once when the service starts.
pub fn boot() {
    match Store::here() {
        Some(store) => boot_from(&store, &crate::install::fetch::verify),
        None => apply_switches(&current()),
    }
}

fn boot_from(store: &Store, verify: &Verify) {
    let body = std::fs::read(store.ai.join("channel.json"));
    let sig = std::fs::read(store.ai.join("channel.json.minisig"));
    let ch = match (body, sig) {
        (Ok(body), Ok(sig)) => match parse_verified(&body, &sig, verify) {
            Ok(ch) => Some(ch),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "ai channel: cached copy refused; using defaults");
                None
            }
        },
        _ => None,
    };
    let Some(ch) = ch else {
        apply_switches(&current());
        report_status();
        return;
    };
    for kind in Kind::ALL {
        if ch.newer_for(kind).is_none() {
            continue;
        }
        let Ok(bytes) = std::fs::read(store.model(kind)) else {
            continue;
        };
        let sha = sha256_hex(&bytes);
        let names_it = |c: &Channel| {
            c.newer_for(kind)
                .is_some_and(|m| m.sha256.eq_ignore_ascii_case(&sha))
        };
        // The channel can name one that never arrived. The last one that did still runs.
        if !names_it(&ch) && !store.pin(kind, verify).is_some_and(|c| names_it(&c)) {
            continue;
        }
        match kind.install(&bytes) {
            Ok(build) => tracing::info!(
                model = kind.name(),
                build,
                "ai channel: cached model loaded"
            ),
            Err(e) => {
                tracing::warn!(model = kind.name(), error = %e, "ai channel: cached model refused")
            }
        }
    }
    set_live(ch);
}

// ---- refresh

#[derive(Debug, Default)]
pub struct Refresh {
    /// Models installed by this check, as `(name, build)`.
    pub installed: Vec<(&'static str, u32)>,
    /// Models the channel names that could not be put in place, as `(name, why)`.
    pub failed: Vec<(&'static str, String)>,
    pub every_minutes: u64,
    pub saves_mode: &'static str,
}

/// What a check somebody asked for found: the models it put in place (each is
/// live as soon as it is listed here, no restart) and how things stand after it.
#[derive(Debug, Clone, Serialize)]
pub struct Checked {
    pub installed: Vec<Installed>,
    pub status: ChannelStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    /// `saves`, `process` or `compress`.
    pub model: &'static str,
    pub build: u32,
}

/// Looks at the channel now instead of waiting for the clock, for whoever asked.
/// A failure keeps the models in use, as the daily check does. One that brought nothing
/// and had something to bring is a failure to whoever asked.
pub async fn check_now() -> Result<Checked> {
    let refresh = refresh().await?;
    if let (true, Some((model, error))) = (refresh.installed.is_empty(), refresh.failed.first()) {
        bail!("{model} model: {error}");
    }
    Ok(Checked {
        installed: refresh
            .installed
            .into_iter()
            .map(|(model, build)| Installed { model, build })
            .collect(),
        status: status(),
    })
}

fn channel_url() -> String {
    std::env::var(CHANNEL_URL_ENV)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_CHANNEL_URL.to_string())
}

fn releases_url() -> String {
    std::env::var(RELEASES_URL_ENV)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(|| DEFAULT_RELEASES_URL.to_string())
}

async fn download_bounded(client: &reqwest::Client, url: &str, max: usize) -> Result<Vec<u8>> {
    if let Some(path) = url.strip_prefix("file://") {
        let bytes = std::fs::read(path).with_context(|| format!("reading {path}"))?;
        if bytes.len() > max {
            bail!("{url} is over the {max} byte cap");
        }
        return Ok(bytes);
    }
    let resp = client.get(url).send().await?.error_for_status()?;
    if resp.content_length().is_some_and(|len| len as usize > max) {
        bail!("{url} is over the {max} byte cap");
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > max {
        bail!("{url} is over the {max} byte cap");
    }
    Ok(bytes.to_vec())
}

/// Fetches the channel and puts in place each model it names that this machine does not
/// hold yet. The check is stamped whatever happens, so a broken channel is retried on
/// the clock and never in a loop.
pub async fn refresh() -> Result<Refresh> {
    let _one = CHECKING.lock().await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let url = channel_url();
    let result = match Store::here() {
        Some(store) => {
            refresh_with(
                &client,
                &url,
                &releases_url(),
                &store,
                &crate::install::fetch::verify,
            )
            .await
        }
        None => Err(anyhow::anyhow!("no cache folder to keep the ai models in")),
    };
    write_meta(&Meta {
        checked_at: now_secs(),
    });
    result
}

async fn refresh_with(
    client: &reqwest::Client,
    url: &str,
    releases: &str,
    store: &Store,
    verify: &Verify,
) -> Result<Refresh> {
    let body = download_bounded(client, url, MAX_CHANNEL_BYTES)
        .await
        .context("downloading the ai channel")?;
    let sig = download_bounded(client, &format!("{url}.minisig"), MAX_SIG_BYTES)
        .await
        .context("downloading the ai channel signature")?;
    let ch = parse_verified(&body, &sig, verify)?;

    std::fs::create_dir_all(&store.ai).ok();
    let mut out = Refresh::default();
    for kind in Kind::ALL {
        let Some(m) = ch.newer_for(kind) else {
            store.forget(kind);
            // Now, and not at the next start: a model is taken back because it is doing
            // harm, and some machines are never restarted.
            if kind.active_build() != kind.built_in_build() {
                if let Ok(build) = kind.install(kind.built_in()) {
                    tracing::info!(
                        model = kind.name(),
                        "ai channel: back to the built-in model"
                    );
                    out.installed.push((kind.name(), build));
                }
            }
            continue;
        };
        match hold(client, releases, store, kind, m, (&body, &sig)).await {
            Ok(Some(build)) => out.installed.push((kind.name(), build)),
            Ok(None) => {}
            Err(e) => {
                let error = format!("{e:#}");
                tracing::warn!(model = kind.name(), %error, "ai channel: model kept as it was");
                out.failed.push((kind.name(), error));
            }
        }
    }

    crate::atomic_write::write_atomic(&store.ai.join("channel.json"), &body)?;
    crate::atomic_write::write_atomic(&store.ai.join("channel.json.minisig"), &sig)?;
    out.every_minutes = ch.every_secs() / 60;
    out.saves_mode = effective_saves_mode(&ch).as_str();
    set_live(ch);
    Ok(out)
}

/// Puts the model `m` in place unless it already is: downloaded, checked against the hash
/// the channel pins and parsed before the one on disk is touched. `signed` is the channel
/// that names it, kept next to it. The build that went in, if one did.
async fn hold(
    client: &reqwest::Client,
    releases: &str,
    store: &Store,
    kind: Kind,
    m: &ModelRef,
    signed: (&[u8], &[u8]),
) -> Result<Option<u32>> {
    let path = store.model(kind);
    let held = file_sha(&path).is_some_and(|s| s.eq_ignore_ascii_case(&m.sha256));
    if held && kind.active_build() == m.build {
        return Ok(None);
    }
    let bytes = if held {
        std::fs::read(&path)?
    } else {
        let model_url = format!("{releases}/download/{}/{}", m.tag, m.file);
        download_bounded(client, &model_url, MAX_MODEL_BYTES)
            .await
            .with_context(|| format!("downloading {}", m.file))?
    };
    let sha = sha256_hex(&bytes);
    if !sha.eq_ignore_ascii_case(&m.sha256) {
        bail!("{}: sha256 {sha} is not the one the channel pins", m.file);
    }
    let build = kind
        .validate(&bytes)
        .map_err(|e| anyhow::anyhow!("{}: {e}", m.file))?;
    if build != m.build {
        bail!("{}: build {build}, the channel says {}", m.file, m.build);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    crate::atomic_write::write_atomic(&path, &bytes)
        .with_context(|| format!("saving {}", path.display()))?;
    let (pin, sig) = store.pin_files(kind);
    crate::atomic_write::write_atomic(&pin, signed.0)?;
    crate::atomic_write::write_atomic(&sig, signed.1)?;
    kind.install(&bytes)
        .map_err(|e| anyhow::anyhow!("{}: {e}", m.file))?;
    Ok(Some(build))
}

/// Held by every test that moves the process-wide switches (saves mode, process and
/// compression on or off), so they do not flip each other mid-test.
#[cfg(test)]
pub(crate) fn switches_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept(_: &[u8], _: &str) -> Result<()> {
        Ok(())
    }

    fn reject(_: &[u8], _: &str) -> Result<()> {
        bail!("bad signature")
    }

    #[test]
    fn the_clock_is_clamped_and_defaults_to_a_day() {
        let mut ch = Channel {
            format: FORMAT,
            ..Channel::default()
        };
        assert_eq!(ch.every_secs(), 24 * 3600);
        ch.check_every_minutes = Some(0);
        assert_eq!(ch.every_secs(), 15 * 60);
        ch.check_every_minutes = Some(60);
        assert_eq!(ch.every_secs(), 3600);
        ch.check_every_minutes = Some(60 * 24 * 365);
        assert_eq!(ch.every_secs(), 7 * 24 * 3600);
    }

    #[test]
    fn a_channel_with_a_bad_signature_or_format_is_refused() {
        let body = br#"{"format":1,"check_every_minutes":60}"#;
        assert!(parse_verified(body, b"sig", &reject).is_err());
        assert!(parse_verified(br#"{"format":2}"#, b"sig", &accept).is_err());
        let ch = parse_verified(body, b"sig", &accept).unwrap();
        assert_eq!(ch.every_secs(), 3600);
        assert_eq!(ch.saves.mode, SavesMode::default());
        assert!(ch.process.enabled && ch.compress.enabled);
    }

    #[test]
    fn model_entries_are_picked_by_schema_and_names_must_be_plain() {
        let sha = "a".repeat(64);
        let body = format!(
            r#"{{"format":1,"saves":{{"mode":"detector","models":[
                {{"schema":1,"build":1,"tag":"v1","file":"old.bin","sha256":"{sha}"}},
                {{"schema":{s},"build":7,"tag":"v2","file":"saves.bin","sha256":"{sha}"}}]}}}}"#,
            s = Kind::Saves.schemas()[0]
        );
        let ch = parse_verified(body.as_bytes(), b"", &accept).unwrap();
        assert_eq!(ch.model_for(Kind::Saves).map(|m| m.build), Some(7));
        assert!(ch.model_for(Kind::Process).is_none());

        let evil = body.replace("saves.bin", "../../evil.bin");
        assert!(parse_verified(evil.as_bytes(), b"", &accept).is_err());
        let short = body.replace(&sha, "abc");
        assert!(parse_verified(short.as_bytes(), b"", &accept).is_err());
    }

    /// The channel serves two generations at once: a Hoard that reads file names takes
    /// the model that needs them, and the plain one only while there is no other.
    #[test]
    fn a_newer_schema_wins_and_the_built_in_model_is_never_downgraded() {
        use crate::ai_triage::features::{FEATURE_SCHEMA_VERSION, NAMES_SCHEMA_VERSION};
        let entry = |schema: u32, build: u32| ModelRef {
            schema,
            build,
            tag: "t".into(),
            file: "f.bin".into(),
            sha256: "a".repeat(64),
        };
        let mut ch = Channel::default();
        ch.saves.models = vec![entry(FEATURE_SCHEMA_VERSION, 4), entry(99, 99)];
        let plain = ch.model_for(Kind::Saves).map(|m| m.build);
        if crate::ai_triage::store::built_in_schema() == FEATURE_SCHEMA_VERSION {
            assert_eq!(plain, Some(4));
        } else {
            assert_eq!(plain, None);
        }
        ch.saves.models.push(entry(NAMES_SCHEMA_VERSION, 5));
        assert_eq!(ch.model_for(Kind::Saves).map(|m| m.build), Some(5));

        assert_eq!(
            saves_schemas(FEATURE_SCHEMA_VERSION),
            [NAMES_SCHEMA_VERSION, FEATURE_SCHEMA_VERSION]
        );
        assert_eq!(saves_schemas(NAMES_SCHEMA_VERSION), [NAMES_SCHEMA_VERSION]);
    }

    #[test]
    fn detector_rolls_out_by_share_and_other_modes_pass_through() {
        let mut ch = Channel {
            format: FORMAT,
            ..Channel::default()
        };
        let released = |ch: &Channel| mode_for(ch, SavesMode::Judge);
        ch.saves.mode = SavesMode::Detector;
        ch.saves.percent = Some(0);
        assert_eq!(released(&ch), SavesMode::Judge);
        ch.saves.percent = Some(100);
        assert_eq!(released(&ch), SavesMode::Detector);
        ch.saves.percent = None;
        assert_eq!(released(&ch), SavesMode::Detector);
        ch.saves.mode = SavesMode::Judge;
        assert_eq!(released(&ch), SavesMode::Judge);
        ch.saves.mode = SavesMode::Off;
        ch.saves.percent = Some(0);
        assert_eq!(released(&ch), SavesMode::Off);
    }

    #[test]
    fn a_trial_build_keeps_deciding_until_the_channel_turns_it_off() {
        let trial = |ch: &Channel| mode_for(ch, SavesMode::Detector);
        let mut ch = Channel::default();
        ch.saves.mode = SavesMode::Judge;
        assert_eq!(trial(&ch), SavesMode::Detector);
        ch.saves.mode = SavesMode::Detector;
        ch.saves.percent = Some(0);
        assert_eq!(trial(&ch), SavesMode::Detector);
        ch.saves.mode = SavesMode::Off;
        assert_eq!(trial(&ch), SavesMode::Off);
    }

    /// A stand-in signature for the end-to-end test: the body's sha256. The real
    /// minisign check is `install::fetch::verify`, tested with the updater.
    fn toy_verify(body: &[u8], sig: &str) -> Result<()> {
        if sig.trim() == sha256_hex(body) {
            Ok(())
        } else {
            bail!("bad signature")
        }
    }

    fn data(name: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("data")
                .join(name),
        )
        .unwrap()
    }

    /// A channel and its releases in a folder, and the cache of one machine.
    struct Desk {
        tmp: tempfile::TempDir,
        store: Store,
        client: reqwest::Client,
        rounds: std::cell::Cell<u32>,
    }

    impl Desk {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store {
                ai: tmp.path().join("cache/ai"),
                compress: tmp.path().join("cache/hoard_compress.bin"),
            };
            Self {
                tmp,
                store,
                client: reqwest::Client::new(),
                rounds: Default::default(),
            }
        }

        /// Releases the built-in model of `kind` under another build.
        fn release(&self, kind: Kind, build: u32) -> ModelRef {
            let bytes = numbered(kind, build);
            let schema = *kind.schemas().last().unwrap();
            let file = format!("{}-s{schema}-b{build}.bin", kind.name());
            let dir = self.tmp.path().join("rel/download/t1");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(&file), &bytes).unwrap();
            ModelRef {
                schema,
                build,
                tag: "t1".into(),
                file,
                sha256: sha256_hex(&bytes),
            }
        }

        async fn check(&self, ch: &Channel, sig: Option<&str>) -> Result<Refresh> {
            self.rounds.set(self.rounds.get() + 1);
            let dir = self.tmp.path().join(self.rounds.get().to_string());
            std::fs::create_dir_all(&dir).unwrap();
            let body = serde_json::to_vec(ch).unwrap();
            let sig = sig.map_or_else(|| sha256_hex(&body), str::to_string);
            std::fs::write(dir.join("channel.json"), &body).unwrap();
            std::fs::write(dir.join("channel.json.minisig"), sig).unwrap();
            refresh_with(
                &self.client,
                &format!("file://{}", dir.join("channel.json").display()),
                &format!("file://{}", self.tmp.path().join("rel").display()),
                &self.store,
                &toy_verify,
            )
            .await
        }

        /// What the next start of the service runs.
        fn restart(&self) {
            back_to_built_in();
            boot_from(&self.store, &toy_verify);
        }
    }

    fn numbered(kind: Kind, build: u32) -> Vec<u8> {
        let mut bytes = data(match kind {
            Kind::Saves => "hoard_triage.bin",
            Kind::Process => "hoard_proc.bin",
            Kind::Compress => "hoard_compress.bin",
        });
        bytes[12..16].copy_from_slice(&build.to_le_bytes());
        bytes
    }

    fn back_to_built_in() {
        for kind in Kind::ALL {
            kind.install(&numbered(kind, kind.built_in_build()))
                .unwrap();
        }
        set_live(Channel {
            format: FORMAT,
            ..Channel::default()
        });
    }

    fn channel_with(saves: &[&ModelRef], process: &[&ModelRef]) -> Channel {
        let mut ch = Channel {
            format: FORMAT,
            check_every_minutes: Some(60),
            ..Channel::default()
        };
        ch.saves.models = saves.iter().map(|m| (*m).clone()).collect();
        ch.process.models = process.iter().map(|m| (*m).clone()).collect();
        ch
    }

    /// The whole check against a channel and a release on disk: refused when the
    /// signature is wrong, each model in place when it is right, and the next start
    /// loads them from the cache.
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn a_signed_channel_puts_its_models_in_place() {
        let _switches = switches_lock();
        back_to_built_in();
        let desk = Desk::new();
        let next = |kind: Kind| desk.release(kind, kind.built_in_build() + 1);
        let (saves, process) = (next(Kind::Saves), next(Kind::Process));
        let ch = channel_with(&[&saves], &[&process]);

        assert!(desk.check(&ch, Some("nope")).await.is_err());
        assert!(!desk.store.ai.exists(), "a refused channel writes nothing");

        let r = desk.check(&ch, None).await.unwrap();
        assert_eq!((r.every_minutes, r.saves_mode), (60, "judge"));
        let names: Vec<&str> = r.installed.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ["saves", "process"]);
        assert!(r.failed.is_empty());
        for (kind, m) in [(Kind::Saves, &saves), (Kind::Process, &process)] {
            assert_eq!(kind.active_build(), m.build, "live without a restart");
            assert_eq!(
                file_sha(&desk.store.model(kind)).as_deref(),
                Some(m.sha256.as_str())
            );
        }
        assert_eq!(current().check_every_minutes, Some(60));
        assert!(desk.check(&ch, None).await.unwrap().installed.is_empty());

        // Withdrawn: the cached copy goes, and the built-in model runs again.
        let mut withdrawn = channel_with(&[&saves], &[]);
        withdrawn.process.enabled = false;
        let own = Kind::Process.built_in_build();
        let r = desk.check(&withdrawn, None).await.unwrap();
        assert_eq!(r.installed, [("process", own)]);
        assert_eq!(Kind::Process.active_build(), own, "without a restart");
        assert!(!desk.store.model(Kind::Process).exists());
        assert!(
            !super::super::process::is_enabled(),
            "the channel's switch applies"
        );
        desk.restart();
        assert_eq!(Kind::Saves.active_build(), saves.build);
        assert_eq!(Kind::Process.active_build(), own);

        // The next start trusts only what still verifies.
        assert_eq!(current().check_every_minutes, Some(60));
        std::fs::write(desk.store.ai.join("channel.json.minisig"), "tampered").unwrap();
        desk.restart();
        assert_eq!(
            current().check_every_minutes,
            None,
            "a tampered cache is not used"
        );
        back_to_built_in();
    }

    /// One broken model used to stop the check: the other two stayed old, and so did the
    /// switch that turns a model off.
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn a_broken_model_holds_back_only_itself() {
        let _switches = switches_lock();
        back_to_built_in();
        let desk = Desk::new();
        let saves = |n: u32| desk.release(Kind::Saves, Kind::Saves.built_in_build() + n);
        let process = |n: u32| desk.release(Kind::Process, Kind::Process.built_in_build() + n);
        let good = saves(1);
        desk.check(&channel_with(&[&good], &[&process(1)]), None)
            .await
            .unwrap();

        let (mut wrong, mut gone, mut lying) = (saves(2), saves(3), saves(4));
        wrong.sha256 = "0".repeat(64);
        gone.file = "never-uploaded.bin".into();
        lying.build += 1;
        for (n, bad) in (2..).zip([wrong, gone, lying]) {
            let mut ch = channel_with(&[&bad], &[&process(n)]);
            ch.compress.enabled = false;
            let r = desk.check(&ch, None).await.unwrap();
            assert_eq!(
                r.installed,
                [("process", Kind::Process.built_in_build() + n)]
            );
            assert_eq!(r.failed.len(), 1);
            assert_eq!(r.failed[0].0, "saves");
            assert!(!super::super::compress::is_enabled(), "the switch applies");
            assert_eq!(Kind::Saves.active_build(), good.build);
            // The last good one, and not the older built-in, also after a restart.
            desk.restart();
            assert_eq!(Kind::Saves.active_build(), good.build);
            assert_eq!(
                Kind::Process.active_build(),
                Kind::Process.built_in_build() + n
            );
        }
        // What let it stay is a signed channel, not the file being there.
        let (_, sig) = desk.store.pin_files(Kind::Saves);
        std::fs::write(sig, "tampered").unwrap();
        desk.restart();
        assert_eq!(Kind::Saves.active_build(), Kind::Saves.built_in_build());
        back_to_built_in();
    }

    /// A release can carry a newer model than the channel. It was swapped for the
    /// channel's older one, because only a different number was asked for.
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn the_channel_never_goes_below_the_built_in_model() {
        let _switches = switches_lock();
        back_to_built_in();
        let desk = Desk::new();
        for kind in [Kind::Saves, Kind::Process] {
            let floor = kind.built_in_build();
            let ch = |m: &ModelRef| match kind {
                Kind::Saves => channel_with(&[m], &[]),
                _ => channel_with(&[], &[m]),
            };
            let [older, same, newer, newest] =
                [floor - 1, floor, floor + 1, floor + 2].map(|b| desk.release(kind, b));
            for m in [&older, &same] {
                assert!(desk.check(&ch(m), None).await.unwrap().installed.is_empty());
                assert_eq!(kind.active_build(), floor);
                assert!(!desk.store.model(kind).exists());
            }
            // Above it the channel is obeyed both ways: a bad build is taken back.
            for m in [&newest, &newer] {
                desk.check(&ch(m), None).await.unwrap();
                assert_eq!(kind.active_build(), m.build);
            }
            desk.check(&ch(&older), None).await.unwrap();
            assert_eq!(kind.active_build(), floor);
            // Downloaded by an older Hoard, and since overtaken by this one's own.
            std::fs::write(desk.store.model(kind), numbered(kind, older.build)).unwrap();
            let body = serde_json::to_vec(&ch(&older)).unwrap();
            std::fs::write(desk.store.ai.join("channel.json"), &body).unwrap();
            let sig = desk.store.ai.join("channel.json.minisig");
            std::fs::write(sig, sha256_hex(&body)).unwrap();
            desk.restart();
            assert_eq!(kind.active_build(), floor);
        }
        back_to_built_in();
    }

    /// What makes a change in the search a new model and not a new Hoard: the model comes
    /// with its rules, live at once and still there after a restart. One written for a
    /// later Hoard works too, with what this one understands of it.
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn a_model_from_the_channel_brings_its_rules() {
        use crate::ai_triage::features::OS_LINUX;
        let _switches = switches_lock();
        back_to_built_in();
        let desk = Desk::new();
        let places = || {
            let model = crate::ai_triage::active_model();
            model.rules.places_on(OS_LINUX).count()
        };
        let own = places();
        let floor = Kind::Saves.built_in_build();
        let rule = r#"{"places":[{"at":"<home>/NewLauncher"},{"at":"<home>/B","novel":1}]}"#;
        for (n, extra) in [(1, None), (2, Some(b"NEW!"))] {
            let mut bytes = numbered(Kind::Saves, floor + n);
            for (name, body) in extra
                .map(|name| (name, &[7u8; 90][..]))
                .into_iter()
                .chain([(b"RULE", rule.as_bytes())])
            {
                bytes.extend(name);
                bytes.extend((body.len() as u32).to_le_bytes());
                bytes.extend(body);
            }
            let mut m = desk.release(Kind::Saves, floor + n);
            m.sha256 = sha256_hex(&bytes);
            std::fs::write(desk.tmp.path().join("rel/download/t1").join(&m.file), bytes).unwrap();
            let r = desk.check(&channel_with(&[&m], &[]), None).await.unwrap();
            assert_eq!(r.installed, [("saves", floor + n)], "{:?}", r.failed);
            assert_eq!(places(), own + 1);
            desk.restart();
            assert_eq!((Kind::Saves.active_build(), places()), (floor + n, own + 1));
        }
        back_to_built_in();
        assert_eq!(places(), own);
    }
}
