//! `hoard-server upgrade`: pulls the latest release binary from GitHub and
//! swaps it into place.
//!
//! Design notes
//! ------------
//! - This runs entirely outside the Axum/DB world. No config loading, no
//!   database connection, just an HTTP call to GitHub plus a file swap. That
//!   lets the user run `hoard-server upgrade` even when the service is broken.
//! - We do NOT restart the systemd service ourselves. Distro packaging differs
//!   (some users run it under systemd, others bare-metal); printing a one-line
//!   "now run `sudo systemctl restart hoard-server`" is portable.
//! - We do NOT touch the config file or DB. The binary swap is the entirety
//!   of the upgrade; schema migrations happen on next boot via
//!   `db::run_migrations`.

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncReadExt;

const GH_LATEST: &str = "https://api.github.com/repos/rleeon/hoard/releases/latest";
const USER_AGENT: &str = concat!("hoard-server/", env!("CARGO_PKG_VERSION"));

/// minisign public key for Hoard release artifacts. The matching secret
/// key lives only in GitHub Actions secrets and signs every
/// `hoard-*-linux-x86_64.tar.gz` at release time (see ADR 0017). This is
/// public by definition; embedding it pins trust to a key only the
/// release pipeline holds, so a compromise of the GitHub *account* (asset
/// re-upload) can't push a binary that `upgrade` will run as root.
///
/// Key ID `F648761D67BD389E`, generated 2026-06-02. The secret half is in
/// the repo's `MINISIGN_SECRET_KEY` Actions secret. Rotating this means
/// re-keying CI *and* shipping a release that embeds the new public key
/// before old clients can trust signatures made with it.
const MINISIGN_PUBKEY: &str = "RWSeOL1nHXZI9oa+WOdrc6yVasLPeBurvGWnERo4tN9F+YIQn7ipx3eO";

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Best-effort "are we inside a container?" check. Docker writes `/.dockerenv`
/// at the image root; Podman writes `/run/.containerenv`. Either marker is a
/// reliable signal without needing to parse cgroups.
fn in_container() -> bool {
    std::path::Path::new("/.dockerenv").exists()
        || std::path::Path::new("/run/.containerenv").exists()
}

