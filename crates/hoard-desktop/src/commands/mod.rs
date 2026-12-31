//! Tauri `#[command]` handlers exposed to the frontend via `invoke()`.
//!
//! Each submodule groups commands by concern. The frontend never talks to
//! `hoard-agent` or `hoard-core` directly; it goes through these handlers,
//! which translate library errors into messages suitable for end users.

pub mod agent;
pub mod ai;
pub mod auth;
pub mod automatic;
pub mod catalog;
pub mod cloud;
pub mod cloud_feed;
pub mod cloud_pull;
pub mod covers;
pub mod devices;
pub mod emulators;
pub mod error;
pub mod feedback;
pub mod history;
pub mod hotkey;
pub mod keyboard;
pub mod launch;
pub mod library;
pub mod looks;
pub mod loopback;
pub mod misc;
pub mod playtime;
pub mod prefs;
pub mod selfhosted_events;
pub mod space;
pub mod supervisor;
pub mod updates;
pub mod window;
pub mod wrapple;
