use anyhow::{Context, Result};
use figment::{
    providers::{Env, Format, Toml},
    Figment,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub server: ServerConfig,
    pub storage: StorageConfig,
    pub database: DatabaseConfig,
    pub auth: AuthConfig,
    pub retention: RetentionConfig,
    pub logging: LoggingConfig,
    /// Browser panel served by this same binary. Self-hosted only; the cloud
    /// router never mounts it.
    #[serde(default)]
    pub panel: PanelConfig,
    /// Cloud mode configuration. Required when `database.backend = "postgres"`.
    /// Ignored in self-hosted mode.
    #[serde(default)]
    pub cloud: Option<CloudConfig>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub public_url: String,
    /// When true (default), admins can trigger a self-upgrade remotely via
    /// `POST /v1/admin/upgrade`. The request only drops a marker file in
    /// `data_dir`; a root systemd oneshot does the privileged work (ADR
    /// 0017). Set to false to disable the remote path entirely.
    #[serde(default = "default_allow_remote_upgrade")]
    pub allow_remote_upgrade: bool,
    /// Per-IP request rate limiting. On by default; tune or disable via the
    /// `[server.rate_limit]` table. This is an in-process safety net (cheap
    /// brute-force / accidental-loop protection); production deployments should
    /// still rate-limit at the reverse proxy.
    #[serde(default)]
    pub rate_limit: RateLimitConfig,
    /// Which peers are allowed to tell the server who the client is, meaning
    /// whose `X-Forwarded-For` we believe. Addresses, CIDRs, or the shorthands
    /// `loopback` / `private` / `any`; see
    /// [`crate::clientip::TrustedProxies::parse`].
    ///
    /// Defaults to `loopback`, which covers the usual single-box shape (nginx
    /// or Caddy on the same host proxying to `127.0.0.1:12421`) and nothing
    /// else. A proxy that reaches the server from another address (a container
    /// on a Docker network, a box elsewhere on the LAN) has to be
    /// named here, or its clients all count as one.
    ///
    /// It is not a nicety: the panel's login throttle counts wrong passwords
    /// per client address, so believing an unvouched header let a direct caller
    /// rotate it and never hit the limit at all. The per-IP rate limit keys the
    /// same way unless `rate_limit.client_ip_header` is set.
    #[serde(default = "default_trusted_proxies")]
    pub trusted_proxies: Vec<String>,
}

fn default_trusted_proxies() -> Vec<String> {
    vec!["loopback".to_string()]
}

fn default_allow_remote_upgrade() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RateLimitConfig {
    /// Master switch. Defaults on.
    #[serde(default = "default_rate_limit_enabled")]
    pub enabled: bool,
    /// Sustained allowance in requests per second per client IP (one cell
    /// replenishes every `1/per_second` seconds). NOTE: this is our unit, not
    /// tower_governor's, whose builder method of the same name takes a period
    /// in seconds; `ratelimit::layer` does the conversion.
    #[serde(default = "default_rate_limit_per_second")]
    pub per_second: u64,
    /// Burst capacity: how many requests can arrive back-to-back before the
    /// sustained rate kicks in.
    #[serde(default = "default_rate_limit_burst")]
    pub burst: u32,
    /// Per-device cap on the cheap polling endpoints (`/v1/cloud/sync`,
    /// `/v1/devices`, `/v1/notifications`, `/v1/presence/heartbeat`), in
    /// sustained requests per minute per (user, device, endpoint). `0`
    /// disables the guard. Separate from the per-IP limit above: that one
    /// is loose enough (50/s on Fly) to let a whole re-sync burst through,
    /// which a single runaway poller also fits under.
    #[serde(default = "default_rate_limit_poll_per_minute")]
    pub poll_per_minute: u32,
    /// Burst capacity for the poll guard. Must absorb the legitimate spikes
    /// of the official client: app startup fires one `/v1/cloud/sync` per
    /// save being auto-restored (`hoard-agent::restore` fetches the
    /// manifest per game) on top of the login pull and feed kicks. The
    /// sustained rate above is what actually stops a hammering client,
    /// after the burst drains it converges to `poll_per_minute`.
    #[serde(default = "default_rate_limit_poll_burst")]
    pub poll_burst: u32,
    /// A header the proxy in front sets on every request, overwriting
    /// whatever the client sent, to key the per-IP limit on instead of
    /// `X-Forwarded-For`. `fly-client-ip` on Fly. Unset, the limit keys on
    /// `X-Forwarded-For` only from a peer in `trusted_proxies`, and on the
    /// peer itself otherwise; see [`crate::ratelimit::ClientKey`].
    #[serde(default)]
    pub client_ip_header: Option<String>,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: default_rate_limit_enabled(),
            per_second: default_rate_limit_per_second(),
            burst: default_rate_limit_burst(),
            poll_per_minute: default_rate_limit_poll_per_minute(),
            poll_burst: default_rate_limit_poll_burst(),
            client_ip_header: None,
        }
    }
}

