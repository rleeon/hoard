//! Account-export worker.
//!
//! `POST /v1/me/export` only enqueues a row in `export_jobs` (status
//! `pending`). This background task is what actually fulfils it: it claims a
//! pending job, bundles the latest live version of every one of the user's
//! saves into a single ZIP, streams it to R2 under `exports/<user>/<job>.zip`,
//! marks the job `done` with a size + 7-day expiry, and emails the user a
//! download link (best-effort; the link is also surfaced in-app via
//! `GET /v1/me/export`, so email being unconfigured doesn't break the feature).
//!
//! Content-addressed versions (the current format) are expanded to their real
//! files at `<game>/<label>/<relative_path>`; legacy opaque versions are
//! included as-is (`<game>/<label>_v<n>.tar.zst`) since unpacking them here
//! would duplicate the client's restore pipeline for a shrinking set of old
//! accounts.

use super::incidents::{self, Kind};
use crate::cloud::state::CloudState;
use crate::cloud::{email, r2};
use std::io::Write;
use std::time::Duration;
use time::OffsetDateTime;
use uuid::Uuid;

/// How often to look for pending jobs. Exports aren't latency-sensitive; a
/// short-ish poll keeps "request → download" to well under a minute without
/// hammering the DB.
const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// A job stuck in `running` past this is treated as dead and failed. The worker
/// runs inside the API process, which Fly stops when the app scales to zero
/// (`min_machines_running = 0`); a machine killed mid-build leaves its row
/// `running` forever. Without recovery that row also wedges the feature, because
/// `create_export_job` dedupes on any pending or running job, so every retry just
/// re-polls the corpse. Reaping it to `failed` unblocks a fresh request.
const STALE_RUNNING_AFTER: Duration = Duration::from_secs(60 * 60);

/// How long a finished export ZIP lives in R2 before the sweep expires it.
/// 7 is also the SigV4 presign ceiling, so the emailed link (presigned for one
/// day less) is always valid for the object's whole life.
const EXPORT_TTL_DAYS: i64 = 7;

/// Presign TTL for the emailed download link. One day under the object's life
/// so the link never outlives the bytes it points at.
const LINK_TTL: Duration = Duration::from_secs(6 * 24 * 3600);

/// Exports one account may request in any rolling 24 h. Each one streams every
/// live blob out of R2 and parks a full-size ZIP there for a week. Three still
/// covers "export, tidy up, export again to check", which is what the first
/// account to trip it did on 11-10: 34 MB, then 20 MB twice, six minutes apart.
pub const EXPORTS_PER_DAY: usize = 3;

/// Seconds until this account may request another export, or `None` while it
/// is under [`EXPORTS_PER_DAY`]. Failed jobs don't count (the user got nothing
/// out of them), and neither does a reaped one, which ends up `failed` too.
pub async fn export_cap_wait(pool: &sqlx::PgPool, user_id: Uuid) -> sqlx::Result<Option<i64>> {
    // Seconds until each counted job leaves the window, oldest first.
    let ageing_out: Vec<(i64,)> = sqlx::query_as(
        "SELECT ceil(extract(epoch FROM requested_at + interval '24 hours' - now()))::bigint
           FROM export_jobs
          WHERE user_id = $1 AND status <> 'failed'
            AND requested_at > now() - interval '24 hours'
          ORDER BY requested_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    if ageing_out.len() < EXPORTS_PER_DAY {
        return Ok(None);
    }
    // Jobs from before the cap existed can put more than three in the window;
    // a slot opens once enough of them age out to drop below it.
    Ok(Some(
        ageing_out[ageing_out.len() - EXPORTS_PER_DAY].0.max(1),
    ))
}

/// Spawn the daemon. Idempotent per process; call once from `cloud::run`.
pub fn spawn(state: CloudState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(POLL_INTERVAL);
        loop {
            ticker.tick().await;
            // Recover jobs orphaned in `running` by a machine that stopped
            // mid-build, before claiming new work, or the dedup in
            // `create_export_job` keeps every retry pinned to the dead row.
            if let Err(e) = reap_stale(&state).await {
                tracing::warn!(error = %e, "export stale-job reap failed");
            }
            // Drain every pending job this tick, one at a time (exports are
            // heavy; serialising keeps peak memory to a single blob).
            loop {
                match claim_next(&state).await {
                    Ok(Some((job_id, user_id))) => {
                        if let Err(e) = run_job(&state, job_id, user_id).await {
                            tracing::error!(%job_id, %user_id, error = %e, "export job failed");
                            incidents::record(Kind::Other, "export job failed");
                            mark_failed(&state, job_id, &e.to_string()).await;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        tracing::error!(error = %e, "export claim query failed");
                        incidents::record(Kind::Other, "export claim query failed");
                        break;
                    }
                }
            }
            if let Err(e) = expire_due(&state).await {
                tracing::warn!(error = %e, "export expiry sweep failed");
            }
        }
    });
}