/// Entry point used by `main`. Prints progress to stdout so a user running
/// this interactively can see what's happening; no tracing init is needed.
pub async fn run(target: Option<PathBuf>) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");

    println!("hoard-server upgrade");
    println!("  current version: {current}");

    // 0. Refuse inside a container. Swapping the binary in a running container
    //    is pointless: it's a read-only-ish, ephemeral layer that a
    //    `docker compose up` recreate throws away, and the systemd restart this
    //    command tells you to run doesn't exist there. Docker/Podman deploys
    //    update by rebuilding the image, so bail with that instruction instead
    //    of downloading a binary that will vanish. Escape hatch for odd setups:
    //    `HOARD_UPGRADE_ALLOW_CONTAINER=1`.
    if in_container() && std::env::var_os("HOARD_UPGRADE_ALLOW_CONTAINER").is_none() {
        println!(
            "\nThis server is running in a container, so `hoard-server upgrade` doesn't apply.\n\
             The binary swap wouldn't survive a container recreate. Update the image instead:\n\n\
             \x20 docker compose pull   # or: docker compose build --pull\n\
             \x20 docker compose up -d\n\n\
             (Set HOARD_UPGRADE_ALLOW_CONTAINER=1 to override.)"
        );
        return Ok(());
    }

    // 1. Ask GitHub what the latest release is.
    let api_client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(20))
        .build()?;
    let dl_client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build()?;

    let release: Release = api_client
        .get(GH_LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("fetching latest release from GitHub")?
        .error_for_status()
        .context("GitHub returned a non-2xx status")?
        .json()
        .await
        .context("parsing GitHub release JSON")?;

    let latest = release.tag_name.trim_start_matches('v').to_string();
    println!("  latest version : {latest}");

    if !is_newer(&latest, current) {
        println!("\nAlready up to date.");
        return Ok(());
    }

    // 2. Find the right asset for this host (Linux x86_64 or aarch64).
    let want = preferred_asset_name(&latest)?;
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == want)
        .ok_or_else(|| {
            anyhow!(
                "no asset named `{want}` in release v{latest}. Available: {}",
                release
                    .assets
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;

    println!("  downloading    : {}", asset.browser_download_url);

    // 3. Download into a tempfile next to the target so the final rename is
    //    atomic and crosses no filesystem boundaries.
    let target_path = resolve_target(target)?;
    let target_dir = target_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let tmp_path = target_dir.join(format!(".hoard-server.upgrade.{}", std::process::id()));

    let bytes = dl_client
        .get(&asset.browser_download_url)
        .send()
        .await
        .context("downloading release asset")?
        .error_for_status()
        .context("download returned a non-2xx status")?
        .bytes()
        .await
        .context("reading release asset body")?;

    // 3b. Verify the minisign signature BEFORE we touch the binary. The
    //     signature asset is `<asset>.minisig` in the same release. This is
    //     the gate that makes `upgrade` safe to run as root: an attacker who
    //     re-uploads a malicious tarball can't forge a signature for the
    //     embedded public key. Fails closed: no signature, no upgrade.
    println!("  verifying      : minisign signature");
    verify_release_signature(&api_client, &release.assets, &asset.name, &bytes)
        .await
        .context("verifying release signature")?;

    // 4. Extract the `hoard-server` binary out of the gzipped tarball.
    extract_binary(&bytes, "hoard-server", &tmp_path)
        .await
        .context("extracting hoard-server from tarball")?;

    // 5. Mark executable and swap into place via rename (atomic on the same
    //    FS). Processes currently exec'ing the old binary keep their old
    //    inode on Linux; the next start picks up the new file. The chmod
    //    is a unix-only concern: on Windows the binary is .exe and the
    //    NTFS permission bits aren't expressed this way. We keep the
    //    server compiling on Windows so the CI matrix passes; the actual
    //    `upgrade` command is still gated to Linux by the asset matcher below.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&tmp_path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&tmp_path, perms)?;
    }

    if let Err(e) = std::fs::rename(&tmp_path, &target_path) {
        // Common case: no write permission on /usr/local/bin.
        let _ = std::fs::remove_file(&tmp_path);
        bail!(
            "failed to install new binary to {}: {e}.\n\
             Try running with sudo: `sudo hoard-server upgrade`",
            target_path.display()
        );
    }

    // Also keep a sibling `hoard-admin` on the same version when present.
    let admin_path = target_dir.join("hoard-admin");
    if admin_path.is_file() {
        let admin_tmp = target_dir.join(format!(".hoard-admin.upgrade.{}", std::process::id()));
        if extract_binary(&bytes, "hoard-admin", &admin_tmp)
            .await
            .is_ok()
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = std::fs::metadata(&admin_tmp) {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = std::fs::set_permissions(&admin_tmp, perms);
                }
            }
            if let Err(e) = std::fs::rename(&admin_tmp, &admin_path) {
                let _ = std::fs::remove_file(&admin_tmp);
                println!("  warning        : could not update hoard-admin: {e}");
            }
        }
    }

    println!(
        "\nInstalled hoard-server v{latest} to {}",
        target_path.display()
    );
    println!("\nNext step: restart the service so the new binary takes effect:");
    println!("  sudo systemctl restart hoard-server");

    Ok(())
}

/// Where to install the new binary. By default we replace the running binary,
/// resolved via `/proc/self/exe`. A `--target` flag lets users override.
fn resolve_target(override_: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = override_ {
        return Ok(p);
    }
    let exe = std::env::current_exe().context("locating current executable via /proc/self/exe")?;
    let exe = strip_deleted_suffix(exe);
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}

fn strip_deleted_suffix(exe: PathBuf) -> PathBuf {
    if let Some(stripped) = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        return PathBuf::from(stripped);
    }
    exe
}

/// Match the release-asset naming convention used by the CI release workflow.
fn preferred_asset_name(version: &str) -> Result<String> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Ok(format!("hoard-{version}-linux-x86_64.tar.gz"))
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Ok(format!("hoard-{version}-linux-aarch64.tar.gz"))
    }
    #[cfg(not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        let _ = version;
        bail!(
            "self-upgrade is only supported on Linux (x86_64 and aarch64) today. \
             Download the binary manually from GitHub."
        )
    }
}

