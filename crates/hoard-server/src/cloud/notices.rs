//! Who has already been told what.
//!
//! `maybe_purge` runs on every upload and the 402 comes back on every retry, so
//! the triggers fire far more often than anyone wants to hear from us. This is
//! the gate, and it has two settings.
//!
//! [`claim`] is once: it returns `true` to exactly one caller, by letting the
//! database decide through a primary-key conflict rather than a read-then-write
//! nobody can make atomic. Its mirror is [`clear`], called where the condition
//! stops being true; without that a notice fires once in a user's lifetime,
//! which is worse than firing too often.
//!
//! [`claim_periodic`] is once a day while something keeps happening. The purge
//! is the case for it: history is being deleted again today, and saying so once
//! and never again would be the wrong kind of quiet. The reader ends it with
//! [`mute_by_token`], the link in the email, and the mute lifts by itself once
//! the daily sweep ([`expire_stale`]) drops a row nothing has refreshed.

use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

/// The notices that keep state. `Kind::as_str` is stored verbatim, so these
/// strings are part of the schema: renaming one re-arms it for every user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Crossed the purge threshold and versions started disappearing.
    StoragePurgeStarted,
    /// Out of room; uploads are being rejected.
    StorageFull,
    /// The account's switch for the weekly repeat of [`Kind::StorageFull`].
    /// Muted means the reader asked for one email per time it happens. A kind
    /// of its own because the notice's row is deleted every time the account
    /// has room again, and the choice has to outlive that.
    StorageFullReminders,
    /// One save is over the per-game cap. Scoped to the save.
    SaveTooLarge,
    /// An archived save is near the end of its grace window. Scoped to the save.
    ArchiveExpiring,
    /// Every device slot on the plan is taken.
    DevicesFull,
    /// A pass's year is about to end. Scoped to `<pass>:<day>`, one per
    /// reminder day, so each of them goes out once.
    PassExpiring,
    /// A pass's year ended and its grace month is running. Same scoping.
    PassEnded,
    /// A machine joined the account. Scoped to its fingerprint and periodic,
    /// so a machine that is unlinked and comes back is news again.
    NewDevice,
    /// The account has gone two months unused and gets deleted at three.
    /// Cleared when it is used again, which is what calls the deletion off.
    DormantWarning,
    /// The rule that brings [`Kind::DormantWarning`], told once to the accounts
    /// in use when it came in. Never cleared: nobody hears of it twice.
    DormantPolicy,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::StoragePurgeStarted => "storage_purge_started",
            Kind::StorageFull => "storage_full",
            Kind::StorageFullReminders => "storage_full_reminders",
            Kind::SaveTooLarge => "save_too_large",
            Kind::ArchiveExpiring => "archive_expiring",
            Kind::DevicesFull => "devices_full",
            Kind::PassExpiring => "pass_expiring",
            Kind::PassEnded => "pass_ended",
            Kind::NewDevice => "new_device",
            Kind::DormantWarning => "dormant_warning",
            Kind::DormantPolicy => "dormant_policy",
        }
    }
}

/// Take the right to send `kind` to `user_id` about `scope`.
///
/// `true` means "you send it", and the row is already written before the
/// message leaves, so two concurrent uploads cannot both decide to send. A
/// caller whose send then fails is expected to [`clear`] the claim (see
/// `cloud::notify`): nothing was delivered, so there is nothing to duplicate,
/// and the next time the condition comes round the user gets another chance.
///
/// `scope` is a save id for the per-save notices and `""` for account-wide
/// ones. Errors are the caller's to swallow, not to propagate into a user
/// request: not knowing whether we already wrote is a reason to stay quiet.
pub async fn claim(
    pool: &PgPool,
    user_id: Uuid,
    kind: Kind,
    scope: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "INSERT INTO email_notices (user_id, kind, scope) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, kind, scope) DO NOTHING",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(scope)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Re-arm one notice, so the next time the condition comes back the user hears
/// about it. A no-op when it was never sent.
pub async fn clear(
    pool: &PgPool,
    user_id: Uuid,
    kind: Kind,
    scope: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM email_notices WHERE user_id = $1 AND kind = $2 AND scope = $3")
        .bind(user_id)
        .bind(kind.as_str())
        .bind(scope)
        .execute(pool)
        .await?;
    Ok(())
}

/// Re-arm a notice for every scope it was sent about. Used by the account-wide
/// conditions that unblock several games at once, like dropping back under the
/// storage threshold.
pub async fn clear_all_scopes(pool: &PgPool, user_id: Uuid, kind: Kind) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM email_notices WHERE user_id = $1 AND kind = $2")
        .bind(user_id)
        .bind(kind.as_str())
        .execute(pool)
        .await?;
    Ok(())
}

/// Forget everything said about one save. Called when the save is deleted, so
/// a re-added game with the same id starts from silence rather than inheriting
/// warnings about a folder that no longer exists.
pub async fn clear_scope(pool: &PgPool, scope: &str) -> Result<(), sqlx::Error> {
    if scope.is_empty() {
        return Ok(());
    }
    sqlx::query("DELETE FROM email_notices WHERE scope = $1")
        .bind(scope)
        .execute(pool)
        .await?;
    Ok(())
}

