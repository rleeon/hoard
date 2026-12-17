//! Client-encoded blobs and zstd patches stored verbatim in R2.
//!
//! The client creates and decodes them; the server verifies bases, enforces
//! per-account codec compatibility across active devices, and protects bases
//! from garbage collection. Depth is one: a base is always stored whole
//! (`base_sha256 IS NULL`), never a patch itself.

use std::collections::HashSet;

use uuid::Uuid;

use crate::cloud::state::CloudState;

pub use crate::patch::{ENCODING, INFLATED, INFLATED_V2, LEPTON_JPEG};

const DEFAULT_MIN_APP_VERSION: &str = "1.3.0";

/// Header clients send to advertise which blob encodings they can decode.
pub const CODECS_HEADER: &str = "x-hoard-codecs";

pub const KNOWN_CODECS: &[&str] = &["zstd", ENCODING, INFLATED, INFLATED_V2, LEPTON_JPEG];

pub fn enabled(state: &CloudState) -> bool {
    state.config.cloud.as_ref().is_some_and(|c| c.blob_patch)
}

/// Encodings this cloud server announces on `/v1/health`.
pub fn advertised_encodings(state: &CloudState) -> Vec<String> {
    if enabled(state) {
        KNOWN_CODECS.iter().map(|s| (*s).to_string()).collect()
    } else {
        vec!["zstd".to_string()]
    }
}

/// Sanitize a comma-separated codec header or query parameter against the
/// allowlist of known encodings.
pub fn parse_codecs_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw.split(',') {
        let s = item.trim();
        if KNOWN_CODECS.contains(&s) && !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

/// Which non-raw encodings every active device of `user` (seen in the last 90
/// days) can decode. Older devices that do not send `x-hoard-codecs` keep
/// `codecs = NULL` and have their codecs inferred from `app_version`.
pub async fn account_codecs(
    state: &CloudState,
    user: Uuid,
) -> Result<HashSet<String>, sqlx::Error> {
    let Some(cfg) = state.config.cloud.as_ref().filter(|c| c.blob_patch) else {
        return Ok(HashSet::new());
    };
    let min = if cfg.patch_min_app_version.is_empty() {
        DEFAULT_MIN_APP_VERSION
    } else {
        cfg.patch_min_app_version.as_str()
    };
    let rows: Vec<(Option<String>, Option<Vec<String>>)> = sqlx::query_as(
        "SELECT app_version, codecs FROM devices
          WHERE user_id = $1 AND last_seen_at > now() - interval '90 days'",
    )
    .bind(user)
    .fetch_all(&state.pool)
    .await?;

    Ok(intersect_device_codecs(&rows, min))
}

fn intersect_device_codecs(
    rows: &[(Option<String>, Option<Vec<String>>)],
    min_patch_ver: &str,
) -> HashSet<String> {
    if rows.is_empty() {
        return HashSet::new();
    }
    let mut acc: Option<HashSet<String>> = None;
    for (ver, explicit) in rows {
        let dev: HashSet<String> = match explicit {
            Some(list) => list
                .iter()
                .filter(|c| KNOWN_CODECS.contains(&c.as_str()))
                .cloned()
                .collect(),
            None => {
                let mut inferred = HashSet::new();
                if ver
                    .as_deref()
                    .is_some_and(|v| version_at_least(v, min_patch_ver))
                {
                    inferred.insert("zstd".to_string());
                    inferred.insert(ENCODING.to_string());
                    inferred.insert(INFLATED.to_string());
                } else if ver.as_deref().is_some_and(|v| version_at_least(v, "1.2.0")) {
                    inferred.insert("zstd".to_string());
                }
                inferred
            }
        };
        acc = Some(match acc {
            None => dev,
            Some(prev) => prev.intersection(&dev).cloned().collect(),
        });
    }
    acc.unwrap_or_default()
}

/// May this account upload at least v1 patches (`zstd-patch` / `zstd-patch-inflated`)?
pub async fn account_ok(state: &CloudState, user: Uuid) -> Result<bool, sqlx::Error> {
    let codecs = account_codecs(state, user).await?;
    Ok(codecs.contains(ENCODING))
}

/// The shas in `wanted` this account can patch against: stored whole and
/// alive (referenced, or kept for a patch that needs it). With `lock`, the
/// rows stay locked for the caller's transaction, which keeps the GC off them.
pub async fn valid_bases(
    conn: &mut sqlx::PgConnection,
    user: Uuid,
    wanted: &[String],
    lock: bool,
) -> Result<HashSet<String>, sqlx::Error> {
    if wanted.is_empty() {
        return Ok(HashSet::new());
    }
    let sql = format!(
        "SELECT encode(b.sha256, 'hex') FROM cloud_blobs b
          WHERE b.user_id = $1
            AND b.sha256 = ANY(ARRAY(SELECT decode(u, 'hex') FROM unnest($2::text[]) AS u))
            AND b.base_sha256 IS NULL
            AND b.encoding IS DISTINCT FROM 'missing'
            AND b.encoding IS DISTINCT FROM $3
            AND (b.refcount > 0 OR EXISTS (
                  SELECT 1 FROM cloud_blobs p
                   WHERE p.user_id = b.user_id AND p.base_sha256 = b.sha256))
          ORDER BY b.sha256 {}",
        if lock { "FOR UPDATE" } else { "" }
    );
    let rows: Vec<String> = sqlx::query_scalar(&sql)
        .bind(user)
        .bind(wanted)
        .bind(LEPTON_JPEG)
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows.into_iter().collect())
}