/// Atomically claim the oldest pending job, flipping it to `running`.
/// `FOR UPDATE SKIP LOCKED` makes this safe even if two server replicas run the
/// worker: each grabs a different row, none blocks.
async fn claim_next(state: &CloudState) -> Result<Option<(Uuid, Uuid)>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE export_jobs SET status = 'running', started_at = now()
           WHERE id = (
               SELECT id FROM export_jobs WHERE status = 'pending'
               ORDER BY requested_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED
           )
         RETURNING id, user_id",
    )
    .fetch_optional(&state.pool)
    .await
}

/// Fail any job wedged in `running` past `STALE_RUNNING_AFTER`. Returns the
/// number reaped. Uses `started_at` (set by `claim_next`); a NULL guards the
/// rare row claimed before this column existed.
async fn reap_stale(state: &CloudState) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE export_jobs
            SET status = 'failed', finished_at = now(),
                error = 'export interrupted (worker stopped mid-build); retry'
          WHERE status = 'running'
            AND started_at IS NOT NULL
            AND started_at < now() - $1::interval",
    )
    .bind(format!("{} seconds", STALE_RUNNING_AFTER.as_secs()))
    .execute(&state.pool)
    .await?;
    let n = res.rows_affected();
    if n > 0 {
        tracing::warn!(reaped = n, "reclaimed stale running export jobs");
    }
    Ok(n)
}

async fn run_job(state: &CloudState, job_id: Uuid, user_id: Uuid) -> anyhow::Result<()> {
    let key = r2::key_for_export(user_id, job_id);
    let (size, file_count) = stream_export_zip(state, user_id, &key).await?;

    let expires = OffsetDateTime::now_utc() + time::Duration::days(EXPORT_TTL_DAYS);
    sqlx::query(
        "UPDATE export_jobs
            SET status = 'done', r2_key = $2, size_bytes = $3,
                finished_at = now(), expires_at = $4, error = NULL
          WHERE id = $1",
    )
    .bind(job_id)
    .bind(&key)
    .bind(size)
    .bind(expires)
    .execute(&state.pool)
    .await?;

    tracing::info!(%job_id, %user_id, size, file_count, "export job done");

    // Email the download link. Best-effort; it never fails the job.
    if let Err(e) = notify_by_email(state, user_id, &key, expires).await {
        tracing::warn!(%job_id, error = %e, "export email failed");
    }
    Ok(())
}

/// Build the ZIP and upload it to `key` in the same pass. The archive never
/// lands on disk: the machine's root had 7.4 GB free on 07-12-2026 and three
/// accounts held more than that, so a temp file put a ceiling on who could
/// export at all. Returns the archive size in bytes and the number of entries.
async fn stream_export_zip(
    state: &CloudState,
    user_id: Uuid,
    key: &str,
) -> anyhow::Result<(i64, i64)> {
    let (mut out, body) = zip_pipe();
    let build = async move {
        let written = write_export_zip(state, user_id, &mut out).await;
        seal(out, written).await
    };
    joined(tokio::join!(
        build,
        state.storage.put_from_reader(key, body)
    ))
}

/// Close the archive once its entries are `written`: whole when they all went
/// in, or as an error the upload aborts on.
async fn seal(out: ZipOut, written: anyhow::Result<i64>) -> anyhow::Result<i64> {
    match written {
        Ok(count) => out.finish().await.map(|()| count),
        Err(e) => {
            out.fail(&e).await;
            Err(e)
        }
    }
}

/// The archive size and entry count, or the error that explains the failure:
/// when the upload dies first, the build only knows that it stopped reading.
fn joined(
    (built, uploaded): (anyhow::Result<i64>, anyhow::Result<i64>),
) -> anyhow::Result<(i64, i64)> {
    match (built, uploaded) {
        (Ok(file_count), Ok(size)) => Ok((size, file_count)),
        (Err(e), Err(up)) if e.is::<UploadStopped>() => Err(up),
        (Err(e), _) | (Ok(_), Err(e)) => Err(e),
    }
}

