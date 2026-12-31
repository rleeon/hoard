//! The saves model in memory: the one built into the binary until the AI channel
//! (`crate::ai::channel`) installs a newer one.
//!
//! Downloading, verifying and pinning are the channel's job; this only holds the
//! model and swaps it. Up to 1.3.1 this module fetched `hoard_triage.bin` from the
//! latest release itself; those Hoards keep doing so, and the channel names its files
//! differently so they never pick up a model built for another schema.

use std::sync::{Arc, OnceLock, RwLock};

use super::model::TriageModel;

pub(crate) const EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../../data/hoard_triage.bin");

static ACTIVE_MODEL: OnceLock<RwLock<Arc<TriageModel>>> = OnceLock::new();

pub(crate) fn embedded_model() -> TriageModel {
    TriageModel::from_bytes(EMBEDDED_MODEL_BYTES)
        .expect("embedded hoard_triage.bin must parse cleanly")
}

/// The schema of the built-in model, read from its header.
pub(crate) fn built_in_schema() -> u32 {
    let b = EMBEDDED_MODEL_BYTES;
    u32::from_le_bytes([b[8], b[9], b[10], b[11]])
}

pub fn active_model() -> Arc<TriageModel> {
    let lock = ACTIVE_MODEL.get_or_init(|| RwLock::new(Arc::new(embedded_model())));
    lock.read()
        .map(|g| Arc::clone(&g))
        .unwrap_or_else(|e| Arc::clone(&e.into_inner()))
}

fn swap_active_model(model: Arc<TriageModel>) {
    let lock = ACTIVE_MODEL.get_or_init(|| RwLock::new(Arc::clone(&model)));
    if let Ok(mut guard) = lock.write() {
        *guard = model;
    }
}

/// Parses `bytes` as a saves model and makes it the active one.
pub fn reload_from_bytes(bytes: &[u8]) -> Result<u32, String> {
    let model = TriageModel::from_bytes(bytes)?;
    let build = model.build_id;
    swap_active_model(Arc::new(model));
    Ok(build)
}

pub fn active_build_id() -> u32 {
    active_model().build_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_model_parses_and_reloads() {
        let _switches = crate::ai::channel::switches_lock();
        let build = reload_from_bytes(EMBEDDED_MODEL_BYTES).expect("embedded model parses");
        assert_eq!(active_build_id(), build);
        assert!(reload_from_bytes(b"not a model").is_err());
        assert_eq!(
            active_build_id(),
            build,
            "a bad model leaves the active one in place"
        );
    }
}
