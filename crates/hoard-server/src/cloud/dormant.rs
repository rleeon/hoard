//! Free accounts nobody uses: warned at two months, deleted at three.
//!
//! An account that goes three months without a sign of life is deleted, saves
//! and all. A month before, its address gets one email with the date, and any
//! sign of life before then calls it off. Paid plans are never touched.
//!
//! A sign of life is whatever this server sees of an account: a Hoard signed in
//! to it calling `/v1/me` (`active.day`; every running agent does, syncing or
//! not), a device heartbeat, a sync, a version, a sign-in on the website. The
//! newest of them is the account's last use. In December 2026, 155 Free
//! accounts were past three months and 112 more past two, 36 GB of R2 between
//! them.
//!
//! The rule is in force from `dormant_effective_on`, and the warning is the
//! notice: nothing is deleted less than 30 days after its email went out
//! (section 3 of the terms promises that much for a change that takes something
//! away). So the accounts already long gone on the first day are all warned
//! then and all deleted a month later, not on the spot.
//!
//! It runs in phases, set by `dormant_mode`: `count` (the default) only logs
//! what it would do, `warn` also sends the month's notice, `delete` also
//! deletes. `dormant_announce` tells the accounts still in use about the rule,
//! with what the warnings leave of the day's emails. Only accounts opened
//! before the rule hear of it, so the announcement runs out by itself once
//! they all have: anyone signing up later agreed to it.
//!
//! No email follows the deletion. The warning already said when and what.

use crate::cloud::email;
use crate::cloud::incidents::{self, Kind as Incident};
use crate::cloud::notices::{self, Kind};
use crate::cloud::state::CloudState;
use crate::config::EmailConfig;
use sqlx::PgPool;
use std::time::Duration;
use time::OffsetDateTime;
use uuid::Uuid;

pub const WARN_AFTER: time::Duration = time::Duration::days(60);
pub const DELETE_AFTER: time::Duration = time::Duration::days(90);
/// The least time between a notice and what it announces, whatever the first
/// run finds: an account already at 80 days still gets its full month.
pub const NOTICE: time::Duration = time::Duration::days(30);

/// Emails this sweep sends in a day, announcement and warnings together. The
/// free Resend plan allows 100 a day for everything the server sends, and the
/// other notices still need room: 16 on their busiest day in the month to
/// 13-12-2026, 4.5 on an average one.
const EMAILS_PER_DAY: usize = 70;

/// Each deletion lists and empties an R2 prefix. Without a ceiling the first
/// day in delete mode would do a few hundred of them on one shared CPU.
const DELETES_PER_DAY: usize = 50;

const STARTUP_GRACE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Count,
    Warn,
    Delete,
}