/// Every blob is streamed from R2 through a fixed buffer straight into the
/// archive, so peak heap is that buffer and not a whole file: the bucket holds
/// objects past 800 MB, and a compressed one would need its decoded copy
/// resident at the same time. Returns the number of entries written.
async fn write_export_zip(
    state: &CloudState,
    user_id: Uuid,
    zip: &mut ZipOut,
) -> anyhow::Result<i64> {
    let saves: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, game_slug, label FROM saves
           WHERE user_id = $1 ORDER BY game_slug, label",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    let mut file_count: i64 = 0;

    // A short README so an empty export (or a partial one after blob-fetch
    // failures) is never a confusing zero-byte download.
    zip.start_file("README.txt").await?;
    zip.write(EXPORT_README.as_bytes()).await?;

    for (save_id, game_slug, label) in &saves {
        let dir = entry_dir(game_slug, label);

        // Committed only: an upload still in flight sorts last, and its blobs
        // may not be in the bucket or may be anything at all.
        let ver: Option<(i64, bool, String)> = sqlx::query_as(
            "SELECT version_num, content_addressed, r2_key FROM save_versions
               WHERE save_id = $1 AND deleted_at IS NULL AND sha256 <> ''
               ORDER BY version_num DESC LIMIT 1",
        )
        .bind(save_id)
        .fetch_optional(&state.pool)
        .await?;
        let Some((version_num, content_addressed, legacy_key)) = ver else {
            continue; // no live version, nothing to export for this save
        };

        if content_addressed {
            let files: Vec<(String, String, i64)> = sqlx::query_as(
                "SELECT relative_path, encode(sha256, 'hex'), size_bytes FROM manifest_files
                   WHERE save_id = $1 AND version_num = $2",
            )
            .bind(save_id)
            .bind(version_num)
            .fetch_all(&state.pool)
            .await?;

            for (rel, sha, size) in files {
                if let Some(base) = patch_base(state, user_id, &sha).await {
                    match rebuild_patch(state, user_id, &sha, &base).await {
                        Ok((_dir, out)) => {
                            let file = tokio::fs::File::open(&out).await?;
                            zip.start_file(format!("{dir}/{}", sanitize_rel(&rel)))
                                .await?;
                            copy_entry(tokio::io::BufReader::new(file), false, None, zip).await?;
                            file_count += 1;
                        }
                        Err(e) => {
                            tracing::warn!(%save_id, rel, error = %format!("{e:#}"), "export skipped a patch it could not rebuild");
                            incidents::record(
                                Kind::Other,
                                "export skipped a patch it could not rebuild",
                            );
                        }
                    }
                    continue;
                }
                let blob_enc = blob_encoding(state, user_id, &sha).await;
                if blob_enc.as_deref() == Some(crate::patch::LEPTON_JPEG) {
                    let key = r2::key_for_lepton(user_id, &sha);
                    match decode_lepton_blob(state, &key, &sha).await {
                        Ok(raw) => {
                            zip.start_file(format!("{dir}/{}", sanitize_rel(&rel)))
                                .await?;
                            copy_entry(std::io::Cursor::new(raw), false, Some(size), zip).await?;
                            file_count += 1;
                        }
                        Err(e) => {
                            tracing::warn!(%save_id, rel, error = %format!("{e:#}"), "export skipped lepton blob it could not decode");
                            incidents::record(
                                Kind::Other,
                                "export skipped lepton blob it could not decode",
                            );
                        }
                    }
                    continue;
                }
                if blob_enc.as_deref() == Some(crate::patch::V3_STANDALONE) {
                    let key = r2::key_for_v3(user_id, &sha);
                    match decode_v3_blob(state, &key, &sha).await {
                        Ok(raw) => {
                            zip.start_file(format!("{dir}/{}", sanitize_rel(&rel)))
                                .await?;
                            copy_entry(std::io::Cursor::new(raw), false, Some(size), zip).await?;
                            file_count += 1;
                        }
                        Err(e) => {
                            tracing::warn!(%save_id, rel, error = %format!("{e:#}"), "export skipped v3 blob it could not decode");
                            incidents::record(
                                Kind::Other,
                                "export skipped v3 blob it could not decode",
                            );
                        }
                    }
                    continue;
                }
                let key = r2::key_for_blob(user_id, &sha);
                let reader = match state.storage.get_reader(&key).await {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::warn!(%save_id, rel, error = %e, "export skipped missing blob");
                        incidents::record(Kind::Other, "export skipped missing blob");
                        continue;
                    }
                };
                let compressed = blob_enc.as_deref() == Some("zstd");
                let name = format!("{dir}/{}", sanitize_rel(&rel));
                zip.start_file(name).await?;
                copy_entry(reader, compressed, Some(size), zip).await?;
                file_count += 1;
            }
        } else if !legacy_key.is_empty() {
            // These ship as-is, still zstd: the name says `.tar.zst` and the
            // client unpacks them. Nothing to decode on the way out.
            match state.storage.get_reader(&legacy_key).await {
                Ok(reader) => {
                    let name = format!("{dir}_v{version_num}.tar.zst");
                    zip.start_file(name).await?;
                    copy_entry(reader, false, None, zip).await?;
                    file_count += 1;
                }
                Err(e) => {
                    tracing::warn!(%save_id, error = %e, "export skipped missing legacy archive");
                }
            }
        }
    }

    Ok(file_count)
}

/// Presign a download link and email it to the account holder.
async fn notify_by_email(
    state: &CloudState,
    user_id: Uuid,
    key: &str,
    expires: OffsetDateTime,
) -> anyhow::Result<()> {
    let Some(cfg) = state.config.cloud.as_ref().map(|c| &c.email) else {
        return Ok(());
    };
    send_ready_email(&state.pool, &state.storage, cfg, user_id, key, expires).await?;
    Ok(())
}

