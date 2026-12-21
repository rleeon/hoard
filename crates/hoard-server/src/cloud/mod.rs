//! Cloud mode: Postgres + Supabase JWT + Cloudflare R2 + Polar billing.
//!
//! Entirely behind `--features cloud`. With the feature off, `hoard-server`
//! never sees this module and the self-hosted SQLite + bearer-token flow is
//! the only thing compiled.
//!
//! Layout:
//! - `state`: shared Axum state (Postgres pool, R2 client, JWKS cache,
//!   config snapshot).
//! - `db`: connect and run migrations against Supabase Postgres.
//! - `auth`: JWT validation middleware against Supabase JWKS.
//! - `r2`: small S3-compatible client wrapper for Cloudflare R2.
//! - `quota`: plan limits and the middleware that enforces them.
//! - `polar`: Polar (Merchant of Record) Standard-Webhooks verify and
//!   subscription state machine.
//! - `routes`: `/v1/cloud/...`, `/v1/me`, `/v1/webhooks/polar`.
//! - `run`: top-level `cloud::run(cfg)` invoked by `main` when
//!   `database.backend = "postgres"`.

pub mod abandoned;
pub mod abuse;
pub mod account_purge;
pub mod archive;
pub mod auth;
pub mod auth_mirror;
pub mod bandwidth;
pub mod blob_dir;
pub mod blob_refs;
pub mod catalog_gc;
pub mod compress;
pub mod db;
pub mod device_prune;
pub mod discord;
pub mod dormant;
pub mod email;
pub mod entitlements;
pub mod errors;
pub mod export;
pub mod feedback;
pub mod incidents;
pub mod integrity;
pub mod lapse;
pub mod loopguard;
pub mod maintenance;
pub mod memwatch;
pub mod notices;
pub mod notify;
pub mod patches;
pub mod plans;
pub mod polar;
pub mod pollguard;
pub mod product_events;
pub mod purge;
pub mod quota;
pub mod r2;
pub mod reconcile;
pub mod routes;
pub mod run;
pub mod state;
pub mod storage;
pub mod supabase_admin;
pub mod sync_log_rollup;
pub mod verify;

pub use run::run;
