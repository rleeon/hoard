//! Proton and umu, downloaded when the user asks for them.
//!
//! GE-Proton goes where Steam looks for Protons of its own
//! (`compatibilitytools.d`), so Steam offers it too once it restarts, and umu
//! runs it for the Windows games Steam does not open. umu is one Python file
//! and goes in Hoard's own folder. Neither comes with Hoard: a Proton is 600 MB
//! to download and over 1 GB unpacked, and only Linux has any use for one.
//!
//! A download is checked against the SHA-256 GitHub keeps for the file and
//! unpacked beside its final place, which it takes in one rename: a cut
//! download or a full disk leaves nothing half there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

/// Left inside what Hoard installed: what Hoard may take away again.
const MARK: &str = ".hoard-installed";
/// umu keeps no version of its own on disk.
const UMU_VERSION: &str = "VERSION";
const RELEASES_TTL: Duration = Duration::from_secs(3600);
/// Room wanted before a download: the archive and what it unpacks to.
const ROOM_FACTOR: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    GeProton,
    Umu,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::GeProton, Kind::Umu];

    pub fn parse(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "ge-proton" | "proton-ge" | "geproton" => Ok(Self::GeProton),
            "umu" | "umu-launcher" => Ok(Self::Umu),
            _ => bail!("{s} is not one Hoard installs: ge-proton or umu"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::GeProton => "ge-proton",
            Self::Umu => "umu",
        }
    }

    fn repo(self) -> &'static str {
        match self {
            Self::GeProton => "GloriousEggroll/proton-ge-custom",
            Self::Umu => "Open-Wine-Components/umu-launcher",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub kind: Kind,
    pub version: String,
    pub bytes: u64,
    pub published: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub kind: Kind,
    pub version: String,
    pub path: String,
    /// Put there by Hoard, so Hoard may remove it.
    pub by_hoard: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Download,
    Unpack,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub kind: Kind,
    /// Empty until GitHub has said which one is the newest.
    pub version: String,
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
}

impl Job {
    pub fn finished(&self) -> bool {
        matches!(self.stage, Stage::Done | Stage::Failed)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    /// Only Linux runs Windows games through Proton.
    pub supported: bool,
    pub installed: Vec<Installed>,
    /// The newest of each, when asked for and GitHub answered.
    pub latest: Vec<Release>,
    pub job: Option<Job>,
    /// umu is a Python program.
    pub python: bool,
    /// Where a GE-Proton goes.
    pub proton_dir: Option<String>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static RELEASES: Mutex<Option<(Instant, Vec<Release>)>> = Mutex::new(None);

fn job_slot() -> std::sync::MutexGuard<'static, Option<Job>> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn supported() -> bool {
    cfg!(target_os = "linux")
}

pub fn python() -> bool {
    super::on_path("python3")
}

// ---- where things are

/// `compatibilitytools.d` of the Steam that is here, by its real folder
/// (`~/.steam/steam` is a link), or where umu looks when there is no Steam.
pub fn proton_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let steam = crate::steam::linux_roots()
        .into_iter()
        .find(|r| r.join("steamapps").is_dir())
        .map(|r| std::fs::canonicalize(&r).unwrap_or(r));
    Some(
        steam
            .unwrap_or_else(|| home.join(".local/share/Steam"))
            .join("compatibilitytools.d"),
    )
}

fn tools_dir() -> Result<PathBuf> {
    Ok(crate::config::CliConfig::state_dir()?.join("tools"))
}

/// umu as Hoard installed it.
pub fn umu_run() -> Option<PathBuf> {
    let p = tools_dir().ok()?.join("umu").join("umu-run");
    p.is_file().then_some(p)
}

/// What to call umu by: the distribution's first, which its package manager
/// keeps current, then Hoard's.
pub fn umu_command() -> Option<String> {
    if super::on_path("umu-run") {
        return Some("umu-run".into());
    }
    umu_run().map(|p| p.to_string_lossy().into_owned())
}