/// The mail itself, shared by the worker and by `resend_ready_emails`.
/// `Ok(false)` when there is nobody to send it to or email is off.
async fn send_ready_email(
    pool: &sqlx::PgPool,
    storage: &super::storage::Storage,
    cfg: &crate::config::EmailConfig,
    user_id: Uuid,
    key: &str,
    expires: OffsetDateTime,
) -> anyhow::Result<bool> {
    if !email::is_configured(cfg) {
        return Ok(false);
    }
    let row: Option<(String, String, Option<OffsetDateTime>, Uuid)> = sqlx::query_as(
        "SELECT email, plan, offers_opt_out_at, offers_token FROM profiles WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some((to, plan, opted_out, token)) = row else {
        return Ok(false);
    };
    if to.is_empty() {
        return Ok(false);
    }
    // Pro gets this mail too, being a reply to something they asked for, but
    // never the line that sells them the plan they already have. Nor does
    // anyone who turned offers off.
    let free = crate::cloud::plans::Plan::from_str(&plan)
        .unwrap_or(crate::cloud::plans::Plan::Free)
        == crate::cloud::plans::Plan::Free;
    let offers = (free && opted_out.is_none()).then_some(token);
    // Never promise a link longer than the object it points at: the sweep
    // deletes the ZIP at `expires`, and a mail sent days late would otherwise
    // hand out six days of a link that dies sooner.
    let left = (expires - OffsetDateTime::now_utc()).whole_seconds().max(0) as u64;
    let ttl = LINK_TTL.min(Duration::from_secs(left));
    let link = storage.presign_get(key, Some(ttl)).await?;
    email::send_export_ready(cfg, &to, offers, &link.url, expires).await
}

/// One export whose mail `resend_ready_emails` handled, for the report.
pub struct Resent {
    pub job_id: Uuid,
    pub user_id: Uuid,
    pub expires: OffsetDateTime,
    pub outcome: String,
}

/// Mail the link of every finished, still-valid export that ended before
/// `finished_before`.
///
/// For the exports that completed while email was switched off: the worker
/// skips the mail then and never looks back, so those users have a ZIP ready
/// that nobody told them about. Eight of them, six accounts, when email went
/// live on 19-sep-2026. Exports within the hour of their deletion are left out,
/// a link that dies before anyone opens the message is worse than none.
///
/// Not idempotent: there is no record of which mails went out, so run it once,
/// with `dry_run` first.
pub async fn resend_ready_emails(
    cfg: &crate::config::Config,
    finished_before: OffsetDateTime,
    dry_run: bool,
) -> anyhow::Result<Vec<Resent>> {
    use anyhow::Context;
    let cloud = cfg
        .cloud
        .as_ref()
        .context("resend-export-emails: this server has no [cloud] section")?;
    if !dry_run && !email::is_configured(&cloud.email) {
        anyhow::bail!("resend-export-emails: email is not configured, nothing would be sent");
    }
    let pool = super::db::connect(&cfg.database.url, cfg.database.max_connections).await?;
    let storage = super::storage::Storage::from_config(cloud).await?;

    let jobs: Vec<(Uuid, Uuid, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT id, user_id, r2_key, expires_at FROM export_jobs
          WHERE status = 'done'
            AND r2_key IS NOT NULL
            AND expires_at > now() + interval '1 hour'
            AND finished_at < $1
          ORDER BY finished_at",
    )
    .bind(finished_before)
    .fetch_all(&pool)
    .await?;

    let mut out = Vec::with_capacity(jobs.len());
    for (job_id, user_id, key, expires) in jobs {
        let outcome = if dry_run {
            "would send".to_string()
        } else {
            match send_ready_email(&pool, &storage, &cloud.email, user_id, &key, expires).await {
                Ok(true) => "sent".to_string(),
                Ok(false) => "skipped: no address".to_string(),
                Err(e) => format!("failed: {e:#}"),
            }
        };
        out.push(Resent {
            job_id,
            user_id,
            expires,
            outcome,
        });
    }
    pool.close().await;
    Ok(out)
}

async fn mark_failed(state: &CloudState, job_id: Uuid, error: &str) {
    // Truncate defensively: `error` may carry a long provider body.
    let error: String = error.chars().take(500).collect();
    if let Err(e) = sqlx::query(
        "UPDATE export_jobs SET status = 'failed', finished_at = now(), error = $2 WHERE id = $1",
    )
    .bind(job_id)
    .bind(error)
    .execute(&state.pool)
    .await
    {
        tracing::error!(%job_id, error = %e, "could not mark export job failed");
        incidents::record(Kind::Other, "could not mark export job failed");
    }
}

/// Expire finished exports whose TTL elapsed: delete the R2 object and flip the
/// row to `expired` so the account page stops offering a dead link.
async fn expire_due(state: &CloudState) -> Result<(), sqlx::Error> {
    let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, r2_key FROM export_jobs
           WHERE status = 'done' AND expires_at IS NOT NULL AND expires_at < now()",
    )
    .fetch_all(&state.pool)
    .await?;
    for (id, r2_key) in rows {
        if let Some(key) = r2_key.filter(|k| !k.is_empty()) {
            if let Err(e) = state.storage.delete_object(&key).await {
                tracing::warn!(%id, error = %e, "export expiry: R2 delete failed");
                incidents::record(Kind::Delete, "export expiry: R2 delete failed");
            }
        }
        sqlx::query("UPDATE export_jobs SET status = 'expired', r2_key = NULL WHERE id = $1")
            .bind(id)
            .execute(&state.pool)
            .await?;
    }
    Ok(())
}