fn default_rate_limit_enabled() -> bool {
    true
}
fn default_rate_limit_per_second() -> u64 {
    20
}
fn default_rate_limit_burst() -> u32 {
    60
}
fn default_rate_limit_poll_per_minute() -> u32 {
    10
}
fn default_rate_limit_poll_burst() -> u32 {
    60
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StorageConfig {
    pub data_dir: PathBuf,
    pub max_snapshot_size_mb: u64,
    pub upload_timeout_secs: u64,
    /// Max size in MiB of a single CAS blob upload request body. Payloads over
    /// this travel in parts so reverse proxies and WAFs with body caps or
    /// request buffering (like a 100 MB proxy cap or a 16 MB WAF buffer) do not
    /// choke, and a dropped connection retries only the failed part. `0`
    /// disables splitting. Defaults to 64 MiB.
    #[serde(default = "default_upload_part_size_mb")]
    pub upload_part_size_mb: u64,
    /// Where blob/chunk bytes live: local disk (`"local"`, the default and the
    /// zero-config upgrade path) or an S3-compatible bucket (`"s3"`, ADR 0020).
    /// The SQLite index, `tmp/` upload staging and the upgrade marker always
    /// stay on local disk regardless.
    #[serde(default)]
    pub backend: StorageBackend,
    /// S3 endpoint settings. Required when `backend = "s3"`, ignored otherwise.
    #[serde(default)]
    pub s3: Option<S3StorageConfig>,
}

fn default_upload_part_size_mb() -> u64 {
    64
}

impl StorageConfig {
    /// Advertised part cap in bytes, or `None` when part uploads are disabled.
    pub fn upload_part_bytes(&self) -> Option<u64> {
        (self.upload_part_size_mb > 0)
            .then(|| self.upload_part_size_mb.saturating_mul(1024 * 1024))
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum StorageBackend {
    #[default]
    Local,
    S3,
}

/// Self-hosted S3-compatible storage (MinIO, Backblaze B2, R2, Garage, Wasabi,
/// or `rclone serve s3` fronting Mega/Dropbox/Drive). Distinct from the
/// cloud-mode `[cloud.r2]` block; this is for a self-hosted server that wants
/// its blobs off local disk. Secrets can come from `HOARD__STORAGE__S3__*`.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct S3StorageConfig {
    /// Full endpoint URL, e.g. `http://localhost:9000` (MinIO) or
    /// `https://s3.us-west-002.backblazeb2.com`.
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub bucket: String,
    /// Some services ignore region; leave empty to default to `auto`.
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub access_key_id: String,
    #[serde(default)]
    pub secret_access_key: String,
    /// Optional prefix prepended to every object key (share one bucket across
    /// deployments). Empty by default.
    #[serde(default)]
    pub key_prefix: String,
    /// Path-style addressing (`endpoint/bucket/key`). Default true, because MinIO,
    /// Garage and `rclone serve s3` require it; leave true unless your provider
    /// mandates virtual-host style.
    #[serde(default = "default_force_path_style")]
    pub force_path_style: bool,
}

fn default_force_path_style() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DatabaseConfig {
    /// Connection URL. `sqlite://...` for self-hosted, `postgres://...` for cloud.
    pub url: String,
    pub max_connections: u32,
    /// Selects which backend the server boots into.
    /// Cloud routes (Supabase/R2/LS) only exist on `postgres`.
    #[serde(default = "default_backend")]
    pub backend: DbBackend,
}

fn default_backend() -> DbBackend {
    DbBackend::Sqlite
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DbBackend {
    Sqlite,
    Postgres,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthConfig {
    pub token_lifetime_days: u64,
    pub allow_registration: bool,
}

/// The web panel (`GET /panel`).
///
/// Off-by-config rather than off-by-default: a self-hoster who never opens a
/// browser still pays only three static routes, and the ones who do want it
/// shouldn't have to discover a config key first. Turning it off removes the
/// panel routes *and* the password login with them, which is the point: an
/// instance that only ever talks to the desktop app has no reason to expose a
/// second way in.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PanelConfig {
    #[serde(default = "default_panel_enabled")]
    pub enabled: bool,
    /// How long a browser session lasts before the cookie's token expires.
    /// Short by API standards (`auth.token_lifetime_days` defaults to a year)
    /// because a browser is a shared, long-lived, extension-infested place and
    /// this token is as powerful as the one in the desktop app.
    #[serde(default = "default_panel_session_days")]
    pub session_days: u64,
    /// How long the login door stays shut after too many wrong passwords, in
    /// seconds. Read through [`PanelConfig::login_throttle`], which enforces
    /// the floor. Never read this field directly.
    ///
    /// Ten by default, which is short for a login form and right for a box on
    /// your own network: long enough that an argon2id verify (19 MiB, tens of
    /// milliseconds a go) stops being a free CPU lever, short enough that
    /// fumbling your own password three times doesn't lock you out of your own
    /// server. Raise it towards a minute or more if the panel is exposed to the
    /// open internet, where what protects the account is the password, and a
    /// slow door buys it time.
    #[serde(default = "default_panel_login_throttle_secs")]
    pub login_throttle_secs: u64,
    /// A header naming the signed-in user, set by an authenticating reverse
    /// proxy (Authelia or Authentik in forward-auth mode, oauth2-proxy):
    /// `Remote-User`, `X-Forwarded-User` and the like. Unset, the default, is
    /// off. Read through [`PanelConfig::trusted_header`], which treats a blank
    /// value as unset.
    ///
    /// When set, `POST /panel/auth/proxy` trades it for an ordinary browser
    /// session, so the panel opens without a second password. It is believed
    /// only from a peer in `server.trusted_proxies`, and only when it names an
    /// account that already exists, unless [`Self::trusted_header_create_accounts`]
    /// is on. The endpoint sits under `/panel` so that the proxy rule guarding
    /// the pages guards it too, while `/v1/` stays free for device tokens.
    ///
    /// Anyone who reaches the server through a trusted proxy *without* passing
    /// its authentication can write this header, so the proxy has to set it on
    /// `/panel` and strip it everywhere else. See
    /// [`crate::routes::session::proxy_login`] for the refusals.
    #[serde(default)]
    pub trusted_header: Option<String>,
    /// Off: the header has to match the account name exactly. On, `ROOT` also
    /// finds `root` when no other account matches. Off by default because an
    /// identity provider that tells `Root` and `root` apart and lets people
    /// register would otherwise hand the second one this server's admin.
    #[serde(default)]
    pub trusted_header_ignore_case: bool,
    /// Create the account the first time the proxy names someone this server
    /// has never seen, without a password and without admin rights (unless
    /// [`Self::trusted_admin_group`] says otherwise). Off: who may use the
    /// server stays a decision made here, not one made by whoever the identity
    /// provider lets through.
    #[serde(default)]
    pub trusted_header_create_accounts: bool,
    /// A header listing the signed-in user's groups (`Remote-Groups`,
    /// `X-authentik-groups`, `X-Forwarded-Groups`). Only read together with
    /// [`Self::trusted_admin_group`].
    #[serde(default)]
    pub trusted_groups_header: Option<String>,
    /// With both this and the groups header set, being in this group is what
    /// makes someone an admin here: each header login promotes or demotes to
    /// match. A login that arrives without the groups header changes nothing,
    /// and the last admin is never demoted, the same as in the users tab.
    #[serde(default)]
    pub trusted_admin_group: Option<String>,
    /// Lifetime of a session that came from the header, in minutes. Unset, it
    /// lasts `session_days` like any other. Set, the panel renews it through
    /// the proxy whenever it runs out, so removing someone from the identity
    /// provider locks them out within this many minutes instead of days.
    #[serde(default)]
    pub trusted_header_session_minutes: Option<u64>,
    /// Off: the user and password form is gone (`/v1/auth/login` is not
    /// mounted), so the identity provider and pasted tokens are the only ways
    /// into the panel. Device tokens are not affected.
    #[serde(default = "default_panel_password_login")]
    pub password_login: bool,
    /// Where "Sign out" sends the browser after closing the panel session,
    /// typically the identity provider's own logout page. Unset, it just
    /// reloads the panel.
    #[serde(default)]
    pub logout_url: Option<String>,
    /// Sign in with an OpenID Connect provider directly, no proxy in front.
    #[serde(default)]
    pub oidc: OidcConfig,
}

/// `[panel.oidc]`: the panel's "Sign in with ..." button. Off until both
/// `issuer` and `client_id` are set. The redirect URI to register with the
/// provider is `server.public_url` + `/panel/auth/oidc/callback`.
///
/// The account options mirror the header login's, and mean the same things.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct OidcConfig {
    /// The provider's issuer URL, exactly as its discovery document states it.
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    /// Unset for a public client, which PKCE alone protects. Never serialized:
    /// a dumped config must not carry it.
    #[serde(default, skip_serializing)]
    pub client_secret: Option<String>,
    /// What the button says after "Sign in with". Defaults to the issuer's host.
    #[serde(default)]
    pub label: Option<String>,
    /// Scopes to ask for. `openid` is always added. Unset: `openid profile
    /// email`, and `groups` has to be added here for providers that gate the
    /// claim behind it (Authelia, Authentik).
    #[serde(default)]
    pub scopes: Vec<String>,
    /// The claim that names the account. `preferred_username` by default;
    /// `email` for providers that only know people by address.
    #[serde(default)]
    pub username_claim: Option<String>,
    #[serde(default)]
    pub ignore_case: bool,
    #[serde(default)]
    pub create_accounts: bool,
    /// With both set, membership of `admin_group` in this claim decides admin
    /// rights at each sign-in, as `trusted_admin_group` does for the header.
    #[serde(default)]
    pub groups_claim: Option<String>,
    #[serde(default)]
    pub admin_group: Option<String>,
}

impl OidcConfig {
    /// Issuer and client id, when this is switched on at all.
    pub fn enabled(&self) -> Option<(&str, &str)> {
        Some((non_blank(&self.issuer)?, non_blank(&self.client_id)?))
    }

    pub fn client_secret(&self) -> Option<&str> {
        non_blank(&self.client_secret)
    }

    pub fn username_claim(&self) -> &str {
        non_blank(&self.username_claim).unwrap_or("preferred_username")
    }

    pub fn admin_group(&self) -> Option<(&str, &str)> {
        Some((
            non_blank(&self.groups_claim)?,
            non_blank(&self.admin_group)?,
        ))
    }

    pub fn scopes(&self) -> String {
        let mut scopes: Vec<&str> = vec!["openid"];
        let asked: Vec<&str> = if self.scopes.is_empty() {
            vec!["profile", "email"]
        } else {
            self.scopes.iter().map(|s| s.trim()).collect()
        };
        for s in asked {
            if !s.is_empty() && !scopes.contains(&s) {
                scopes.push(s);
            }
        }
        scopes.join(" ")
    }

    pub fn label(&self) -> Option<String> {
        if let Some(l) = non_blank(&self.label) {
            return Some(l.to_string());
        }
        let issuer = non_blank(&self.issuer)?;
        let host = issuer.split("://").nth(1).unwrap_or(issuer);
        Some(host.split(['/', ':']).next().unwrap_or(host).to_string())
    }
}

/// Floor on [`PanelConfig::login_throttle_secs`]. There is no "off": with no
/// pause at all, each guess costs the server a full password hash and costs the
/// attacker one request, which is the wrong way round. Two seconds is small
/// enough to be invisible to a human who mistyped and large enough that the
/// hashing can't be used as a lever.
pub const MIN_LOGIN_THROTTLE_SECS: u64 = 2;

impl PanelConfig {
    /// The throttle window, with the floor applied. The one place the number is
    /// decided, so a config that asks for less can't leak past a caller that
    /// forgot to clamp.
    pub fn login_throttle(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.login_throttle_secs.max(MIN_LOGIN_THROTTLE_SECS))
    }

    /// True when the configured value was raised to the floor, so the caller logs
    /// it once at boot so the operator isn't left thinking their `1` took.
    pub fn login_throttle_was_raised(&self) -> bool {
        self.login_throttle_secs < MIN_LOGIN_THROTTLE_SECS
    }

    /// The configured header name, or `None` when header login is off. A blank
    /// value counts as off: `trusted_header = ""` is how a templated config
    /// says "not this one", not a request for a header with no name.
    pub fn trusted_header(&self) -> Option<&str> {
        non_blank(&self.trusted_header)
    }

    /// Groups header and admin group, only when both are set.
    pub fn trusted_admin_group(&self) -> Option<(&str, &str)> {
        Some((
            non_blank(&self.trusted_groups_header)?,
            non_blank(&self.trusted_admin_group)?,
        ))
    }

    /// Seconds a header session lasts. Five minutes at least: each renewal is
    /// a round trip through the proxy, and a lifetime shorter than a page load
    /// would spend more time renewing than working.
    pub fn header_session_secs(&self) -> i64 {
        match self.trusted_header_session_minutes {
            Some(m) => (m.max(5) * 60) as i64,
            None => self.session_secs(),
        }
    }

    pub fn session_secs(&self) -> i64 {
        (self.session_days.max(1) * 86_400) as i64
    }

    pub fn logout_url(&self) -> Option<&str> {
        non_blank(&self.logout_url)
    }
}

fn non_blank(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            enabled: default_panel_enabled(),
            session_days: default_panel_session_days(),
            login_throttle_secs: default_panel_login_throttle_secs(),
            trusted_header: None,
            trusted_header_ignore_case: false,
            trusted_header_create_accounts: false,
            trusted_groups_header: None,
            trusted_admin_group: None,
            trusted_header_session_minutes: None,
            password_login: default_panel_password_login(),
            logout_url: None,
            oidc: OidcConfig::default(),
        }
    }
}