/// The newest GE-Proton here, or the newest Valve Proton from Steam if no
/// GE-Proton is installed, for umu's `PROTONPATH`.
pub fn newest_proton() -> Option<PathBuf> {
    if let Some(ge) = installed()
        .into_iter()
        .filter(|i| i.kind == Kind::GeProton)
        .max_by(|a, b| numbers(&a.version).cmp(&numbers(&b.version)))
        .map(|i| PathBuf::from(i.path))
    {
        return Some(ge);
    }
    let mut best: Option<(u32, PathBuf)> = None;
    for lib in crate::steam::detect_steam_libraries(crate::manifest::Os::Linux) {
        let Ok(dirs) = std::fs::read_dir(lib.join("steamapps").join("common")) else {
            continue;
        };
        for d in dirs.flatten() {
            let path = d.path();
            if !path.join("proton").is_file() {
                continue;
            }
            let label = d.file_name().to_string_lossy().into_owned();
            if let Some(rank) = super::steam::valve_rank(&label) {
                if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                    best = Some((rank, path));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Every GE-Proton in any Steam's `compatibilitytools.d`, whoever put it
/// there, and Hoard's umu.
pub fn installed() -> Vec<Installed> {
    let mut dirs: Vec<PathBuf> = crate::steam::linux_roots()
        .into_iter()
        .map(|r| r.join("compatibilitytools.d"))
        .chain(proton_dir())
        .filter_map(|d| std::fs::canonicalize(d).ok())
        .collect();
    dirs.sort();
    dirs.dedup();
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if name.starts_with("GE-Proton") && path.join("proton").is_file() {
                out.push(Installed {
                    kind: Kind::GeProton,
                    by_hoard: path.join(MARK).is_file(),
                    version: release_of(&name).to_string(),
                    path: path.to_string_lossy().into_owned(),
                });
            }
        }
    }
    if let Some(run) = umu_run() {
        let dir = run.parent().map(Path::to_path_buf).unwrap_or_default();
        out.push(Installed {
            kind: Kind::Umu,
            version: std::fs::read_to_string(dir.join(UMU_VERSION))
                .map(|v| v.trim().to_string())
                .unwrap_or_default(),
            path: run.to_string_lossy().into_owned(),
            by_hoard: true,
        });
    }
    out.sort_by_key(|i| std::cmp::Reverse(numbers(&i.version)));
    out
}

/// The release a GE-Proton folder holds: from 11-0 the archive's folder names
/// the architecture too (`GE-Proton11-16-x86_64`) and the release does not.
fn release_of(folder: &str) -> &str {
    ["-x86_64", "-aarch64"]
        .iter()
        .find_map(|arch| folder.strip_suffix(arch))
        .unwrap_or(folder)
}

/// `GE-Proton11-16` as `[11, 16]`, `1.4.4` as `[1, 4, 4]`.
fn numbers(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

// ---- GitHub

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    published_at: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn client(timeout: Option<Duration>) -> Result<reqwest::Client> {
    let b = reqwest::Client::builder()
        .user_agent(concat!("hoard-agent/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60));
    Ok(match timeout {
        Some(t) => b.timeout(t),
        None => b,
    }
    .build()?)
}

async fn release(kind: Kind, version: Option<&str>) -> Result<Release> {
    let url = match version {
        Some(v) => format!(
            "https://api.github.com/repos/{}/releases/tags/{v}",
            kind.repo()
        ),
        None => format!(
            "https://api.github.com/repos/{}/releases/latest",
            kind.repo()
        ),
    };
    let resp = client(Some(Duration::from_secs(20)))?
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .with_context(|| format!("asking GitHub for {}", kind.id()))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("{} has no release {}", kind.id(), version.unwrap_or("yet"));
    }
    let gh: GhRelease = resp.error_for_status()?.json().await?;
    pick(kind, gh, std::env::consts::ARCH)
}

/// The one file of a release Hoard wants: GE-Proton for this machine's
/// architecture (named without it before 11-0), umu as a zipapp.
fn pick(kind: Kind, gh: GhRelease, arch: &str) -> Result<Release> {
    let tag = gh.tag_name;
    let wanted = match kind {
        Kind::GeProton => vec![format!("{tag}-{arch}.tar.gz"), format!("{tag}.tar.gz")],
        Kind::Umu => vec![format!("umu-launcher-{tag}-zipapp.tar")],
    };
    let asset = wanted
        .iter()
        .find_map(|w| gh.assets.iter().find(|a| a.name == *w))
        .with_context(|| format!("{} {tag} has no file for this machine", kind.id()))?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64)
        .with_context(|| format!("GitHub gives no checksum for {}", asset.name))?
        .to_ascii_lowercase();
    Ok(Release {
        kind,
        version: tag,
        bytes: asset.size,
        published: gh.published_at,
        url: asset.browser_download_url.clone(),
        sha256,
    })
}

/// The newest of each, kept an hour; one GitHub does not answer is left out.
pub async fn latest() -> Vec<Release> {
    {
        let cached = RELEASES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, list)) = cached.as_ref() {
            if at.elapsed() < RELEASES_TTL {
                return list.clone();
            }
        }
    }
    let mut out = Vec::new();
    for kind in Kind::ALL {
        match release(kind, None).await {
            Ok(r) => out.push(r),
            Err(e) => tracing::debug!(kind = kind.id(), "compat tools: {e:#}"),
        }
    }
    if out.len() == Kind::ALL.len() {
        *RELEASES.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), out.clone()));
    }
    out
}