/// Download `<asset>.minisig` from the release and verify it against the
/// tarball bytes using the embedded [`MINISIGN_PUBKEY`]. Returns an error
/// (aborting the upgrade) if the signature asset is missing or invalid.
async fn verify_release_signature(
    client: &reqwest::Client,
    assets: &[Asset],
    asset_name: &str,
    tarball: &[u8],
) -> Result<()> {
    use minisign_verify::{PublicKey, Signature};

    let sig_name = format!("{asset_name}.minisig");
    let sig_asset = assets.iter().find(|a| a.name == sig_name).ok_or_else(|| {
        anyhow!(
            "release is missing the signature asset `{sig_name}`. \
             Refusing to install an unsigned binary."
        )
    })?;

    let sig_text = client
        .get(&sig_asset.browser_download_url)
        .send()
        .await
        .context("downloading signature asset")?
        .error_for_status()
        .context("signature download returned a non-2xx status")?
        .text()
        .await
        .context("reading signature body")?;

    let pubkey = PublicKey::from_base64(MINISIGN_PUBKEY)
        .map_err(|e| anyhow!("embedded minisign public key is invalid: {e}"))?;
    let signature =
        Signature::decode(&sig_text).map_err(|e| anyhow!("malformed .minisig file: {e}"))?;
    pubkey
        .verify(tarball, &signature, false)
        .map_err(|e| anyhow!("signature does NOT match the embedded Hoard release key: {e}"))?;

    Ok(())
}

/// Pull `binary_name` out of a gzipped tarball into `dest`.
async fn extract_binary(tarball: &[u8], binary_name: &str, dest: &Path) -> Result<()> {
    use async_compression::tokio::bufread::GzipDecoder;
    use futures::StreamExt;
    use tokio::io::AsyncWriteExt;

    let decoder = GzipDecoder::new(tokio::io::BufReader::new(std::io::Cursor::new(tarball)));
    let mut archive = tokio_tar::Archive::new(decoder);
    let mut entries = archive.entries()?;

    while let Some(entry) = entries.next().await {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if path.file_name().and_then(|s| s.to_str()) == Some(binary_name) {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).await?;
            let mut out = tokio::fs::File::create(dest)
                .await
                .with_context(|| format!("creating temp file {}", dest.display()))?;
            out.write_all(&buf).await?;
            out.flush().await?;
            return Ok(());
        }
    }
    bail!("tarball did not contain a `{binary_name}` binary")
}

/// Semver compare: a final release (`2.0.0`) sorts newer than a prerelease
/// with the same triple (`2.0.0-rc1`).
fn is_newer(latest: &str, current: &str) -> bool {
    let l = parse_version(latest);
    let c = parse_version(current);
    match (l, c) {
        (Some(l), Some(c)) => l > c,
        _ => latest != current,
    }
}

fn parse_version(s: &str) -> Option<(u32, u32, u32, bool)> {
    let s = s.trim().trim_start_matches('v');
    let no_build = s.split('+').next()?;
    let (core, pre) = match no_build.split_once('-') {
        Some((c, _)) => (c, false),
        None => (no_build, true),
    };
    let mut it = core.split('.');
    Some((
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        pre,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_basic() {
        assert!(is_newer("1.3.4", "1.3.3"));
        assert!(is_newer("1.4.0", "1.3.99"));
        assert!(!is_newer("1.3.3", "1.3.3"));
        assert!(!is_newer("1.3.2", "1.3.3"));
    }

    #[test]
    fn newer_with_v_prefix() {
        assert!(is_newer("v1.3.4", "1.3.3"));
        assert!(is_newer("v1.3.4", "v1.3.3"));
    }

    #[test]
    fn newer_double_digit() {
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(is_newer("2.0.0", "2.0.0-rc1"));
        assert!(!is_newer("2.0.0-rc1", "2.0.0"));
    }

    #[test]
    fn strip_deleted_suffix_removes_kernel_marker() {
        assert_eq!(
            strip_deleted_suffix(PathBuf::from("/usr/local/bin/hoard-server (deleted)")),
            PathBuf::from("/usr/local/bin/hoard-server")
        );
        assert_eq!(
            strip_deleted_suffix(PathBuf::from("/usr/local/bin/hoard-server")),
            PathBuf::from("/usr/local/bin/hoard-server")
        );
    }

    #[test]
    fn embedded_pubkey_parses() {
        // Guards against a typo in MINISIGN_PUBKEY shipping a build that
        // can never verify any signature (fails closed but silently).
        minisign_verify::PublicKey::from_base64(MINISIGN_PUBKEY)
            .expect("embedded minisign public key must be valid base64");
    }
}