fn default_panel_enabled() -> bool {
    true
}
fn default_panel_password_login() -> bool {
    true
}
fn default_panel_session_days() -> u64 {
    14
}
fn default_panel_login_throttle_secs() -> u64 {
    10
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RetentionConfig {
    pub trash_retention_days: u64,
    pub tmp_cleanup_hours: u64,
    /// Age-weighted snapshot pruning (ADR 0018, eje B). When true, the
    /// periodic cleanup thins old snapshots per the `data_saving` policy,
    /// soft-deleting the losers into `trash/` (recoverable, purged later by
    /// `trash_retention_days`). Defaults on. `#[serde(default)]` so existing
    /// configs without this key keep parsing.
    #[serde(default = "default_snapshot_pruning")]
    pub snapshot_pruning: bool,
    /// "Ahorro de datos" knob `k ∈ [0,1]`: higher keeps fewer snapshots.
    /// Maps onto concrete keep-counts via
    /// `RetentionPolicy::from_data_saving`. Default 0.3.
    #[serde(default = "default_data_saving")]
    pub data_saving: f64,
    /// The daily pass that sets every blob's refcount back to the references
    /// that exist and, a week after finding them, deletes the ones no version
    /// uses (`cleanup::repair_refcounts`). On unless turned off here.
    #[serde(default = "default_repair_refcounts")]
    pub repair_refcounts: bool,
}

fn default_repair_refcounts() -> bool {
    true
}

fn default_snapshot_pruning() -> bool {
    true
}

fn default_data_saving() -> f64 {
    0.3
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LoggingConfig {
    pub level: String,
    pub format: LogFormat,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Json,
    Pretty,
}

/// Cloud-mode configuration. Most fields can also come from env vars (and
/// usually do in production, since secrets shouldn't live in config files).
/// Figment merges `HOARD__CLOUD__*` over the TOML, so leaving these empty in
/// `config.toml` and exporting via env is the standard production path.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CloudConfig {
    /// JWKS URL for Supabase Auth, used to verify access tokens.
    /// Typical value: `https://<project>.supabase.co/auth/v1/.well-known/jwks.json`.
    #[serde(default)]
    pub supabase_jwks_url: String,
    /// Audience claim expected in JWTs. Supabase issues `authenticated` by
    /// default; override if you've changed it.
    #[serde(default = "default_aud")]
    pub supabase_audience: String,
    /// Optional issuer claim check. Empty = skip.
    #[serde(default)]
    pub supabase_issuer: String,
    /// Supabase project base URL (`https://<project>.supabase.co`). Only the
    /// device-pairing flow needs it: on approval the server calls the GoTrue
    /// admin API here to mint a fresh session for the CLI. Empty = the
    /// `POST /v1/cloud/device/*` endpoints refuse (feature off).
    /// From `HOARD__CLOUD__SUPABASE_URL`.
    #[serde(default)]
    pub supabase_url: String,
    /// Supabase **service-role** key. Privileged: used only server-side to
    /// mint device-pairing sessions (admin `generate_link` + `verify`). Never
    /// sent to clients. From `HOARD__CLOUD__SUPABASE_SERVICE_ROLE_KEY`.
    #[serde(default)]
    pub supabase_service_role_key: String,
    /// JWKS refresh interval (seconds). Defaults to one hour.
    #[serde(default = "default_jwks_refresh_secs")]
    pub jwks_refresh_secs: u64,
    #[serde(default)]
    pub r2: R2Config,
    /// New blobs go to a mounted folder instead of R2, and reads fall back to
    /// R2 for what isn't in it yet (`cloud::storage`). Off while `root` is
    /// empty. Fields from `HOARD__CLOUD__BLOB_DIR__*`.
    #[serde(default)]
    pub blob_dir: BlobDirConfig,
    /// Polar (Merchant of Record) billing configuration. Webhooks upsert
    /// into the `subscriptions` table keyed on the provider's subscription
    /// id. Fields usually come from `HOARD__CLOUD__POLAR__*`.
    #[serde(default)]
    pub polar: PolarConfig,
    /// Public-facing URL of the Hoard Cloud landing/checkout. Embedded in
    /// 402 responses so the client can offer an upgrade link.
    #[serde(default = "default_upgrade_url")]
    pub upgrade_url: String,
    /// Grace window (days) a user keeps their old, larger storage limit after
    /// dropping to a smaller tier whose size is below their current footprint.
    /// Nothing is purged during the window and `/v1/me` advertises the pending
    /// change. Defaults to 30. Cloud only; self-hosted has no quotas.
    #[serde(default = "default_storage_downgrade_grace_days")]
    pub storage_downgrade_grace_days: u64,
    /// Transactional email (account-export "your download is ready"). Optional:
    /// with no API key the export worker still runs and produces a downloadable
    /// ZIP surfaced in-app; it just skips the email leg.
    #[serde(default)]
    pub email: EmailConfig,
    /// Turn away a machine the account has never seen once the plan's device
    /// allowance is full. Off by default, and deliberately a knob rather than a
    /// deploy: the clients that explain the refusal have to be in people's
    /// hands before the server starts refusing, and only a flag lets the two
    /// happen on different days. The count is kept truthful either way.
    #[serde(default)]
    pub devices_enforce: bool,
    /// Let the daily bucket reconciliation delete what it finds: objects with
    /// no row, older than two days, that no pending upload names. Off by
    /// default, in which case it only counts. `HOARD__CLOUD__RECONCILE_DELETE`.
    #[serde(default)]
    pub reconcile_delete: bool,
    /// Refuse `cas_init` from clients that can't take conditional PUT links
    /// (see `R2Store::presign_put`). Until this is on, an old client still gets
    /// links that can overwrite a blob after its commit, and the reconcile
    /// sweep is all that catches it. Off by default: it goes on once the
    /// release that sends the capability is in people's hands.
    /// `HOARD__CLOUD__REQUIRE_CONDITIONAL_PUT`.
    #[serde(default)]
    pub require_conditional_put: bool,
    /// Let the daily catalogue sweep delete manifest entries no version points
    /// at. Off by default, in which case it only counts.
    /// `HOARD__CLOUD__CATALOG_GC_DELETE`.
    #[serde(default)]
    pub catalog_gc_delete: bool,
    /// What the unused-account sweep (`cloud/dormant.rs`) does: `count`, the
    /// default and anything it does not recognise, only logs; `warn` also
    /// emails the month's notice; `delete` also deletes.
    /// `HOARD__CLOUD__DORMANT_MODE`.
    #[serde(default)]
    pub dormant_mode: String,
    /// The day that rule came in, `YYYY-MM-DD`. Each warning still gives its
    /// account 30 days. Empty, the rule is off, whatever the mode says.
    /// `HOARD__CLOUD__DORMANT_EFFECTIVE_ON`.
    #[serde(default)]
    pub dormant_effective_on: String,
    /// Email the rule, once, to the Free accounts in use that were opened
    /// before `dormant_effective_on`, with what the day's warnings leave.
    /// `HOARD__CLOUD__DORMANT_ANNOUNCE`.
    #[serde(default)]
    pub dormant_announce: bool,
    /// Let a save start with the cap on automatic versions that the app which
    /// creates it asks for (0076). Off, saves are born with none, as before;
    /// the control in History and the caps people set by hand work either way.
    /// Off by default so that a deploy does not switch it on.
    /// `HOARD__CLOUD__SAVE_VERSION_CAP_DEFAULT`.
    #[serde(default)]
    pub save_version_cap_default: bool,
    /// Accounts whose new saves take the cap while `save_version_cap_default`
    /// is still off, as comma-separated user ids, so the default can be lived
    /// with on a few accounts before everyone gets it. Empty by default.
    /// `HOARD__CLOUD__SAVE_VERSION_CAP_USERS`.
    #[serde(default)]
    pub save_version_cap_users: String,
    /// Saves whose tracked folder is a game's install rather than its saves,
    /// as comma-separated save ids. A big push for one of them is turned away
    /// at `cas_init` before a single URL is minted; see `blocked_install` in
    /// `cloud/routes/saves.rs`. Empty by default. Kept out of `fly.toml`
    /// because the ids are users': set it with `fly secrets set
    /// HOARD__CLOUD__BLOCKED_SAVES=...`.
    #[serde(default)]
    pub blocked_saves: String,
    /// Blobs uploaded as zstd patches against an earlier blob of the account.
    /// Off until the app that decodes them is out; on, only for accounts whose
    /// devices are all at `patch_min_app_version` or later.
    #[serde(default)]
    pub blob_patch: bool,
    #[serde(default = "default_patch_min_app_version")]
    pub patch_min_app_version: String,
    /// At-rest zstd compression of content-addressed blobs (cost saver:
    /// R2 bills physical bytes, quota keeps charging raw bytes). Off by
    /// default; enable in dev first. Fields from `HOARD__CLOUD__COMPRESSION__*`.
    #[serde(default)]
    pub compression: CompressionConfig,
    /// Discord status channel: the server keeps one embed in a channel in step
    /// with its own health. Off unless both fields are set. Fields from
    /// `HOARD__CLOUD__DISCORD__*`.
    #[serde(default)]
    pub discord: DiscordConfig,
    /// Path of the file whose presence starts the server in maintenance mode
    /// (`cloud::maintenance`). Empty = never. On Fly it sits on the database
    /// volume, so it survives the restart that switches databases.
    #[serde(default)]
    pub maintenance_flag: String,
    /// Share of the machine's memory the server's own resident set may reach
    /// before the watchdog bounces it (`cloud::memwatch`). 0.94 while the
    /// process had the machine to itself; with Postgres beside it, the rest
    /// belongs to Postgres.
    #[serde(default = "default_memwatch_trip_fraction")]
    pub memwatch_trip_fraction: f64,
}

fn default_memwatch_trip_fraction() -> f64 {
    0.94
}

fn default_patch_min_app_version() -> String {
    "1.3.0".to_string()
}

/// Discord status-channel settings. Fields usually come from
/// `HOARD__CLOUD__DISCORD__*`; the token is a secret and belongs in the
/// deployment's secret store, never in a config file.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DiscordConfig {
    /// Bot token from the Discord Developer Portal. Empty = feature off.
    #[serde(default)]
    pub bot_token: String,
    /// Snowflake id of the channel to keep updated. 0 = feature off.
    ///
    /// A number and not a string on purpose: figment parses an all-digit
    /// environment value as an integer, so a `String` here would fail to
    /// deserialize from `HOARD__CLOUD__DISCORD__CHANNEL_ID` and the server
    /// would refuse to boot over a status-channel setting.
    #[serde(default)]
    pub channel_id: u64,
    /// Where Hoard-help arrivals are announced. 0 = not announced; the
    /// reports still land and the admin panel still shows them.
    #[serde(default)]
    pub feedback_channel_id: u64,
    /// Seconds between health updates. Floored at 15s by the task.
    #[serde(default = "default_discord_poll_secs")]
    pub poll_interval_secs: u64,
}