impl Mode {
    /// Anything unknown is `Count`: a typo in the secret must not delete.
    pub fn parse(s: &str) -> Mode {
        match s.trim().to_ascii_lowercase().as_str() {
            "warn" => Mode::Warn,
            "delete" => Mode::Delete,
            _ => Mode::Count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// Used again after its warning: the warning is withdrawn and the three
    /// months start over.
    Rearm,
    Warn {
        delete_on: OffsetDateTime,
    },
    Delete,
}

/// What to do with one account. `in_force` is the day the rule came in
/// (`dormant_effective_on`), or `None` while it is off.
pub fn decide(
    now: OffsetDateTime,
    last_use: OffsetDateTime,
    warned_at: Option<OffsetDateTime>,
    in_force: Option<OffsetDateTime>,
) -> Action {
    if let Some(warned_at) = warned_at {
        if last_use > warned_at {
            return Action::Rearm;
        }
    }
    let Some(in_force) = in_force else {
        return Action::Nothing;
    };
    match warned_at {
        None if now - last_use >= WARN_AFTER && now >= in_force - NOTICE => Action::Warn {
            delete_on: deletion_day(last_use, now, in_force),
        },
        Some(warned_at) if now >= deletion_day(last_use, warned_at, in_force) => Action::Delete,
        _ => Action::Nothing,
    }
}

/// Three months after the last use, but never less than a month after the
/// warning, nor before the rule applies.
pub fn deletion_day(
    last_use: OffsetDateTime,
    warned_at: OffsetDateTime,
    in_force: OffsetDateTime,
) -> OffsetDateTime {
    (last_use + DELETE_AFTER)
        .max(warned_at + NOTICE)
        .max(in_force)
}

/// `YYYY-MM-DD` to midnight UTC. Anything else is the rule switched off.
pub fn parse_effective_on(s: &str) -> Option<OffsetDateTime> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    time::Date::parse(s, time::macros::format_description!("[year]-[month]-[day]"))
        .ok()
        .map(|d| d.midnight().assume_utc())
}

#[derive(Debug, Default)]
pub struct Summary {
    pub past_two_months: usize,
    pub past_three_months: usize,
    pub rearmed: usize,
    pub warned: usize,
    pub deleted: usize,
    /// What `count` (or the daily ceilings) held back.
    pub would_warn: usize,
    pub would_delete: usize,
    pub announced: usize,
}

pub fn spawn(state: CloudState) {
    tokio::spawn(async move {
        // Once after boot, then daily: see the note in `abandoned::spawn`.
        tokio::time::sleep(STARTUP_GRACE).await;
        let mut tick = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
        tick.tick().await;
        loop {
            match sweep(&state).await {
                // Warn, not info: production logs from warn up, and this one
                // line a day is how the rule is watched before it acts.
                Ok(s) => tracing::warn!(
                    past_two_months = s.past_two_months,
                    past_three_months = s.past_three_months,
                    rearmed = s.rearmed,
                    warned = s.warned,
                    deleted = s.deleted,
                    would_warn = s.would_warn,
                    would_delete = s.would_delete,
                    announced = s.announced,
                    "dormant accounts: swept"
                ),
                Err(e) => {
                    tracing::warn!(error = %e, "dormant accounts: sweep failed");
                    incidents::record(Incident::Delete, "dormant accounts: sweep failed");
                }
            }
            tick.tick().await;
        }
    });
}

/// The newest sign of life of every Free account with no paid plan running,
/// with the dates of its warning and of its announcement. `only` narrows it to
/// one account, to look again right before deleting it.
const CANDIDATES_SQL: &str = r#"
WITH signs AS (
    SELECT user_id, max(occurred_at) AS t FROM product_events
     WHERE name = 'active.day' GROUP BY 1
    UNION ALL SELECT user_id, max(last_seen_at) FROM devices GROUP BY 1
    UNION ALL SELECT user_id, max(at) FROM sync_log GROUP BY 1
    UNION ALL SELECT user_id, ((max(day) + 1)::timestamp AT TIME ZONE 'Europe/Madrid')
                FROM sync_log_daily GROUP BY 1
    UNION ALL SELECT s.user_id, max(v.created_at)
                FROM save_versions v JOIN saves s ON s.id = v.save_id GROUP BY 1
    UNION ALL SELECT id, last_sign_in_at FROM auth.users
),
last_use AS (SELECT user_id, max(t) AS t FROM signs GROUP BY 1)
SELECT p.user_id, p.email, GREATEST(p.created_at, l.t) AS last_use,
       w.sent_at AS warned_at, a.sent_at AS announced_at, p.created_at
  FROM profiles p
  LEFT JOIN last_use l ON l.user_id = p.user_id
  LEFT JOIN email_notices w ON w.user_id = p.user_id AND w.kind = 'dormant_warning' AND w.scope = ''
  LEFT JOIN email_notices a ON a.user_id = p.user_id AND a.kind = 'dormant_policy' AND a.scope = ''
 WHERE p.deleted_at IS NULL
   AND p.plan = 'free'
   AND NOT EXISTS (SELECT 1 FROM subscriptions s
                    WHERE s.user_id = p.user_id
                      AND s.status IN ('active', 'grace', 'past_due', 'on_trial'))
   AND ($1::uuid IS NULL OR p.user_id = $1)
"#;

type Candidate = (
    Uuid,
    String,
    OffsetDateTime,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    OffsetDateTime,
);

async fn candidates(pool: &PgPool, only: Option<Uuid>) -> Result<Vec<Candidate>, sqlx::Error> {
    sqlx::query_as(CANDIDATES_SQL)
        .bind(only)
        .fetch_all(pool)
        .await
}

pub async fn sweep(state: &CloudState) -> Result<Summary, sqlx::Error> {
    let Some(cfg) = state.config.cloud.as_ref() else {
        return Ok(Summary::default());
    };
    let mode = Mode::parse(&cfg.dormant_mode);
    let effective_on = parse_effective_on(&cfg.dormant_effective_on);
    let now = OffsetDateTime::now_utc();
    let mailer = email::is_configured(&cfg.email).then_some(&cfg.email);
    let mut emails_left = EMAILS_PER_DAY;
    let mut deletes_left = DELETES_PER_DAY;
    let mut s = Summary::default();
    let mut unannounced = Vec::new();

    for (user_id, to, last_use, warned_at, announced_at, created_at) in
        candidates(&state.pool, None).await?
    {
        if now - last_use >= WARN_AFTER {
            s.past_two_months += 1;
        }
        if now - last_use >= DELETE_AFTER {
            s.past_three_months += 1;
        }
        let opened_before = effective_on.is_some_and(|e| created_at < e);
        if opened_before && now - last_use < WARN_AFTER && announced_at.is_none() && !to.is_empty()
        {
            unannounced.push((user_id, to.clone()));
        }
        let in_force = effective_on;
        match decide(now, last_use, warned_at, in_force) {
            Action::Nothing => {}
            Action::Rearm if mode == Mode::Count => {}
            Action::Rearm => {
                notices::clear(&state.pool, user_id, Kind::DormantWarning, "").await?;
                s.rearmed += 1;
            }
            Action::Warn { delete_on } => {
                let Some(mailer) = mailer.filter(|_| mode != Mode::Count && emails_left > 0) else {
                    s.would_warn += 1;
                    continue;
                };
                if to.is_empty() {
                    continue;
                }
                emails_left -= 1;
                let since = effective_on.unwrap_or(now);
                if warn(state, mailer, user_id, &to, last_use, delete_on, since).await {
                    s.warned += 1;
                }
            }
            Action::Delete => {
                if mode != Mode::Delete || deletes_left == 0 {
                    s.would_delete += 1;
                    continue;
                }
                deletes_left -= 1;
                if delete(state, user_id, in_force).await {
                    s.deleted += 1;
                }
            }
        }
    }

    if cfg.dormant_announce && mode != Mode::Count {
        if let (Some(mailer), Some(effective_on)) = (mailer, effective_on) {
            unannounced.truncate(emails_left);
            s.announced = announce(state, mailer, effective_on, unannounced).await?;
        }
    }
    Ok(s)
}

/// Claim, send, and give the claim back if the send failed, so tomorrow tries
/// again. Any trouble answers `false` and sends nothing.
async fn warn(
    state: &CloudState,
    mailer: &EmailConfig,
    user_id: Uuid,
    to: &str,
    last_use: OffsetDateTime,
    delete_on: OffsetDateTime,
    since: OffsetDateTime,
) -> bool {
    match notices::claim(&state.pool, user_id, Kind::DormantWarning, "").await {
        Ok(true) => {}
        Ok(false) => return false,
        Err(e) => {
            tracing::warn!(%user_id, error = %e, "dormant accounts: warning claim failed");
            return false;
        }
    }
    let held: Result<(i64, i64, i64), sqlx::Error> = sqlx::query_as(
        "SELECT (SELECT count(*) FROM saves WHERE user_id = $1),
                (SELECT count(*) FROM save_versions v JOIN saves s ON s.id = v.save_id
                  WHERE s.user_id = $1 AND v.deleted_at IS NULL),
                COALESCE((SELECT storage_bytes FROM profiles WHERE user_id = $1), 0)",
    )
    .bind(user_id)
    .fetch_one(&state.pool)
    .await;
    let sent = match held {
        Ok((games, versions, size)) => {
            email::send_dormant_warning(
                mailer,
                to,
                &crate::cloud::notify::fmt_day(last_use),
                &crate::cloud::notify::fmt_day(delete_on),
                &crate::cloud::notify::fmt_day(since),
                games,
                versions,
                size,
            )
            .await
        }
        Err(e) => Err(e.into()),
    };
    match sent {
        Ok(true) => true,
        Ok(false) => false,
        Err(e) => {
            tracing::warn!(%user_id, error = %e, "dormant accounts: warning email failed");
            let _ = notices::clear(&state.pool, user_id, Kind::DormantWarning, "").await;
            false
        }
    }
}

/// Look once more, then empty the account and remove its login.
async fn delete(state: &CloudState, user_id: Uuid, in_force: Option<OffsetDateTime>) -> bool {
    // The list is minutes old by now. Somebody opening Hoard in between keeps
    // the account: they did exactly what the email asked.
    let fresh = match candidates(&state.pool, Some(user_id)).await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!(%user_id, error = %e, "dormant accounts: recheck failed");
            return false;
        }
    };
    let Some((_, _, fresh_use, fresh_warned, _, _)) = fresh.into_iter().next() else {
        return false;
    };
    let now = OffsetDateTime::now_utc();
    if decide(now, fresh_use, fresh_warned, in_force) != Action::Delete {
        return false;
    }

    if let Err(e) = crate::cloud::account_purge::purge_account(state, user_id).await {
        tracing::warn!(%user_id, error = %e, "dormant accounts: delete failed");
        incidents::record(Incident::Delete, "dormant accounts: delete failed");
        return false;
    }
    let cloud = state.config.cloud.as_ref();
    if let Some(c) = cloud.filter(|c| !c.supabase_service_role_key.is_empty()) {
        if let Err(e) = crate::cloud::supabase_admin::delete_user(
            &c.supabase_url,
            &c.supabase_service_role_key,
            user_id,
        )
        .await
        {
            // The saves are gone already; a login left behind only means that
            // signing in again starts from an empty account.
            tracing::warn!(%user_id, error = %e, "dormant accounts: login delete failed");
            incidents::record(Incident::Delete, "dormant accounts: login delete failed");
        }
    }
    true
}