pub async fn status(online: bool) -> Status {
    let latest = if online && supported() {
        latest().await
    } else {
        Vec::new()
    };
    Status {
        supported: supported(),
        installed: installed(),
        latest,
        job: job_slot().clone(),
        python: python(),
        proton_dir: proton_dir().map(|d| d.to_string_lossy().into_owned()),
    }
}

// ---- installing

/// Starts installing in the background; [`status`] follows it. One at a time.
pub fn start(kind: Kind, version: Option<String>) -> Result<()> {
    if !supported() {
        bail!("Proton and umu are for Linux");
    }
    {
        let mut slot = job_slot();
        if slot.as_ref().is_some_and(|j| !j.finished()) {
            bail!("Hoard is already installing one");
        }
        *slot = Some(Job {
            kind,
            version: version.clone().unwrap_or_default(),
            stage: Stage::Download,
            done: 0,
            total: 0,
            error: None,
        });
    }
    tokio::spawn(async move {
        let r = install(kind, version.as_deref(), &|j: &Job| {
            *job_slot() = Some(j.clone())
        })
        .await;
        let mut slot = job_slot();
        if let Some(job) = slot.as_mut() {
            match r {
                Ok(i) => {
                    job.stage = Stage::Done;
                    job.version = i.version;
                    job.done = job.total;
                }
                Err(e) => {
                    job.stage = Stage::Failed;
                    job.error = Some(format!("{e:#}"));
                }
            }
        }
    });
    Ok(())
}

/// Downloads, checks and unpacks one, telling `progress` along the way. The
/// same version already here is left as it is.
pub async fn install(
    kind: Kind,
    version: Option<&str>,
    progress: &(dyn Fn(&Job) + Send + Sync),
) -> Result<Installed> {
    if !supported() {
        bail!("Proton and umu are for Linux");
    }
    if kind == Kind::Umu && !python() {
        bail!("umu is a Python program and python3 is not installed");
    }
    let rel = release(kind, version).await?;
    if let Some(i) = installed()
        .into_iter()
        .find(|i| i.kind == kind && i.version == rel.version)
    {
        return Ok(i);
    }
    let parent = match kind {
        Kind::GeProton => proton_dir().context("no home folder")?,
        Kind::Umu => tools_dir()?,
    };
    std::fs::create_dir_all(&parent).with_context(|| format!("creating {}", parent.display()))?;
    let need = rel.bytes.saturating_mul(ROOM_FACTOR);
    if let Some(free) = free_bytes(&parent) {
        if free < need {
            bail!(
                "{} needs {:.1} GB free in {} and there are {:.1} GB",
                rel.version,
                need as f64 / 1e9,
                parent.display(),
                free as f64 / 1e9
            );
        }
    }
    let mut job = Job {
        kind,
        version: rel.version.clone(),
        stage: Stage::Download,
        done: 0,
        total: rel.bytes,
        error: None,
    };
    progress(&job);
    let part = parent.join(format!(".{}.part", rel.version));
    let staging = parent.join(format!(".{}.unpack", rel.version));
    let result = async {
        download(&rel, &part, &mut job, progress).await?;
        job.stage = Stage::Unpack;
        progress(&job);
        let _ = std::fs::remove_dir_all(&staging);
        unpack(&part, &staging, kind).await?;
        place(kind, &rel.version, &staging, &parent)
    }
    .await;
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

async fn download(
    rel: &Release,
    to: &Path,
    job: &mut Job,
    progress: &(dyn Fn(&Job) + Send + Sync),
) -> Result<()> {
    let resp = client(None)?
        .get(&rel.url)
        .send()
        .await?
        .error_for_status()?;
    let mut file = tokio::fs::File::create(to)
        .await
        .with_context(|| format!("creating {}", to.display()))?;
    let mut hash = Sha256::new();
    let mut stream = resp.bytes_stream();
    let mut told = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("the download was cut")?;
        hash.update(&chunk);
        file.write_all(&chunk).await?;
        job.done += chunk.len() as u64;
        if job.done - told >= 1 << 20 {
            told = job.done;
            progress(job);
        }
    }
    file.flush().await?;
    let got = hex::encode(hash.finalize());
    if got != rel.sha256 {
        bail!(
            "{} arrived damaged (its checksum does not match)",
            rel.version
        );
    }
    Ok(())
}