/// Hand-written rather than derived: a derived `Default` would leave
/// `poll_interval_secs` at 0, and `#[serde(default)]` on the parent field
/// takes that path whenever `[cloud.discord]` is absent, which is the common
/// case. The task floors it anyway, but a zero here would be a trap for the
/// next person who reads the struct and believes it.
impl Default for DiscordConfig {
    fn default() -> Self {
        Self {
            bot_token: String::new(),
            channel_id: 0,
            feedback_channel_id: 0,
            poll_interval_secs: default_discord_poll_secs(),
        }
    }
}

fn default_discord_poll_secs() -> u64 {
    60
}

/// Background blob-compression sweep settings. Purely server-side: clients
/// keep uploading raw bytes to presigned PUTs and keep receiving raw bytes
/// on download (compressed blobs are served through the decompressing
/// `/v1/cloud/blob/:token` proxy instead of a direct presigned GET).
/// Deliberately undocumented in the example config: it is internal storage
/// maintenance, not an operator feature; override via
/// `HOARD__CLOUD__COMPRESSION__*` env vars if ever needed.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompressionConfig {
    /// Master switch. On by default: steady state is "every blob older than
    /// `min_age_hours` is compressed".
    #[serde(default = "default_compression_enabled")]
    pub enabled: bool,
    /// Only compress blobs at least this old. New blobs are the ones a
    /// freshly-synced device is most likely to pull; leave them on the
    /// direct presigned path for a while.
    #[serde(default = "default_compression_min_age_hours")]
    pub min_age_hours: u64,
    /// Skip blobs that had a download URL minted within this window, so an
    /// in-flight direct GET can never race the object overwrite.
    #[serde(default = "default_compression_idle_hours")]
    pub idle_hours: u64,
    /// Blobs compressed per sweep tick.
    #[serde(default = "default_compression_batch")]
    pub batch: u32,
    /// Seconds between sweep ticks.
    #[serde(default = "default_compression_sweep_secs")]
    pub sweep_secs: u64,
    /// zstd level (1-21). 9 is a good size/CPU balance for a background job.
    #[serde(default = "default_compression_level")]
    pub level: i32,
}