/// Take the right to send `kind` again, at most once per `cooldown`.
///
/// Returns the row's mute token when the caller should send, `None` when the
/// notice is muted or was sent too recently. Unlike [`claim`] the row is
/// refreshed rather than blocked, so the message repeats while the condition
/// does, which for the purge is the point: every pass deletes more history.
pub async fn claim_periodic(
    pool: &PgPool,
    user_id: Uuid,
    kind: Kind,
    scope: &str,
    cooldown: Duration,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO email_notices (user_id, kind, scope) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, kind, scope) DO UPDATE
            SET sent_at = now()
          WHERE email_notices.muted_at IS NULL
            AND email_notices.sent_at < now() - $4::interval
      RETURNING mute_token",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(scope)
    .bind(format!("{} seconds", cooldown.as_secs()))
    .fetch_optional(pool)
    .await
}

/// Silence the notice a mute link belongs to. Returns the kind it muted, or
/// `None` when the token is unknown or already muted, which is also what makes
/// the endpoint safe to call twice.
///
/// The token is the only thing the link carries: it identifies one row, never a
/// user, so a forwarded email cannot be used to learn whose account it was.
pub async fn mute_by_token(pool: &PgPool, token: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE email_notices SET muted_at = now()
          WHERE mute_token = $1 AND muted_at IS NULL
      RETURNING kind",
    )
    .bind(token)
    .fetch_optional(pool)
    .await
}

/// Drop periodic rows nothing has refreshed in `after`.
///
/// This is both halves of "it comes back when it stops": an account that has
/// not been purged in a fortnight loses its row, so the next purge is news
/// again, and a mute set during the last bad month expires with it instead of
/// being permanent.
pub async fn expire_stale(pool: &PgPool, kind: Kind, after: Duration) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "DELETE FROM email_notices
          WHERE kind = $1 AND sent_at < now() - $2::interval",
    )
    .bind(kind.as_str())
    .bind(format!("{} seconds", after.as_secs()))
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

/// The account-wide on/off row of a notice that is otherwise sent per scope.
pub struct Switch {
    pub muted: bool,
    pub mute_token: Uuid,
}

/// Read, creating it on first use, the row with an empty scope that stands for
/// the whole account. Muting it through its token silences `kind` for good:
/// [`expire_stale_scopes`] never drops it, unlike the per-scope rows beside it.
pub async fn account_switch(
    pool: &PgPool,
    user_id: Uuid,
    kind: Kind,
) -> Result<Switch, sqlx::Error> {
    // The no-op update is what makes RETURNING answer for an existing row too.
    let (muted, mute_token): (bool, Uuid) = sqlx::query_as(
        "INSERT INTO email_notices (user_id, kind, scope) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, kind, scope) DO UPDATE SET kind = EXCLUDED.kind
      RETURNING muted_at IS NOT NULL, mute_token",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(ACCOUNT)
    .fetch_one(pool)
    .await?;
    Ok(Switch { muted, mute_token })
}

/// What [`claim_storage_full`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageFullSend {
    /// Already told, and either the last email is under `every` old or the
    /// reader turned the reminders off.
    Quiet,
    /// Send, with the link that turns the reminders off.
    WithReminders(Uuid),
    /// Send, without that link: reminders are off, so this is the only email
    /// about this time the account ran out of room.
    Once,
}

/// Take the right to send the storage-full notice.
///
/// One time running out of room lasts from the first refused upload until
/// `notify::rearm_storage` sees the account back under its purge threshold and
/// deletes the notice's row. Inside it the email repeats every `every` while
/// uploads keep being refused, unless the reader followed the link in it, which
/// mutes [`Kind::StorageFullReminders`]: from then on each time gets its first
/// email and nothing after, this time and every later one.
pub async fn claim_storage_full(
    pool: &PgPool,
    user_id: Uuid,
    every: Duration,
) -> Result<StorageFullSend, sqlx::Error> {
    let switch = account_switch(pool, user_id, Kind::StorageFullReminders).await?;
    if switch.muted {
        return Ok(if claim(pool, user_id, Kind::StorageFull, ACCOUNT).await? {
            StorageFullSend::Once
        } else {
            StorageFullSend::Quiet
        });
    }
    Ok(
        match claim_periodic(pool, user_id, Kind::StorageFull, ACCOUNT, every).await? {
            Some(_) => StorageFullSend::WithReminders(switch.mute_token),
            None => StorageFullSend::Quiet,
        },
    )
}

/// [`expire_stale`] for a notice with an [`account_switch`]: drops the
/// per-scope rows and keeps the switch, so a mute outlives the sweep.
pub async fn expire_stale_scopes(
    pool: &PgPool,
    kind: Kind,
    after: Duration,
) -> Result<u64, sqlx::Error> {
    let res = sqlx::query(
        "DELETE FROM email_notices
          WHERE kind = $1 AND scope <> $3 AND sent_at < now() - $2::interval",
    )
    .bind(kind.as_str())
    .bind(format!("{} seconds", after.as_secs()))
    .bind(ACCOUNT)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

/// Stop the offers for Pro inside every service email, for whoever owns
/// `token`. The notices keep coming; only the pitch goes. `true` when this call
/// is what did it, `false` for an unknown token or one already opted out, so
/// the endpoint can answer both the same way.
///
/// The date, not a flag, is what gets stored: it is the evidence that the
/// refusal was honoured from that moment on.
pub async fn opt_out_of_offers(pool: &PgPool, token: Uuid) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE profiles SET offers_opt_out_at = now()
          WHERE offers_token = $1 AND offers_opt_out_at IS NULL",
    )
    .bind(token)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Account-wide notices carry no scope.
pub const ACCOUNT: &str = "";