/// Directory prefix for a save's entries. `default` labels collapse to just the
/// game slug so the common single-slot case doesn't nest a redundant folder.
/// Whether the at-rest compression rewrite completed for this blob. The
/// only state where the stored object is zstd instead of raw (same rule as
/// `routes::blob_proxy`). Errors and missing rows read as "raw": worst case
/// the ZIP carries the object as-is instead of failing the whole export.
async fn blob_encoding(state: &CloudState, user_id: Uuid, sha: &str) -> Option<String> {
    let (enc, stored) = sqlx::query_as::<_, (Option<String>, Option<i64>)>(
        "SELECT encoding, stored_bytes FROM cloud_blobs
            WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user_id)
    .bind(sha)
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten()?;
    match enc.as_deref() {
        Some("zstd") if stored.is_some() => Some("zstd".to_string()),
        Some(e) if e == crate::patch::LEPTON_JPEG || e == crate::patch::V3_STANDALONE => {
            Some(e.to_string())
        }
        _ => None,
    }
}

async fn decode_lepton_blob(state: &CloudState, key: &str, sha: &str) -> anyhow::Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncReadExt;
    let mut reader = state.storage.get_reader(key).await?;
    let mut encoded = Vec::new();
    reader.read_to_end(&mut encoded).await?;
    let raw =
        tokio::task::spawn_blocking(move || crate::patch::decode_lepton_bytes(&encoded, 128 << 20))
            .await??;
    let got = hex::encode(Sha256::digest(&raw));
    anyhow::ensure!(got == sha, "decoded lepton blob hashes to {got}, not {sha}");
    Ok(raw)
}

async fn decode_v3_blob(state: &CloudState, key: &str, sha: &str) -> anyhow::Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncReadExt;
    let mut reader = state.storage.get_reader(key).await?;
    let mut encoded = Vec::new();
    reader.read_to_end(&mut encoded).await?;
    let cap = hoard_deflate::v3::MAX_V3_DECODED as u64;
    let raw =
        tokio::task::spawn_blocking(move || crate::patch::decode_v3_bytes(&encoded, cap))
            .await??;
    let got = hex::encode(Sha256::digest(&raw));
    anyhow::ensure!(got == sha, "decoded v3 blob hashes to {got}, not {sha}");
    Ok(raw)
}

/// A patch blob's base, that base's effective encoding (if any), the patch's
/// encoding (`zstd-patch`, `zstd-patch-inflated`, `zstd-patch-inflated-v2`,
/// `hoard-patch-v3`), and the base's size.
async fn patch_base(
    state: &CloudState,
    user_id: Uuid,
    sha: &str,
) -> Option<(String, Option<String>, String, i64)> {
    let row = sqlx::query_as::<_, (String, Option<String>, Option<i64>, String, i64)>(
        "SELECT encode(p.base_sha256, 'hex'),
                b.encoding,
                b.stored_bytes,
                p.encoding,
                b.size_bytes
           FROM cloud_blobs p
           JOIN cloud_blobs b ON b.user_id = p.user_id AND b.sha256 = p.base_sha256
          WHERE p.user_id = $1 AND p.sha256 = decode($2, 'hex') AND p.base_sha256 IS NOT NULL",
    )
    .bind(user_id)
    .bind(sha)
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten()?;
    let base_enc = match row.1.as_deref() {
        Some("zstd") if row.2.is_some() => Some("zstd".to_string()),
        Some(e) if e == crate::patch::LEPTON_JPEG || e == crate::patch::V3_STANDALONE => {
            Some(e.to_string())
        }
        _ => None,
    };
    Some((row.0, base_enc, row.3, row.4))
}

/// A patch rebuilt into a temp file and checked against its sha. The work runs
/// in a child process (`apply-patch`), so the base and the output, both mapped
/// files, never weigh on this process.
async fn rebuild_patch(
    state: &CloudState,
    user_id: Uuid,
    sha: &str,
    base: &(String, Option<String>, String, i64),
) -> anyhow::Result<(tempfile::TempDir, std::path::PathBuf)> {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncReadExt;
    let dir = tempfile::tempdir()?;
    let (base_path, patch_path, out) = (
        dir.path().join("base"),
        dir.path().join("patch"),
        dir.path().join("out"),
    );
    let base_is_zstd = base.1.as_deref() == Some("zstd");
    let base_key = r2::key_for_row(user_id, &base.0, None, base.1.as_deref());
    fetch_to(
        state,
        &base_key,
        base_is_zstd,
        base_is_zstd.then_some(base.3),
        &base_path,
    )
    .await?;
    fetch_to(
        state,
        &r2::key_for_row(user_id, sha, Some(&base.0), Some(&base.2)),
        false,
        None,
        &patch_path,
    )
    .await?;
    let size: i64 = sqlx::query_scalar(
        "SELECT size_bytes FROM cloud_blobs WHERE user_id = $1 AND sha256 = decode($2, 'hex')",
    )
    .bind(user_id)
    .bind(sha)
    .fetch_one(&state.pool)
    .await?;
    let mut cmd = tokio::process::Command::new(std::env::current_exe()?);
    cmd.arg("apply-patch")
        .arg(&base_path)
        .arg(&patch_path)
        .arg(&out)
        .arg(size.max(0).to_string());
    if base.2 == crate::patch::V3_PATCH {
        cmd.arg("--v3");
        if let Some(benc) = base.1.as_deref().filter(|e| *e != "zstd") {
            cmd.arg("--base-encoding").arg(benc);
        }
    } else if base.2 == crate::patch::INFLATED_V2 {
        cmd.arg("--inflated-v2");
    } else if base.2 == crate::patch::INFLATED {
        cmd.arg("--inflated");
    }
    let status = cmd.status().await?;
    anyhow::ensure!(status.success(), "apply-patch exited with {status}");
    let _ = tokio::fs::remove_file(&base_path).await;
    let _ = tokio::fs::remove_file(&patch_path).await;

    let mut file = tokio::fs::File::open(&out).await?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let got = hex::encode(h.finalize());
    anyhow::ensure!(got == sha, "rebuilt patch hashes to {got}, not {sha}");
    Ok((dir, out))
}

