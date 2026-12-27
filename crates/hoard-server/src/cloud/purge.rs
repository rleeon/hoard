//! Smart storage purge under quota pressure (cloud only).
//!
//! When a user's deduped footprint crosses a per-plan threshold (80% Free,
//! 90% Pro) we reclaim space by deleting *old* save versions, never the most
//! recent one of any game, never pinned ones, and never below a per-plan floor
//! of kept versions per game (1 Free, 5 Pro).
//!
//! Deletion is **staged by reclaimable size** (biggest first: 500MB → 200MB →
//! 100MB → 50MB → any) so a few deletes free the most space, and **weighted by
//! how much history each game hoards**: the game with the most deletable
//! versions cedes first, so 30 Victoria 3 saves shrink before 8 Factorio ones
//! (≈ "every 3 Victoria deleted, 1 Factorio").
//!
//! The decision ([`plan_quota_purge`]) is a pure function over version
//! metadata so it's exhaustively testable; [`maybe_purge`] does the DB/R2 work
//! and rechecks the *real* footprint between deletes (dedup means a version's
//! reclaimable size is only the bytes of blobs nothing else references).

use super::incidents::{self, Kind};
use crate::cloud::blob_refs;
use crate::cloud::errors::CloudError;
use crate::cloud::plans::{resolved_storage_limit, Plan};
use crate::cloud::state::CloudState;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[allow(clippy::identity_op)]
const MB: i64 = 1024 * 1024;

/// Size tiers (reclaimable bytes) for staged purging: free the biggest
/// reclaimable versions first. The last tier (`0`) means "any size".
const SIZE_TIERS: [i64; 5] = [500 * MB, 200 * MB, 100 * MB, 50 * MB, 0];

/// Fraction of the plan's storage limit at which auto-purge starts (and the
/// UI goes "orange"). Below this, nothing is ever deleted.
pub fn purge_threshold(plan: Plan) -> f64 {
    match plan {
        Plan::Free => 0.80,
        Plan::Pro => 0.90,
    }
}

/// Minimum versions kept per game (the most recent ones), never purged.
pub fn floor_per_game(plan: Plan) -> usize {
    match plan {
        Plan::Free => 1,
        Plan::Pro => 5,
    }
}

/// One committed, live version considered for purging.
#[derive(Debug, Clone)]
pub struct PurgeCandidate {
    /// The save (game) this version belongs to.
    pub save_id: String,
    pub version_num: i64,
    pub created_unix: i64,
    /// Bytes freed if *this* version is deleted now: only blobs no other
    /// version references (refcount == 1). Shared blobs free nothing here.
    pub freeable_bytes: i64,
    /// Pinned versions are never purged and count toward the floor.
    pub is_pinned: bool,
    /// The save's head (latest) version. Never purged; counts toward the floor.
    pub is_head: bool,
}

/// Decide the ordered list of `(save_id, version_num)` to delete to bring
/// `used` back under `target`. Pure: no I/O. Order is the deletion order.
///
/// Invariants: never the head or a pinned version; never drop a game below
/// `floor` kept versions; within a game, always oldest-first.
pub fn plan_quota_purge(
    candidates: &[PurgeCandidate],
    floor: usize,
    used: i64,
    target: i64,
) -> Vec<(String, i64)> {
    use std::collections::{HashMap, VecDeque};

    if used <= target {
        return Vec::new();
    }

    // Group versions per save.
    let mut by_save: HashMap<&str, Vec<&PurgeCandidate>> = HashMap::new();
    for c in candidates {
        by_save.entry(c.save_id.as_str()).or_default().push(c);
    }

    // Per save, build the oldest-first queue of deletable versions: skip head
    // and pinned, and stop once only `floor` versions would remain.
    let mut deletable: HashMap<String, VecDeque<&PurgeCandidate>> = HashMap::new();
    for (save, mut vs) in by_save {
        vs.sort_by_key(|c| std::cmp::Reverse(c.version_num)); // newest first
        let mut retained = vs.len();
        let mut dq = VecDeque::new();
        for c in vs.iter().rev() {
            // oldest -> newest
            if c.is_head || c.is_pinned {
                continue;
            }
            if retained > floor {
                dq.push_back(*c);
                retained -= 1;
            }
        }
        if !dq.is_empty() {
            deletable.insert(save.to_string(), dq);
        }
    }

    let mut remaining = used;
    let mut plan = Vec::new();

    for &tier in SIZE_TIERS.iter() {
        while remaining > target {
            // Pick the save whose oldest deletable qualifies for this tier and
            // that has the most deletable versions left (hoarders cede first).
            let mut best: Option<&str> = None;
            let mut best_count = 0usize;
            for (save, dq) in deletable.iter() {
                let Some(front) = dq.front() else { continue };
                let qualifies = tier == 0 || front.freeable_bytes > tier;
                if qualifies && dq.len() > best_count {
                    best_count = dq.len();
                    best = Some(save.as_str());
                }
            }
            let Some(save) = best.map(str::to_string) else {
                break; // nothing qualifies at this tier
            };
            let dq = deletable.get_mut(&save).expect("save present");
            let c = dq.pop_front().expect("front present");
            plan.push((c.save_id.clone(), c.version_num));
            remaining -= c.freeable_bytes;
        }
        if remaining <= target {
            break;
        }
    }

    plan
}

