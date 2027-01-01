//! Shared client-side logic for Hoard.
//!
//! This crate contains everything the CLI (`hoard-cli`) and the desktop app
//! (`hoard-desktop`) need in common: the HTTP API client, on-disk config and
//! state files, and the upload/download flows for snapshots.
//!
//! Higher-level features (game detection, process watching, scheduling) will
//! land here in later phases. Today the surface is intentionally small.

pub mod agent;
pub mod ai;
pub mod ai_triage;
pub mod anyps5;
pub mod api;
pub mod atomic_write;
pub mod backup;
mod bases;
pub mod catalog;
pub mod cloud_account;
pub mod cloud_auth;
pub mod cloud_live;
pub mod config;
pub mod correlation;
pub mod credentials;
mod delta;
pub mod detection;
pub mod device_slot;
pub mod doctor;
pub mod emulators;
pub mod feedback;
pub mod filegroup;
pub mod filerules;
mod hashcache;
pub mod install;
pub mod junkdirs;
pub mod keychain;
pub mod known_dirs;
pub mod launch;
pub mod launchers;
pub mod learned;
pub(crate) mod level;
pub mod library;
pub mod locks;
pub mod logship;
pub mod looks;
pub mod lutris;
pub mod manifest;
pub mod mirror;
pub mod names;
pub mod pathexpand;
pub mod places;
pub mod playtime;
pub mod playtime_catalog;
pub mod playtime_index;
pub mod prefs;
pub mod presence;
pub mod presets;
pub mod preview;
pub mod process_image;
pub mod proclist;
pub mod restore;
pub mod retrobat;
pub mod roots;
pub mod savefilter;
pub mod scoring;
pub mod serverclass;
pub mod session;
pub mod shortcuts;
pub mod space;
pub mod sse;
pub mod state;
pub mod steam;
pub mod steam_log;
pub mod steam_owner;
pub mod steam_saves;
pub mod supervisor;
pub mod telemetry;
pub mod update;
pub mod wine_prefixes;
pub mod wrappers;

pub use api::{ApiClient, ApiError};
pub use config::CliConfig;
pub use credentials::{Credentials, TokenStorage, UserSection};
pub use state::{CliState, SaveState};

#[cfg(test)]
pub(crate) mod test_lock {
    //! Single process-wide mutex guarding tests that mutate environment
    //! variables (`HOME`, `XDG_*`). Cargo runs tests in parallel by default,
    //! so two unrelated tests poking `HOME` in different threads will
    //! corrupt each other's view. Hold this lock for the entire body of
    //! any env-mutating test, and of any test that reads the real `HOME` and
    //! expects the code under test to see the same one: without it, a test
    //! pointing `HOME` at a temp dir in another thread can land in between.
    use std::sync::Mutex;
    pub(crate) static ENV: Mutex<()> = Mutex::new(());
}