pub use crate::patch::apply_files;

/// `1.3.0 >= 1.2.9`, by numbers. Anything that doesn't parse is too old.
pub fn version_at_least(v: &str, min: &str) -> bool {
    fn parts(s: &str) -> Option<[u64; 3]> {
        let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let mut it = core.split('.');
        let mut out = [0u64; 3];
        for (i, slot) in out.iter_mut().enumerate() {
            match it.next() {
                Some(p) => *slot = p.parse().ok()?,
                None if i > 0 => break,
                None => return None,
            }
        }
        Some(out)
    }
    matches!((parts(v), parts(min)), (Some(a), Some(b)) if a >= b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(version_at_least("1.3.0", "1.3.0"));
        assert!(version_at_least("1.10.0", "1.3.0"));
        assert!(version_at_least("2.0", "1.3.0"));
        assert!(version_at_least("1.3.1-beta", "1.3.0"));
        assert!(!version_at_least("1.2.9", "1.3.0"));
        assert!(!version_at_least("", "1.3.0"));
        assert!(!version_at_least("dev", "1.3.0"));
    }

    #[test]
    fn mixed_account_intersects_explicit_and_inferred_codecs() {
        let new_dev = (
            Some("1.4.0".to_string()),
            Some(vec![
                "zstd".to_string(),
                ENCODING.to_string(),
                INFLATED.to_string(),
                INFLATED_V2.to_string(),
                LEPTON_JPEG.to_string(),
            ]),
        );
        let legacy_130 = (Some("1.3.0".to_string()), None);
        let legacy_120 = (Some("1.2.5".to_string()), None);

        // Two new devices unlock v2 + lepton.
        let both_new = intersect_device_codecs(&[new_dev.clone(), new_dev.clone()], "1.3.0");
        assert!(both_new.contains(INFLATED_V2));
        assert!(both_new.contains(LEPTON_JPEG));

        // New device + 1.3.0 device fall back cleanly to v1 patches only.
        let mix_130 = intersect_device_codecs(&[new_dev.clone(), legacy_130], "1.3.0");
        assert!(mix_130.contains(ENCODING));
        assert!(mix_130.contains(INFLATED));
        assert!(!mix_130.contains(INFLATED_V2));
        assert!(!mix_130.contains(LEPTON_JPEG));

        // New device + 1.2.5 device disable patches so 1.2.5 never breaks.
        let mix_120 = intersect_device_codecs(&[new_dev, legacy_120], "1.3.0");
        assert!(!mix_120.contains(ENCODING));
        assert!(mix_120.contains("zstd"));
    }

    #[test]
    fn parse_codecs_list_ignores_unknown_names() {
        let got = parse_codecs_list("zstd, zstd-patch-inflated-v2, bogus, lepton-jpeg, zstd");
        assert_eq!(got, vec!["zstd", INFLATED_V2, LEPTON_JPEG]);
    }
}