async fn fetch_to(
    state: &CloudState,
    key: &str,
    zstd: bool,
    limit: Option<i64>,
    dest: &std::path::Path,
) -> anyhow::Result<()> {
    let reader = state.storage.get_reader(key).await?;
    let mut src = capped(decoded(reader, zstd), limit);
    let mut file = tokio::fs::File::create(dest).await?;
    let n = tokio::io::copy(&mut src, &mut file).await?;
    check_cap(key, n, limit)
}

type Source<'a> = Box<dyn tokio::io::AsyncRead + Unpin + Send + 'a>;

/// The object's raw bytes, decoded when it is stored as zstd.
///
/// `Send` is not decoration: this runs inside the worker's `tokio::spawn`, and
/// boxing drops the auto trait the concrete readers carry.
fn decoded<'a>(reader: impl tokio::io::AsyncBufRead + Unpin + Send + 'a, zstd: bool) -> Source<'a> {
    if zstd {
        Box::new(async_compression::tokio::bufread::ZstdDecoder::new(reader))
    } else {
        Box::new(reader)
    }
}

/// At most one byte past `limit`: enough to tell that an object decodes to
/// more than it was charged for, without decoding the rest of what it claims.
fn capped(src: Source<'_>, limit: Option<i64>) -> tokio::io::Take<Source<'_>> {
    use tokio::io::AsyncReadExt;
    src.take(limit.map_or(u64::MAX, |n| n.max(0) as u64 + 1))
}

fn check_cap(what: &str, read: u64, limit: Option<i64>) -> anyhow::Result<()> {
    match limit {
        Some(limit) if read > limit.max(0) as u64 => {
            anyhow::bail!("{what} decodes past the {limit} bytes it was charged for")
        }
        _ => Ok(()),
    }
}

/// Copy one object into the open ZIP entry, decoding the at-rest zstd frame on
/// the way when `compressed`, and never past `limit` bytes.
///
/// The limit is what makes it safe to decode here at all. `cas_commit` takes
/// the client's word that an object smaller than its declared size is zstd,
/// and a few hundred KB of zstd can decode to terabytes (audit of 06-12-2026).
/// Checking every upload at commit would read each one back on the server;
/// capping where the bytes are decoded costs a counter.
async fn copy_entry(
    reader: impl tokio::io::AsyncBufRead + Unpin + Send,
    compressed: bool,
    limit: Option<i64>,
    zip: &mut ZipOut,
) -> anyhow::Result<()> {
    use tokio::io::AsyncReadExt;
    let mut src = capped(decoded(reader, compressed), limit);
    let mut buf = vec![0u8; 64 * 1024];
    let mut read = 0u64;
    loop {
        let n = src.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        read += n as u64;
        check_cap("a blob", read, limit)?;
        zip.write(&buf[..n]).await?;
    }
}

// ---- streaming archive

/// How much of the archive collects before it goes to the upload, and how many
/// of those may wait in line. The upload fills its own 8 MiB parts on the other
/// side, so the whole pipe holds a few MiB at most.
const PIPE_CHUNK: usize = 1 << 20;
const PIPE_DEPTH: usize = 4;

/// What the archive has written and the pipe has not taken yet. Shared because
/// `ZipWriter` owns its writer and does not hand it back until `finish`.
#[derive(Clone, Default)]
struct Spool(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Spool {
    fn bytes(&self) -> std::sync::MutexGuard<'_, Vec<u8>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Write for Spool {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The writing end of an export: a ZIP whose bytes go to the upload as they are
/// produced. The zip crate writes synchronously, so every call writes into the
/// spool and then waits, if it has to, for the upload to catch up.
struct ZipOut {
    zip: zip::ZipWriter<zip::write::StreamWriter<Spool>>,
    spool: Spool,
    tx: tokio::sync::mpsc::Sender<std::io::Result<bytes::Bytes>>,
}

/// A `ZipOut` and the reader the upload drains it through.
fn zip_pipe() -> (ZipOut, impl tokio::io::AsyncRead + Unpin + Send) {
    let spool = Spool::default();
    let (tx, rx) = tokio::sync::mpsc::channel(PIPE_DEPTH);
    let chunks = futures::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|chunk| (chunk, rx))
    });
    let out = ZipOut {
        zip: zip::ZipWriter::new_stream(spool.clone()),
        spool,
        tx,
    };
    (out, tokio_util::io::StreamReader::new(Box::pin(chunks)))
}