/// The rule, to the Free accounts in use that have not heard of it. The ones
/// two months gone hear of it in their warning instead, and paid plans get no
/// notices at all: the rule never touches them.
async fn announce(
    state: &CloudState,
    mailer: &EmailConfig,
    effective_on: OffsetDateTime,
    rows: Vec<(Uuid, String)>,
) -> Result<usize, sqlx::Error> {
    let day = crate::cloud::notify::fmt_day(effective_on);
    let mut sent = 0;
    for (user_id, to) in rows {
        if !notices::claim(&state.pool, user_id, Kind::DormantPolicy, "").await? {
            continue;
        }
        match email::send_dormant_policy(mailer, &to, &day).await {
            Ok(true) => sent += 1,
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(%user_id, error = %e, "dormant accounts: announcement failed");
                notices::clear(&state.pool, user_id, Kind::DormantPolicy, "").await?;
            }
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    const IN_FORCE: OffsetDateTime = datetime!(2027-01-20 0:00 UTC);

    fn days(n: i64) -> time::Duration {
        time::Duration::days(n)
    }

    #[test]
    fn nothing_happens_while_the_rule_is_off() {
        let now = datetime!(2027-06-01 0:00 UTC);
        assert_eq!(decide(now, now - days(400), None, None), Action::Nothing);
    }

    #[test]
    fn two_months_warns_for_the_day_three_months_land() {
        let now = datetime!(2027-03-01 0:00 UTC);
        let last = now - days(60);
        assert_eq!(
            decide(now, last, None, Some(IN_FORCE)),
            Action::Warn {
                delete_on: last + days(90)
            }
        );
        assert_eq!(
            decide(now, now - days(59), None, Some(IN_FORCE)),
            Action::Nothing
        );
    }

    /// The first run finds accounts long past three months. Each still gets its
    /// month from the day it is told, and none goes before the rule applies.
    #[test]
    fn a_long_gone_account_still_gets_its_month() {
        let now = IN_FORCE - days(30);
        assert_eq!(
            decide(now, now - days(150), None, Some(IN_FORCE)),
            Action::Warn {
                delete_on: IN_FORCE
            }
        );
        let later = datetime!(2027-02-10 0:00 UTC);
        assert_eq!(
            decide(later, later - days(150), None, Some(IN_FORCE)),
            Action::Warn {
                delete_on: later + days(30)
            }
        );
    }

    #[test]
    fn no_warning_goes_out_more_than_a_month_before_the_rule() {
        let now = IN_FORCE - days(31);
        assert_eq!(
            decide(now, now - days(200), None, Some(IN_FORCE)),
            Action::Nothing
        );
        let now = IN_FORCE - days(30);
        assert!(matches!(
            decide(now, now - days(200), None, Some(IN_FORCE)),
            Action::Warn { .. }
        ));
    }

    #[test]
    fn the_day_comes_and_the_account_goes() {
        let warned = datetime!(2027-03-01 0:00 UTC);
        let last = warned - days(60);
        assert_eq!(
            decide(warned + days(29), last, Some(warned), Some(IN_FORCE)),
            Action::Nothing
        );
        assert_eq!(
            decide(warned + days(30), last, Some(warned), Some(IN_FORCE)),
            Action::Delete
        );
    }

    #[test]
    fn any_use_after_the_warning_calls_it_off() {
        let warned = datetime!(2027-03-01 0:00 UTC);
        let back = warned + days(10);
        assert_eq!(
            decide(warned + days(40), back, Some(warned), Some(IN_FORCE)),
            Action::Rearm
        );
        // Even with the rule switched off again: the warning was a promise.
        assert_eq!(
            decide(warned + days(40), back, Some(warned), None),
            Action::Rearm
        );
    }

    /// Switching the rule off after warnings went out stops every deletion.
    #[test]
    fn a_warned_account_is_safe_once_the_rule_is_off() {
        let warned = datetime!(2027-03-01 0:00 UTC);
        assert_eq!(
            decide(warned + days(90), warned - days(60), Some(warned), None),
            Action::Nothing
        );
    }

    /// The rule in force from the first day: everyone past two months is
    /// warned that day, and each is deleted a month after its own email.
    #[test]
    fn the_first_day_warns_the_backlog_for_a_month_later() {
        let today = datetime!(2026-12-15 9:00 UTC);
        let in_force = Some(datetime!(2026-12-15 0:00 UTC));
        for idle in [60, 75, 89, 90, 200] {
            assert_eq!(
                decide(today, today - days(idle), None, in_force),
                Action::Warn {
                    delete_on: today + days(30)
                },
                "{idle} days idle"
            );
        }
        let warned = today + days(3);
        let last = today - days(200);
        assert_eq!(
            decide(warned + days(29), last, Some(warned), in_force),
            Action::Nothing
        );
        assert_eq!(
            decide(warned + days(30), last, Some(warned), in_force),
            Action::Delete
        );
    }

    #[test]
    fn unknown_modes_only_count() {
        assert_eq!(Mode::parse("delete"), Mode::Delete);
        assert_eq!(Mode::parse(" Warn "), Mode::Warn);
        assert_eq!(Mode::parse("delte"), Mode::Count);
        assert_eq!(Mode::parse(""), Mode::Count);
    }

    #[test]
    fn the_date_is_a_plain_day() {
        assert_eq!(parse_effective_on("2027-01-20"), Some(IN_FORCE));
        assert_eq!(parse_effective_on(""), None);
        assert_eq!(parse_effective_on("20/01/2027"), None);
    }

    /// Arrives as secrets, through figment's environment provider: a value it
    /// reshaped would keep the server from booting.
    #[test]
    fn the_knobs_parse_from_the_environment() {
        use figment::{providers::Env, Figment};

        std::env::set_var("HOARDTESTDORMANT__CLOUD__DORMANT_MODE", "warn");
        std::env::set_var(
            "HOARDTESTDORMANT__CLOUD__DORMANT_EFFECTIVE_ON",
            "2027-01-20",
        );
        std::env::set_var("HOARDTESTDORMANT__CLOUD__DORMANT_ANNOUNCE", "true");
        #[derive(serde::Deserialize)]
        struct Root {
            cloud: crate::config::CloudConfig,
        }
        let root: Root = Figment::new()
            .merge(Env::prefixed("HOARDTESTDORMANT__").split("__"))
            .extract()
            .expect("config parses");
        assert_eq!(Mode::parse(&root.cloud.dormant_mode), Mode::Warn);
        assert_eq!(
            parse_effective_on(&root.cloud.dormant_effective_on),
            Some(IN_FORCE)
        );
        assert!(root.cloud.dormant_announce);
    }
}