impl Default for CompressionConfig {
    fn default() -> Self {
        Self {
            enabled: default_compression_enabled(),
            min_age_hours: default_compression_min_age_hours(),
            idle_hours: default_compression_idle_hours(),
            batch: default_compression_batch(),
            sweep_secs: default_compression_sweep_secs(),
            level: default_compression_level(),
        }
    }
}

fn default_compression_enabled() -> bool {
    true
}
fn default_compression_min_age_hours() -> u64 {
    72
}
fn default_compression_idle_hours() -> u64 {
    24
}
fn default_compression_batch() -> u32 {
    50
}
fn default_compression_sweep_secs() -> u64 {
    300
}
fn default_compression_level() -> i32 {
    9
}

/// Resend transactional-email settings. Fields usually come from
/// `HOARD__CLOUD__EMAIL__*`. Empty `api_key` disables email delivery.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct EmailConfig {
    /// Resend API key (`re_...`). Empty = email delivery disabled.
    #[serde(default)]
    pub api_key: String,
    /// From header, e.g. `Hoard <noreply@hoard.services>`. Required for sends.
    #[serde(default)]
    pub from: String,
}

fn default_aud() -> String {
    "authenticated".to_string()
}
fn default_jwks_refresh_secs() -> u64 {
    3600
}
/// The page that actually links to the hosted checkout. `/upgrade` never
/// existed on the site, and the deploy serves the SPA shell for unknown
/// paths, so the old default answered a 402 with a blank page.
pub fn default_upgrade_url() -> String {
    "https://hoard.services/pricing".to_string()
}
fn default_storage_downgrade_grace_days() -> u64 {
    30
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct BlobDirConfig {
    /// The folder as this process sees it (`/box` in the container).
    #[serde(default)]
    pub root: String,
    /// Base of the links clients get, like `https://box.hoard.services`. A
    /// hostname of its own, outside Cloudflare's proxy: see `cloud::blob_dir`.
    #[serde(default)]
    pub public_url: String,
    /// HMAC key for those links. Empty = derived from the R2 secret, as the
    /// blob proxy's is.
    #[serde(default)]
    pub signing_key: String,
}

impl CloudConfig {
    /// R2 is on when it has somewhere to point. The shipped TOML names a
    /// bucket, so the endpoint, which only the environment sets, decides.
    pub fn has_r2(&self) -> bool {
        !self.r2.endpoint.is_empty() && !self.r2.bucket.is_empty()
    }

    /// The secret the blob proxy's links are signed from. The R2 secret while
    /// there is one, so links already handed out keep verifying; the blob
    /// folder's key once R2 is gone.
    pub fn link_secret(&self) -> &str {
        if self.r2.secret_access_key.is_empty() {
            &self.blob_dir.signing_key
        } else {
            &self.r2.secret_access_key
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct R2Config {
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub access_key_id: String,
    #[serde(default)]
    pub secret_access_key: String,
    /// Default TTL for presigned URLs, in seconds. 1h is a sane default.
    #[serde(default = "default_presign_ttl")]
    pub presign_ttl_secs: u64,
}

fn default_presign_ttl() -> u64 {
    3600
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct PolarConfig {
    /// Organization access token (OAT). Used for server-initiated Polar API
    /// calls, specifically `POST /v1/checkouts/` to create a checkout
    /// session. Webhook verification itself only needs `webhook_secret`.
    #[serde(default)]
    pub access_token: String,
    /// Standard Webhooks signing secret (the `polar_whs_...` value). Used
    /// verbatim as the HMAC key; see `cloud::polar::verify_signature`.
    #[serde(default)]
    pub webhook_secret: String,
    /// Polar API base URL. Empty falls back to production
    /// (`https://api.polar.sh`); set to `https://sandbox-api.polar.sh` to
    /// test against the sandbox.
    #[serde(default)]
    pub base_url: String,
    /// Where Polar redirects the browser after a successful payment. Empty
    /// falls back to `https://hoard.services/account?upgraded=1`. Polar
    /// substitutes `{CHECKOUT_ID}` if present.
    #[serde(default)]
    pub success_url: String,
    /// Map Polar product UUID -> our plan tier and interval. Two products:
    /// Pro Monthly and Pro Yearly.
    #[serde(default)]
    pub products: Vec<PolarProduct>,
}

impl PolarConfig {
    /// Production base unless an explicit override is configured.
    pub fn base(&self) -> &str {
        if self.base_url.is_empty() {
            "https://api.polar.sh"
        } else {
            self.base_url.trim_end_matches('/')
        }
    }

    /// Success redirect, with a production-account fallback.
    pub fn success(&self) -> &str {
        if self.success_url.is_empty() {
            "https://hoard.services/account?upgraded=1"
        } else {
            &self.success_url
        }
    }

    /// Resolve our (plan, interval) pair → the Polar product UUID to buy.
    /// With storage tiers there are several Pro products per interval; this
    /// returns the smallest-storage one (the base, Pro x1) so callers that
    /// don't care about a tier get a deterministic default. Use
    /// `product_for_storage` to pick a specific tier.
    pub fn product_for(&self, plan: &str, interval: &str) -> Option<&str> {
        self.products
            .iter()
            .filter(|p| p.plan == plan && p.interval == interval)
            .min_by_key(|p| p.storage_gb.unwrap_or(0))
            .map(|p| p.product_id.as_str())
    }

    /// Resolve (plan, interval, storage_gb) → the exact tier's product UUID.
    /// `storage_gb == None` matches the base product (Pro x1).
    pub fn product_for_storage(
        &self,
        plan: &str,
        interval: &str,
        storage_gb: Option<u64>,
    ) -> Option<&str> {
        self.products
            .iter()
            .find(|p| p.plan == plan && p.interval == interval && p.storage_gb == storage_gb)
            .map(|p| p.product_id.as_str())
    }

    /// Storage size (bytes) sold by a given Polar product UUID. `None` if the
    /// product isn't configured or carries no `storage_gb` (treated as the
    /// plan default by `effective_storage_limit`).
    pub fn storage_bytes_for_product(&self, product_id: &str) -> Option<u64> {
        self.products
            .iter()
            .find(|p| p.product_id == product_id)
            .and_then(|p| p.storage_gb)
            .map(|gb| gb * 1024 * 1024 * 1024)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PolarProduct {
    pub product_id: String, // UUID
    pub plan: String,       // 'pro'
    pub interval: String,   // 'month' | 'year' | 'once' (a pass, see cloud::polar)
    /// Storage this tier grants, in GB (Pro x1 = 25, x2 = 50, …). Written to
    /// `profiles.storage_limit_bytes` by the webhook. `None`/omitted means the
    /// plan default (so an old single-tier config keeps working).
    #[serde(default)]
    pub storage_gb: Option<u64>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            let mut tried = vec![path.display().to_string()];
            if let Some(found) = Self::search_fallbacks(&mut tried) {
                return Self::load_from(&found);
            }
            anyhow::bail!(
                "Config file not found. Tried:\n  - {}\n\n\
                 Create one from the example, e.g.:\n    \
                 mkdir -p ~/.config/hoard && cp deploy/config.toml.example ~/.config/hoard/server.toml\n  \
                 or for a system-wide install:\n    \
                 sudo mkdir -p /etc/hoard && sudo cp deploy/config.toml.example /etc/hoard/config.toml",
                tried.join("\n  - ")
            );
        }
        Self::load_from(path)
    }

    fn load_from(path: &Path) -> Result<Self> {
        let config: Config = Figment::new()
            .merge(Toml::file(path))
            .merge(Env::prefixed("HOARD__").split("__"))
            .extract()
            .with_context(|| format!("Failed to parse config from {}", path.display()))?;

        config.validate()?;
        Ok(config)
    }

    /// Search the standard fallback locations for a config file. Used when
    /// the explicit `--config` path doesn't exist, letting users run
    /// `hoard-server` without sudo by dropping a config in their XDG config
    /// dir or the working directory.
    ///
    /// We deliberately use `server.toml` for the XDG path instead of
    /// `config.toml` because the CLI (`hoard-cli`) already uses
    /// `~/.config/hoard/config.toml` with a different schema, and sharing the
    /// filename would cause confusing parse errors when the server tries
    /// to read CLI credentials.
    ///
    /// Order, first-found wins:
    ///   1. `$XDG_CONFIG_HOME/hoard/server.toml`
    ///      (or `$HOME/.config/hoard/server.toml`)
    ///   2. `./hoard-server.toml` in the current working directory
    ///   3. `./server.toml` in the current working directory
    fn search_fallbacks(tried: &mut Vec<String>) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            candidates.push(PathBuf::from(xdg).join("hoard").join("server.toml"));
        } else if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home)
                    .join(".config")
                    .join("hoard")
                    .join("server.toml"),
            );
        }

        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("hoard-server.toml"));
            candidates.push(cwd.join("server.toml"));
        }

        for c in candidates {
            tried.push(c.display().to_string());
            if c.exists() {
                return Some(c);
            }
        }
        None
    }

    fn validate(&self) -> Result<()> {
        if self.server.port == 0 {
            anyhow::bail!("server.port must be > 0");
        }

        let valid_levels = ["trace", "debug", "info", "warn", "error"];
        if !valid_levels.contains(&self.logging.level.as_str()) {
            anyhow::bail!(
                "logging.level must be one of {:?}, got {:?}",
                valid_levels,
                self.logging.level
            );
        }

        match self.database.backend {
            DbBackend::Sqlite => {
                // Self-hosted: storage lives on disk under data_dir.
                if !self.storage.data_dir.exists() {
                    anyhow::bail!(
                        "storage.data_dir {:?} does not exist. Create it with: \
                         mkdir -p {}",
                        self.storage.data_dir,
                        self.storage.data_dir.display()
                    );
                }
                // Check write permission by attempting to create a temp file.
                // `data_dir` is still required for the s3 backend, since tmp
                // upload staging, the SQLite DB and the upgrade marker live here, so
                // this applies regardless of `storage.backend`.
                let probe = self.storage.data_dir.join(".hoard_write_probe");
                std::fs::write(&probe, b"").with_context(|| {
                    format!(
                        "storage.data_dir {:?} is not writable",
                        self.storage.data_dir
                    )
                })?;
                std::fs::remove_file(&probe).ok();

                // S3 blob backend (ADR 0020): validate config shape here; the
                // async reachability probe (bucket write+delete) runs at
                // startup in `store::build_store`.
                if self.storage.backend == StorageBackend::S3 {
                    #[cfg(not(feature = "s3-backend"))]
                    anyhow::bail!(
                        "storage.backend = \"s3\" requires building with --features s3-backend"
                    );
                    #[cfg(feature = "s3-backend")]
                    {
                        let s3 = self.storage.s3.as_ref().ok_or_else(|| {
                            anyhow::anyhow!(
                                "storage.backend = \"s3\" requires an [storage.s3] section in config"
                            )
                        })?;
                        if s3.endpoint.is_empty() || s3.bucket.is_empty() {
                            anyhow::bail!(
                                "storage.s3.endpoint and storage.s3.bucket are required for the s3 backend"
                            );
                        }
                    }
                }
            }
            DbBackend::Postgres => {
                // Cloud mode: storage is R2, not disk. data_dir may still be
                // present in the TOML (it's not optional in the schema) but
                // we don't require it to exist.
                #[cfg(not(feature = "cloud"))]
                anyhow::bail!(
                    "database.backend = \"postgres\" requires building with --features cloud"
                );
                #[cfg(feature = "cloud")]
                {
                    let cloud = self.cloud.as_ref().ok_or_else(|| {
                        anyhow::anyhow!(
                            "cloud mode requires [cloud] section in config (see deploy/config.cloud.toml.example)"
                        )
                    })?;
                    if cloud.supabase_jwks_url.is_empty() {
                        anyhow::bail!(
                            "cloud.supabase_jwks_url is required when database.backend = \"postgres\""
                        );
                    }
                    if !cloud.has_r2() && cloud.blob_dir.root.is_empty() {
                        anyhow::bail!(
                            "blobs need a home: cloud.r2 (bucket and endpoint) or cloud.blob_dir.root"
                        );
                    }
                    // Empty, every download link would be forgeable.
                    if cloud.link_secret().is_empty() {
                        anyhow::bail!(
                            "cloud.r2.secret_access_key or cloud.blob_dir.signing_key is required: download links are signed with it"
                        );
                    }
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// Hoard One's per-IP limit keys on `fly-client-ip`, and `fly.toml` is the
    /// only place in the repo that sets it. Without it the limit cannot tell
    /// clients apart behind Fly's proxy, and nothing fails: the server boots
    /// and serves, with one line in its log.
    #[test]
    fn hoard_one_keys_the_rate_limit_on_fly_client_ip() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/fly/fly.toml");
        let fly: toml::Table = std::fs::read_to_string(path)
            .expect("read deploy/fly/fly.toml")
            .parse()
            .expect("parse deploy/fly/fly.toml");
        let header = fly
            .get("env")
            .and_then(|env| env.get("HOARD__SERVER__RATE_LIMIT__CLIENT_IP_HEADER"))
            .and_then(|v| v.as_str());
        assert_eq!(header, Some("fly-client-ip"));
    }
}