async fn unpack(file: &Path, into: &Path, kind: Kind) -> Result<()> {
    let reader = tokio::io::BufReader::new(tokio::fs::File::open(file).await?);
    // Without the archive's modes `proton` and `umu-run` land as plain files
    // and nothing can run them.
    match kind {
        Kind::GeProton => {
            let gz = async_compression::tokio::bufread::GzipDecoder::new(reader);
            tokio_tar::ArchiveBuilder::new(gz)
                .set_preserve_permissions(true)
                .build()
                .unpack(into)
                .await?;
        }
        Kind::Umu => {
            tokio_tar::ArchiveBuilder::new(reader)
                .set_preserve_permissions(true)
                .build()
                .unpack(into)
                .await?;
        }
    }
    Ok(())
}

/// Moves what was unpacked to its place: GE-Proton's one folder into
/// `compatibilitytools.d`, umu's over the one before it.
fn place(kind: Kind, version: &str, staging: &Path, parent: &Path) -> Result<Installed> {
    match kind {
        Kind::GeProton => {
            let top = only_dir(staging)?;
            let name = top
                .file_name()
                .context("an unnamed folder")?
                .to_string_lossy()
                .into_owned();
            if !top.join("proton").is_file() {
                bail!("{version} has no proton in it");
            }
            let dest = parent.join(&name);
            if dest.exists() {
                bail!("{} is already there", dest.display());
            }
            std::fs::rename(&top, &dest)?;
            std::fs::write(dest.join(MARK), b"")?;
            Ok(Installed {
                kind,
                version: release_of(&name).to_string(),
                path: dest.to_string_lossy().into_owned(),
                by_hoard: true,
            })
        }
        Kind::Umu => {
            let new = staging.join("umu");
            if !new.join("umu-run").is_file() {
                bail!("umu {version} has no umu-run in it");
            }
            std::fs::write(new.join(UMU_VERSION), version)?;
            let dest = parent.join("umu");
            let old = parent.join(".umu.old");
            let _ = std::fs::remove_dir_all(&old);
            if dest.exists() {
                std::fs::rename(&dest, &old)?;
            }
            std::fs::rename(&new, &dest)?;
            let _ = std::fs::remove_dir_all(&old);
            Ok(Installed {
                kind,
                version: version.to_string(),
                path: dest.join("umu-run").to_string_lossy().into_owned(),
                by_hoard: true,
            })
        }
    }
}

fn only_dir(dir: &Path) -> Result<PathBuf> {
    let mut dirs = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir());
    match (dirs.next(), dirs.next()) {
        (Some(d), None) => Ok(d),
        _ => bail!("the archive is not one folder"),
    }
}

