//! Shared home for Hoard's local pure-Rust AI models.
//!
//! Each model lives in its own submodule and exposes a uniform validation,
//! hot-reload, enable-switch, and build-status surface for the signed update
//! channel (`channel.json`).

pub mod channel;
pub mod compress;
pub mod process;
pub(crate) mod report;
pub mod writer;