impl ZipOut {
    async fn start_file(&mut self, name: impl ToString) -> anyhow::Result<()> {
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(true);
        self.zip.start_file(name, opts)?;
        self.drain(PIPE_CHUNK).await
    }

    async fn write(&mut self, buf: &[u8]) -> anyhow::Result<()> {
        self.zip.write_all(buf)?;
        self.drain(PIPE_CHUNK).await
    }

    /// Write the central directory and close the pipe. The close is what tells
    /// the upload the archive is whole.
    async fn finish(self) -> anyhow::Result<()> {
        let ZipOut { zip, spool, tx } = self;
        zip.finish()?;
        send_spool(&tx, &spool, 0).await
    }

    /// Hand the upload an error instead of an end, so it aborts the multipart
    /// rather than completing it with half an archive.
    async fn fail(self, e: &anyhow::Error) {
        let ZipOut { zip, tx, .. } = self;
        // Closed here so that its `Drop` doesn't try to, and complain on stderr.
        let _ = zip.finish();
        let _ = tx.send(Err(std::io::Error::other(format!("{e:#}")))).await;
    }

    async fn drain(&mut self, at_least: usize) -> anyhow::Result<()> {
        send_spool(&self.tx, &self.spool, at_least).await
    }
}

async fn send_spool(
    tx: &tokio::sync::mpsc::Sender<std::io::Result<bytes::Bytes>>,
    spool: &Spool,
    at_least: usize,
) -> anyhow::Result<()> {
    let chunk = {
        let mut bytes = spool.bytes();
        if bytes.is_empty() || bytes.len() < at_least {
            return Ok(());
        }
        std::mem::take(&mut *bytes)
    };
    tx.send(Ok(chunk.into()))
        .await
        .map_err(|_| UploadStopped.into())
}

/// The upload went away mid-archive. Its own error is the one worth keeping.
#[derive(Debug)]
struct UploadStopped;

impl std::fmt::Display for UploadStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the upload stopped reading the archive")
    }
}

impl std::error::Error for UploadStopped {}

fn entry_dir(game_slug: &str, label: &str) -> String {
    let g = sanitize_component(game_slug);
    if label == "default" || label.is_empty() {
        g
    } else {
        format!("{g}/{}", sanitize_component(label))
    }
}

/// Normalise a client-supplied relative path into safe ZIP entry components:
/// forward-slash separated, no `.`/`..`/empty segments, no absolute anchor.
fn sanitize_rel(rel: &str) -> String {
    let parts: Vec<String> = rel
        .split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(sanitize_component)
        .collect();
    if parts.is_empty() {
        "file".to_string()
    } else {
        parts.join("/")
    }
}