/// Users over the threshold whose last purge found nothing it was allowed to
/// delete, and when. They live above the line on purpose (pinned history, one
/// version per game) and every commit asked again: 24.064 `load_candidates` in
/// four days, ~14k buffers each, the heaviest query the server ran after
/// Realtime's own. On a 256 MB machine that is a disk read per commit.
static NOTHING_TO_FREE: LazyLock<Mutex<HashMap<Uuid, Instant>>> = LazyLock::new(Default::default);

/// Worst case a version that became deletable waits this long for its purge.
/// The quota check at upload does not depend on it.
const NOTHING_TO_FREE_TTL: Duration = Duration::from_secs(600);

fn found_nothing_recently(map: &HashMap<Uuid, Instant>, user_id: Uuid, now: Instant) -> bool {
    map.get(&user_id)
        .is_some_and(|at| now.saturating_duration_since(*at) < NOTHING_TO_FREE_TTL)
}

fn nothing_to_free() -> std::sync::MutexGuard<'static, HashMap<Uuid, Instant>> {
    NOTHING_TO_FREE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Accounts with a purge running. A second one for the same account would load
/// the same candidates and then queue behind the first one's deletes, so it is
/// turned away instead.
static IN_FLIGHT: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(Default::default);

struct Flight(Uuid);

impl Flight {
    fn begin(user_id: Uuid) -> Option<Self> {
        // Not `then_some`: that builds the guard either way, and dropping it
        // on a refusal would release the account the running purge holds.
        let fresh = in_flight().insert(user_id);
        fresh.then(|| Self(user_id))
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        in_flight().remove(&self.0);
    }
}

fn in_flight() -> std::sync::MutexGuard<'static, HashSet<Uuid>> {
    IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner())
}

/// An account over its threshold, as [`pressure`] found it.
struct Pressure {
    plan: Plan,
    used: i64,
    limit: i64,
    target: i64,
}

/// Run a purge for `user_id` if their footprint is over the plan threshold.
/// Returns the number of versions deleted. Best-effort and idempotent: safe to
/// call after every commit, from a task of its own. A request handler wants
/// [`maybe_purge_detached`].
pub async fn maybe_purge(state: &CloudState, user_id: Uuid) -> Result<usize, CloudError> {
    match pressure(state, user_id).await? {
        Some(p) => reclaim(state, user_id, p).await,
        None => Ok(0),
    }
}

/// [`maybe_purge`] for a request handler: the check runs here and the purge on
/// a task of its own, so it neither holds the response nor dies with it.
///
/// `/v1/me` used to await the whole thing. On 2026-11-15 the candidates query
/// took 72 s on average for the three accounts over their threshold, the app
/// gives up on `/v1/me` at 30 s and showed a network error at sign-in, and a
/// request dropped mid-query never got to record that it had found nothing,
/// so the next poll started over: 471 runs in five hours, three at a time,
/// 36 GB of temporary files, and 4.5 s to get a connection for everybody else.
pub async fn maybe_purge_detached(state: &CloudState, user_id: Uuid) -> Result<(), CloudError> {
    let Some(p) = pressure(state, user_id).await? else {
        return Ok(());
    };
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = reclaim(&state, user_id, p).await {
            tracing::warn!(error = ?e, user_id = %user_id, "quota purge failed");
        }
    });
    Ok(())
}