/// Free bytes for an unprivileged user on the disk that holds `dir`.
#[cfg(unix)]
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` is a valid C string and `st` a zeroed `statvfs` that the call
    // only writes into.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // Both are narrower than `u64` on some targets.
    #[allow(clippy::useless_conversion)]
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0)
        .then(|| u64::from(st.f_bavail).saturating_mul(u64::from(st.f_frsize)))
}

#[cfg(not(unix))]
fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

/// Removes one Hoard installed. One put there by hand or by another program
/// stays: it may be in use by something Hoard does not know.
pub fn remove(kind: Kind, version: &str) -> Result<()> {
    let found = installed()
        .into_iter()
        .find(|i| i.kind == kind && (i.version == version || version.is_empty()))
        .with_context(|| format!("{} {version} is not installed", kind.id()))?;
    if !found.by_hoard {
        bail!("{} was not installed by Hoard; it stays", found.version);
    }
    let dir = match kind {
        Kind::GeProton => PathBuf::from(&found.path),
        Kind::Umu => PathBuf::from(&found.path)
            .parent()
            .map(Path::to_path_buf)
            .context("umu has no folder")?,
    };
    std::fs::remove_dir_all(&dir).with_context(|| format!("removing {}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_compression::tokio::write::GzipEncoder;

    fn gh(tag: &str, names: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            published_at: String::new(),
            assets: names
                .iter()
                .map(|n| GhAsset {
                    name: n.to_string(),
                    size: 1,
                    browser_download_url: format!("https://x/{n}"),
                    digest: Some(format!("sha256:{}", "A".repeat(64))),
                })
                .collect(),
        }
    }

    #[test]
    fn picks_this_machines_proton_and_the_zipapp() {
        let r = pick(
            Kind::GeProton,
            gh(
                "GE-Proton11-16",
                &[
                    "GE-Proton11-16-aarch64.tar.gz",
                    "GE-Proton11-16-x86_64.sha512sum",
                    "GE-Proton11-16-x86_64.tar.gz",
                ],
            ),
            "x86_64",
        )
        .unwrap();
        assert_eq!(r.url, "https://x/GE-Proton11-16-x86_64.tar.gz");
        assert_eq!(r.sha256, "a".repeat(64));
        let old = pick(
            Kind::GeProton,
            gh("GE-Proton9-20", &["GE-Proton9-20.tar.gz"]),
            "x86_64",
        );
        assert_eq!(old.unwrap().url, "https://x/GE-Proton9-20.tar.gz");
        let umu = pick(
            Kind::Umu,
            gh(
                "1.4.4",
                &[
                    "umu-launcher-1.4.4-zipapp.tar",
                    "umu-launcher-1.4.4.fc43.x86_64.rpm",
                ],
            ),
            "x86_64",
        );
        assert_eq!(umu.unwrap().version, "1.4.4");
        let mut none = gh("1.4.4", &["umu-launcher-1.4.4-zipapp.tar"]);
        none.assets[0].digest = None;
        assert!(pick(Kind::Umu, none, "x86_64").is_err());
    }

    #[test]
    fn a_folder_with_its_architecture_is_the_release_without() {
        assert_eq!(release_of("GE-Proton11-16-x86_64"), "GE-Proton11-16");
        assert_eq!(release_of("GE-Proton11-16-aarch64"), "GE-Proton11-16");
        assert_eq!(release_of("GE-Proton9-20"), "GE-Proton9-20");
    }

    #[test]
    fn newer_versions_sort_by_their_numbers() {
        assert!(numbers("GE-Proton11-2") < numbers("GE-Proton11-16"));
        assert!(numbers("GE-Proton9-27") < numbers("GE-Proton10-1"));
    }

    #[tokio::test]
    async fn a_gzipped_proton_lands_as_its_one_folder() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("p.tar.gz");
        {
            let out = tokio::fs::File::create(&archive).await.unwrap();
            let mut b = tokio_tar::Builder::new(GzipEncoder::new(out));
            let mut h = tokio_tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "GE-Proton11-16-x86_64/proton", &b"#!x"[..])
                .await
                .unwrap();
            let mut gz = b.into_inner().await.unwrap();
            gz.shutdown().await.unwrap();
        }
        let tools = dir.path().join("compatibilitytools.d");
        std::fs::create_dir_all(&tools).unwrap();
        let staging = tools.join(".x.unpack");
        unpack(&archive, &staging, Kind::GeProton).await.unwrap();
        let got = place(Kind::GeProton, "GE-Proton11-16", &staging, &tools).unwrap();
        let proton = tools.join("GE-Proton11-16-x86_64/proton");
        assert_eq!(
            got.path,
            tools.join("GE-Proton11-16-x86_64").to_string_lossy()
        );
        assert_eq!(got.version, "GE-Proton11-16");
        assert!(proton.is_file());
        assert!(tools.join("GE-Proton11-16-x86_64").join(MARK).is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&proton).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "proton must stay runnable");
        }
        assert!(place(Kind::GeProton, "GE-Proton11-16", &staging, &tools).is_err());
    }
}