/// Keep a single path component to sane characters. Slashes are already handled
/// by the callers; here we just neutralise control chars and the anchors.
fn sanitize_component(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_control() || c == '/' || c == '\\' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

const EXPORT_README: &str = "\
This archive is a full export of your Hoard One saves.

Each game is a folder holding the latest saved version of that game's files at
their original relative paths. Older versions and trashed saves are not
included. Files named `*.tar.zst` are legacy archives from before the
content-addressed storage format — decompress with `zstd -d` then `tar -xf`.

Generated by Hoard One.
";

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use tokio::io::AsyncReadExt;

    async fn zstd_of(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        async_compression::tokio::bufread::ZstdEncoder::new(bytes)
            .read_to_end(&mut out)
            .await
            .unwrap();
        out
    }

    fn noise(len: usize) -> Vec<u8> {
        (0..len as u64)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect()
    }

    async fn drained(mut body: impl tokio::io::AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        body.read_to_end(&mut bytes).await.map(|_| bytes)
    }

    fn entries(archive: Vec<u8>) -> Vec<(String, Vec<u8>)> {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).expect("a valid zip");
        (0..zip.len())
            .map(|i| {
                let mut f = zip.by_index(i).unwrap();
                let name = f.name().unwrap().to_string();
                let mut body = Vec::new();
                f.read_to_end(&mut body).unwrap();
                (name, body)
            })
            .collect()
    }

    /// 64 MiB of zeros pack into a few KB of zstd. Charged as 1 MiB, the copy
    /// has to stop right past that MiB instead of decoding all 64.
    #[tokio::test]
    async fn a_blob_that_decodes_past_its_size_is_refused() {
        let bomb = zstd_of(&vec![0u8; 64 << 20]).await;
        assert!(bomb.len() < 64 << 10, "{} bytes of zstd", bomb.len());

        let (mut out, body) = zip_pipe();
        let build = async move {
            out.start_file("bomb").await?;
            let copied = copy_entry(&bomb[..], true, Some(1 << 20), &mut out).await;
            out.finish().await?;
            copied
        };
        let (copied, archive) = tokio::join!(build, drained(body));
        let err = copied.expect_err("the bomb must be refused");
        assert!(err.to_string().contains("decodes past"), "{err:#}");
        let archive = archive.unwrap();
        assert!(
            archive.len() < (1 << 20) + (128 << 10),
            "{} bytes",
            archive.len()
        );
    }

    /// Several drains' worth of entries, raw and zstd, through the same pipe the
    /// worker uploads from: what comes out has to open as an ordinary ZIP.
    #[tokio::test]
    async fn the_streamed_archive_opens_with_the_raw_files() {
        let raw = noise(3 << 20);
        let save = b"inventory: sword, shield, 12 potions\n".repeat(60_000);
        let packed = zstd_of(&save).await;

        let (mut out, body) = zip_pipe();
        let (raw2, save_len) = (raw.clone(), save.len() as i64);
        let build = async move {
            let written = async {
                out.start_file("README.txt").await?;
                out.write(EXPORT_README.as_bytes()).await?;
                out.start_file("game/raw.bin").await?;
                copy_entry(&raw2[..], false, Some(raw2.len() as i64), &mut out).await?;
                out.start_file("game/slot/packed.sav").await?;
                copy_entry(&packed[..], true, Some(save_len), &mut out).await?;
                Ok(3)
            }
            .await;
            seal(out, written).await
        };
        let (count, archive) = tokio::join!(build, drained(body));
        assert_eq!(count.unwrap(), 3);

        let got = entries(archive.unwrap());
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["README.txt", "game/raw.bin", "game/slot/packed.sav"]
        );
        assert_eq!(got[0].1, EXPORT_README.as_bytes());
        assert_eq!(got[1].1, raw);
        assert_eq!(got[2].1, save);
    }

    /// A build that fails has to reach the upload as an error. An end of stream
    /// would let it complete the multipart and publish half an archive.
    #[tokio::test]
    async fn a_failed_build_reaches_the_upload_as_an_error() {
        let (mut out, body) = zip_pipe();
        let build = async move {
            let written = async {
                out.start_file("half.sav").await?;
                out.write(&noise(3 << 20)).await?;
                anyhow::bail!("blob gone mid-export")
            }
            .await;
            seal(out, written).await
        };
        let (built, read) = tokio::join!(build, drained(body));
        assert!(built.is_err());
        let err = read.expect_err("the reader must see the failure");
        assert!(err.to_string().contains("blob gone mid-export"), "{err}");
    }

    #[test]
    fn the_upload_error_wins_over_the_build_noticing_it() {
        let stopped = anyhow::Error::new(UploadStopped);
        let err = joined((Err(stopped), Err(anyhow::anyhow!("r2 said 503")))).unwrap_err();
        assert_eq!(err.to_string(), "r2 said 503");

        let err = joined((
            Err(anyhow::anyhow!("bomb")),
            Err(anyhow::anyhow!("aborted")),
        ))
        .unwrap_err();
        assert_eq!(err.to_string(), "bomb");
    }

    /// Against a real S3 endpoint, `None` (skip) unless `HOARD_R2_TEST_ENDPOINT`
    /// names one: the MinIO recipe in `tests/blob_accounting.rs`.
    async fn bucket() -> Option<r2::R2Store> {
        let endpoint = std::env::var("HOARD_R2_TEST_ENDPOINT").ok()?;
        let cfg = crate::config::R2Config {
            endpoint,
            bucket: "hoard-test".into(),
            region: "us-east-1".into(),
            access_key_id: "hoardtest".into(),
            secret_access_key: "hoardtest-secret".into(),
            presign_ttl_secs: 3600,
        };
        Some(r2::R2Store::from_config(&cfg).await.expect("r2 client"))
    }

    async fn upload(
        r2: &r2::R2Store,
        key: &str,
        entry: Vec<u8>,
        fail: bool,
    ) -> anyhow::Result<(i64, i64)> {
        let (mut out, body) = zip_pipe();
        let build = async move {
            let written = async {
                out.start_file("big.sav").await?;
                for chunk in entry.chunks(64 << 10) {
                    out.write(chunk).await?;
                }
                anyhow::ensure!(!fail, "blob gone mid-export");
                Ok(1)
            }
            .await;
            seal(out, written).await
        };
        joined(tokio::join!(build, r2.put_from_reader(key, body)))
    }

    /// 20 MiB is three 8 MiB parts, so this goes through the multipart path.
    #[tokio::test]
    async fn a_multipart_export_lands_whole() {
        let Some(r2) = bucket().await else { return };
        let key = format!("exports/test/{}.zip", Uuid::new_v4());
        let entry = noise(20 << 20);

        let (size, count) = upload(&r2, &key, entry.clone(), false).await.unwrap();
        assert_eq!(count, 1);
        let archive = r2.get_object(&key).await.unwrap();
        assert_eq!(size, archive.len() as i64);
        assert_eq!(entries(archive), [("big.sav".to_string(), entry)]);
        r2.delete_object(&key).await.unwrap();
    }

    /// Failing after the first part went up: the multipart has to be aborted,
    /// not completed, so no object appears.
    #[tokio::test]
    async fn a_failed_multipart_export_leaves_nothing() {
        let Some(r2) = bucket().await else { return };
        let key = format!("exports/test/{}.zip", Uuid::new_v4());

        let err = upload(&r2, &key, noise(12 << 20), true).await.unwrap_err();
        assert!(err.to_string().contains("blob gone mid-export"), "{err:#}");
        assert_eq!(r2.head(&key).await.unwrap(), None);
    }
}