/// The cheap half, one row of `profiles`: is this account over its threshold
/// and worth a look right now. Almost every call ends here with `None`.
async fn pressure(state: &CloudState, user_id: Uuid) -> Result<Option<Pressure>, CloudError> {
    // Promote a downgrade whose grace window has elapsed before we read the
    // limit. Until then the user keeps their larger limit and nothing here
    // purges.
    crate::cloud::quota::apply_due_downgrade(&state.pool, user_id).await?;
    let row: Option<(String, i64, Option<i64>, Option<time::OffsetDateTime>)> = sqlx::query_as(
        "SELECT plan, storage_bytes, storage_limit_bytes, storage_limit_change_at \
         FROM profiles WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;
    let Some((plan_s, used, limit_override, change_at)) = row else {
        return Ok(None);
    };
    let plan = Plan::from_str(&plan_s).unwrap_or(Plan::Free);
    // Resolve against the *granted* limit, not the plan's. A user inside a
    // downgrade grace window keeps their old room, and deleting their history
    // during the very window we promised not to is the whole bug this guards.
    // (`apply_due_downgrade` above already retired any window that came due, so
    // a surviving `change_at` is genuinely still open.)
    let limit = resolved_storage_limit(
        plan,
        limit_override,
        change_at.map(|t| t.unix_timestamp()),
        time::OffsetDateTime::now_utc().unix_timestamp(),
    ) as i64;
    let target = (limit as f64 * purge_threshold(plan)) as i64;
    if used <= target {
        nothing_to_free().remove(&user_id);
        // Re-arming the storage notices belongs here logically, but this runs on
        // every upload and the overwhelming majority are from accounts that are
        // nowhere near full. `notices::rearm_storage` does it once a day
        // instead, over the handful of users who actually have a notice on
        // record. A day late is irrelevant: the condition takes weeks to return.
        return Ok(None);
    }
    if found_nothing_recently(&nothing_to_free(), user_id, Instant::now()) {
        return Ok(None);
    }
    Ok(Some(Pressure {
        plan,
        used,
        limit,
        target,
    }))
}

/// The expensive half: load the candidates, plan, delete.
async fn reclaim(state: &CloudState, user_id: Uuid, p: Pressure) -> Result<usize, CloudError> {
    let Some(_flight) = Flight::begin(user_id) else {
        return Ok(0);
    };
    let Pressure {
        plan,
        used,
        limit,
        target,
    } = p;

    let candidates = load_candidates(state, user_id).await?;
    let plan_list = plan_quota_purge(&candidates, floor_per_game(plan), used, target);
    if plan_list.is_empty() {
        let mut map = nothing_to_free();
        let now = Instant::now();
        map.retain(|_, at| now.saturating_duration_since(*at) < NOTHING_TO_FREE_TTL);
        map.insert(user_id, now);
        return Ok(0);
    }
    nothing_to_free().remove(&user_id);

    let mut deleted = 0usize;
    let mut games: HashSet<String> = HashSet::new();
    let mut left = used;
    for (save_id, version) in plan_list {
        if !purge_one(state, user_id, &save_id, version).await? {
            continue;
        }
        deleted += 1;
        games.insert(save_id);
        // Dedup means the planned freeable is only an estimate; stop as soon as
        // the real footprint is back under target.
        let now: Option<i64> =
            sqlx::query_scalar("SELECT storage_bytes FROM profiles WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&state.pool)
                .await?;
        left = now.unwrap_or(left);
        if now.map(|u| u <= target).unwrap_or(true) {
            break;
        }
    }
    if deleted == 0 {
        return Ok(0);
    }

    tracing::info!(user_id = %user_id, deleted, "quota purge: reclaimed old versions");
    // History just disappeared. Tell them once, with what it cost, after the
    // work: the send is spawned, so it cannot slow the upload that triggered it.
    crate::cloud::notify::storage_purge_started(state, user_id, left, limit, deleted, games.len());
    // One of the four paying accounts of sep-2026 paid 11 seconds after this
    // ran on it, which is why it is worth a line in the funnel.
    crate::cloud::product_events::Event::new(
        user_id,
        hoard_core::product::ProductEvent::StoragePurged,
    )
    .props(serde_json::json!({
        "versions": deleted,
        "saves": games.len(),
        "used_bytes": left,
        "limit_bytes": limit,
    }))
    .spawn(&state.pool);
    Ok(deleted)
}

/// Load every live, content-addressed version with its reclaimable size.
///
/// A version frees the blobs nothing else references (refcount == 1), each
/// counted once however many of its files share it. So the query starts from
/// those blobs and asks which version names each, instead of walking every
/// file of every version to find the few that matter.
///
/// The two `OFFSET 0` are fences, and they are the point. Through the
/// `manifest_files` view the planner guessed 41,609 manifest rows for an
/// account that had 856, and for that many it read all of `file_entries`
/// (1.04 M rows, 276 MB) into a hash that spilled to disk: 72 s a run on
/// 2026-11-15, statistics fresh or not. A lateral subquery it cannot flatten
/// is only ever an index lookup by `save_id` or `entry_id`.
pub async fn load_candidates(
    state: &CloudState,
    user_id: Uuid,
) -> Result<Vec<PurgeCandidate>, CloudError> {
    let rows: Vec<(String, i64, i64, bool, bool, i64)> = sqlx::query_as(
        r#"
        WITH live AS MATERIALIZED (
            SELECT v.id,
                   v.save_id,
                   v.version_num,
                   EXTRACT(EPOCH FROM v.created_at)::bigint AS created_unix,
                   v.is_pinned,
                   (v.version_num = s.latest_version_num) AS is_head
            FROM saves s
            JOIN save_versions v ON v.save_id = s.id
            WHERE s.user_id = $1
              AND s.archived_at IS NULL
              AND v.deleted_at IS NULL
              AND v.sha256 <> ''
              AND v.content_addressed = TRUE
        ),
        sole AS MATERIALIZED (
            SELECT e.id, e.sha256, b.size_bytes
            FROM saves s
            CROSS JOIN LATERAL (
                SELECT fe.id, fe.sha256
                FROM file_entries fe
                WHERE fe.save_id = s.id
                OFFSET 0
            ) e
            JOIN cloud_blobs b ON b.user_id = $1 AND b.sha256 = e.sha256
            WHERE s.user_id = $1
              AND s.archived_at IS NULL
              AND b.refcount = 1
        ),
        ver_blobs AS (
            SELECT DISTINCT x.version_id, sole.sha256, sole.size_bytes
            FROM sole
            CROSS JOIN LATERAL (
                SELECT vf.version_id
                FROM version_files vf
                WHERE vf.entry_id = sole.id
                OFFSET 0
            ) x
        ),
        freeable AS (
            SELECT version_id, SUM(size_bytes)::bigint AS bytes
            FROM ver_blobs
            GROUP BY version_id
        )
        SELECT live.save_id,
               live.version_num,
               live.created_unix,
               live.is_pinned,
               live.is_head,
               COALESCE(fr.bytes, 0)::bigint AS freeable
        FROM live
        LEFT JOIN freeable fr ON fr.version_id = live.id
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(save_id, version_num, created_unix, is_pinned, is_head, freeable_bytes)| {
                PurgeCandidate {
                    save_id,
                    version_num,
                    created_unix,
                    freeable_bytes,
                    is_pinned,
                    is_head,
                }
            },
        )
        .collect())
}

/// Every automatic version whose number is a multiple of this stays out of the
/// cap as a backup, and the newest [`KEEPERS_KEPT`] of them stay. A cap of 10 on
/// a game that saves every minute kept ten minutes of play; the backups reach
/// about a hundred versions back.
pub const KEEPER_EVERY: i64 = 10;
pub const KEEPERS_KEPT: i64 = 10;

/// A cap the caller is asking about rather than one already stored: what the
/// confirmation dialogs count before anything is written.
#[derive(Debug, Clone, Copy)]
pub enum CapChange {
    Account { cap: i64, manual: bool },
    Save { cap: Option<i64> },
}

/// Versions over the caps, oldest first. Each save answers to the stricter of
/// its own cap and the account's for its automatic versions, and to the
/// account's manual cap for the rest; NULL is no limit. A version is over when
/// `cap`-or-more newer live committed versions **of its own class** exist,
/// so an automatic burst only ever displaces other automatic versions.
/// Automatic versions numbered a multiple of [`KEEPER_EVERY`] are a class of
/// their own, held to [`KEEPERS_KEPT`] whenever an automatic cap applies.
/// Never the head, never a pinned one.
const VICTIMS: &str = r#"
    WITH caps AS (
        SELECT s.id, s.latest_version_num,
               LEAST(CASE WHEN $3 = 'account_auto' THEN $4::bigint ELSE p.max_versions END,
                     CASE WHEN $3 = 'save' THEN $4::bigint ELSE s.max_versions END) AS auto_cap,
               CASE WHEN $3 = 'account_manual' THEN $4::bigint
                    ELSE p.max_manual_versions END AS manual_cap
          FROM saves s
          JOIN profiles p ON p.user_id = s.user_id
         WHERE s.user_id = $1
           AND s.archived_at IS NULL
           AND ($2::text IS NULL OR s.id = $2)
    ), live AS (
        SELECT v.save_id, v.version_num, v.content_addressed, v.r2_key, v.is_pinned,
               c.latest_version_num, c.auto_cap, c.manual_cap,
               CASE WHEN COALESCE(v.notes, '') IN ('manual', 'pre-restore') THEN 'manual'
                    WHEN v.version_num % $5::bigint = 0 THEN 'keeper'
                    ELSE 'auto' END AS class
          FROM caps c
          JOIN save_versions v ON v.save_id = c.id
         WHERE (c.auto_cap IS NOT NULL OR c.manual_cap IS NOT NULL)
           AND v.sha256 <> ''
           AND v.deleted_at IS NULL
    ), ranked AS (
        SELECT *, row_number() OVER (PARTITION BY save_id, class
                                     ORDER BY version_num DESC) - 1 AS newer
          FROM live
    )
    SELECT save_id, version_num, content_addressed, r2_key, class = 'manual'
      FROM ranked
     WHERE NOT is_pinned
       AND version_num <> latest_version_num
       AND newer >= COALESCE(CASE class
                                 WHEN 'manual' THEN manual_cap
                                 WHEN 'keeper' THEN CASE WHEN auto_cap IS NOT NULL
                                                         THEN $6::bigint END
                                 ELSE auto_cap END,
                             9223372036854775807)
  ORDER BY save_id, version_num ASC
"#;

type Victim = (String, i64, bool, String, bool);

async fn victims(
    state: &CloudState,
    user_id: Uuid,
    save_id: Option<&str>,
    change: Option<CapChange>,
) -> Result<Vec<Victim>, CloudError> {
    let (kind, cap) = match change {
        None => ("none", None),
        Some(CapChange::Account { cap, manual: false }) => ("account_auto", Some(cap.max(1))),
        Some(CapChange::Account { cap, manual: true }) => ("account_manual", Some(cap.max(1))),
        Some(CapChange::Save { cap }) => ("save", cap.map(|c| c.max(1))),
    };
    Ok(sqlx::query_as(VICTIMS)
        .bind(user_id)
        .bind(save_id)
        .bind(kind)
        .bind(cap)
        .bind(KEEPER_EVERY)
        .bind(KEEPERS_KEPT)
        .fetch_all(&state.pool)
        .await?)
}

/// Count how many versions a change of cap would delete, without touching
/// anything. Same predicate as [`prune_version_caps`]; powers the confirmation
/// dialogs. Only the class the change is about is counted, so the dialog
/// promises exactly what is going to happen.
pub async fn count_version_cap_change(
    state: &CloudState,
    user_id: Uuid,
    save_id: Option<&str>,
    change: CapChange,
) -> Result<i64, CloudError> {
    let manual_class = matches!(change, CapChange::Account { manual: true, .. });
    let n = victims(state, user_id, save_id, Some(change))
        .await?
        .into_iter()
        .filter(|v| v.4 == manual_class)
        .count();
    Ok(n as i64)
}

/// The account-wide form of [`count_version_cap_change`], kept for the
/// account route.
pub async fn count_version_cap_excess(
    state: &CloudState,
    user_id: Uuid,
    cap: i64,
    manual: bool,
) -> Result<i64, CloudError> {
    count_version_cap_change(state, user_id, None, CapChange::Account { cap, manual }).await
}

/// Enforce the caps (see [`VICTIMS`]) on every save of the account, or only on
/// `save_id`. Unlike the quota purge this is unconditional: the oldest
/// committed versions beyond each cap go. Handles both content-addressed
/// versions (blob release, like [`purge_one`]) and legacy whole-archive ones
/// (R2 object drop, like the manual delete route). Returns how many were
/// deleted.
///
/// The two classes are counted separately, and that is the whole point. With a
/// single cap, a game autosaving every minute fills the entire history in one
/// session and takes out the copy somebody deliberately made before a boss.
/// Which class a version belongs to is what `notes` says; null means automatic,
/// which is what every row from before this carries (see [`VersionOrigin`]).
pub async fn prune_version_caps(
    state: &CloudState,
    user_id: Uuid,
    save_id: Option<&str>,
) -> Result<usize, CloudError> {
    let victims = victims(state, user_id, save_id, None).await?;

    let mut deleted = 0usize;
    for (save_id, version, content_addressed, r2_key, _) in victims {
        if content_addressed {
            if purge_one(state, user_id, &save_id, version).await? {
                deleted += 1;
            }
        } else {
            // Re-check pin and head on the write itself so a version secured
            // while the sweep was running is never removed.
            let res = sqlx::query(
                "DELETE FROM save_versions v
                  USING saves s
                  WHERE v.save_id = $1
                    AND v.version_num = $2
                    AND s.id = v.save_id
                    AND s.archived_at IS NULL
                    AND NOT v.is_pinned
                    AND v.version_num <> s.latest_version_num",
            )
            .bind(&save_id)
            .bind(version)
            .execute(&state.pool)
            .await?;
            if res.rows_affected() > 0 {
                if let Err(e) = state.storage.delete_object(&r2_key).await {
                    tracing::warn!(error = %e, r2_key = %r2_key, "version cap: R2 object delete failed");
                    incidents::record(Kind::Delete, "version cap: R2 object delete failed");
                }
                deleted += 1;
            }
        }
    }

    if deleted > 0 {
        tracing::info!(
            user_id = %user_id,
            deleted,
            "version cap: pruned versions over the caps"
        );
    }
    Ok(deleted)
}

/// Delete one content-addressed version and hand back its blob references,
/// in one transaction (same path as the manual `delete_version`). Returns
/// `true` if a row was actually deleted, or `false` if it was already gone,
/// secured concurrently, or became the head.
async fn purge_one(
    state: &CloudState,
    user_id: Uuid,
    save_id: &str,
    version: i64,
) -> Result<bool, CloudError> {
    let mut tx = state.pool.begin().await?;
    let save_row: Option<(Option<time::OffsetDateTime>, i64)> = sqlx::query_as(
        "SELECT archived_at, latest_version_num FROM saves WHERE id = $1 FOR UPDATE",
    )
    .bind(save_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((archived_at, latest_version_num)) = save_row else {
        return Ok(false);
    };
    if archived_at.is_some() || version == latest_version_num {
        return Ok(false);
    }
    let ver_row: Option<(bool, bool)> = sqlx::query_as(
        "SELECT sha256 <> '', is_pinned FROM save_versions WHERE save_id = $1 AND version_num = $2",
    )
    .bind(save_id)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?;
    // Another purge or a manual delete got here first, and released what this
    // version held. Releasing again would evict blobs a live version needs.
    // A version secured concurrently must stay untouched as well.
    let Some((committed, is_pinned)) = ver_row else {
        return Ok(false);
    };
    if is_pinned {
        return Ok(false);
    }
    let refs = if committed {
        blob_refs::committed_refs(&mut tx, save_id, Some(version)).await?
    } else {
        Vec::new()
    };
    let res = sqlx::query(
        "DELETE FROM save_versions WHERE save_id = $1 AND version_num = $2 AND NOT is_pinned",
    )
    .bind(save_id)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(false);
    }
    blob_refs::release(
        &mut tx,
        user_id,
        &refs,
        crate::cloud::routes::saves::RELEASE_GRACE_SECS,
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(save: &str, v: i64, freeable_mb: i64) -> PurgeCandidate {
        PurgeCandidate {
            save_id: save.to_string(),
            version_num: v,
            created_unix: v, // monotonic with version for these tests
            freeable_bytes: freeable_mb * MB,
            is_pinned: false,
            is_head: false,
        }
    }

    /// Mark the highest version_num of each save as head (what the DB query does).
    fn with_heads(mut cs: Vec<PurgeCandidate>) -> Vec<PurgeCandidate> {
        use std::collections::HashMap;
        let mut head: HashMap<&str, i64> = HashMap::new();
        for x in &cs {
            let e = head.entry(x.save_id.as_str()).or_insert(x.version_num);
            if x.version_num > *e {
                *e = x.version_num;
            }
        }
        let head: HashMap<String, i64> =
            head.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        for x in &mut cs {
            x.is_head = head[&x.save_id] == x.version_num;
        }
        cs
    }

    #[test]
    fn nothing_when_under_target() {
        let cs = with_heads(vec![c("a", 1, 100), c("a", 2, 100)]);
        assert!(plan_quota_purge(&cs, 1, 100, 200).is_empty());
    }

    #[test]
    fn never_head_or_pinned_or_below_floor() {
        // One save, 3 versions, floor 1. Only the 2 oldest are deletable; head
        // (v3) survives. Big target forces deleting all it can.
        let cs = with_heads(vec![c("a", 1, 100), c("a", 2, 100), c("a", 3, 100)]);
        let plan = plan_quota_purge(&cs, 1, 10_000 * MB, 0);
        let ids: Vec<i64> = plan.iter().map(|(_, v)| *v).collect();
        assert_eq!(ids, vec![1, 2], "oldest-first, head v3 kept");
    }

    #[test]
    fn floor_five_keeps_five() {
        // 8 versions, floor 5 → only the 3 oldest deletable.
        let cs = with_heads((1..=8).map(|v| c("a", v, 100)).collect());
        let plan = plan_quota_purge(&cs, 5, 10_000 * MB, 0);
        let ids: Vec<i64> = plan.iter().map(|(_, v)| *v).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    #[test]
    fn hoarder_game_cedes_first() {
        // Victoria: 30 versions, Factorio: 8. Same size. Floor 1. The first
        // deletions must skew heavily to Victoria (it has more deletable).
        let mut cs: Vec<PurgeCandidate> = (1..=30).map(|v| c("victoria", v, 100)).collect();
        cs.extend((1..=8).map(|v| c("factorio", v, 100)));
        let cs = with_heads(cs);
        // Target after deleting ~10 of 100MB-each from a 3800MB footprint.
        let used = 38 * 100 * MB;
        let target = used - 10 * 100 * MB; // free ~10 versions
        let plan = plan_quota_purge(&cs, 1, used, target);
        let vic = plan.iter().filter(|(s, _)| s == "victoria").count();
        let fac = plan.iter().filter(|(s, _)| s == "factorio").count();
        assert!(vic > fac, "hoarder (victoria) cedes more: {vic} vs {fac}");
        assert!(
            fac <= 1,
            "factorio barely touched while victoria has surplus"
        );
    }

    #[test]
    fn big_versions_purged_first() {
        // Two saves: one with big old versions, one with small. Big ones should
        // be chosen first (higher size tier), even though counts are equal.
        let mut cs = vec![c("big", 1, 600), c("big", 2, 600)];
        cs.extend([c("small", 1, 10), c("small", 2, 10)]);
        let cs = with_heads(cs);
        let used = (600 + 600 + 10 + 10) * MB;
        let target = used - 500 * MB; // need ~one big deletion
        let plan = plan_quota_purge(&cs, 1, used, target);
        assert_eq!(plan.first().map(|(s, _)| s.as_str()), Some("big"));
    }

    #[test]
    fn one_purge_at_a_time_per_account() {
        let user = Uuid::new_v4();
        let first = Flight::begin(user).expect("nobody running yet");
        assert!(Flight::begin(user).is_none(), "second one turned away");
        assert!(
            Flight::begin(Uuid::new_v4()).is_some(),
            "another account's is its own"
        );
        drop(first);
        assert!(Flight::begin(user).is_some(), "free again once it ends");
    }

    #[test]
    fn a_fruitless_purge_is_not_repeated_for_ten_minutes() {
        let mut map = HashMap::new();
        let user = Uuid::new_v4();
        let t0 = Instant::now();
        assert!(!found_nothing_recently(&map, user, t0), "never tried");
        map.insert(user, t0);
        assert!(found_nothing_recently(
            &map,
            user,
            t0 + Duration::from_secs(60)
        ));
        assert!(found_nothing_recently(
            &map,
            user,
            t0 + Duration::from_secs(599)
        ));
        assert!(!found_nothing_recently(
            &map,
            user,
            t0 + NOTHING_TO_FREE_TTL
        ));
        assert!(
            !found_nothing_recently(&map, Uuid::new_v4(), t0),
            "one user's memo says nothing about another"
        );
    }
}
