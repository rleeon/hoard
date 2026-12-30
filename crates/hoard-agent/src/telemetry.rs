//! The contradictions: where detection got it wrong and what the human did to
//! fix it.
//!
//! This is the data that teaches something. "Paths detected correctly" is where
//! there is no problem and is what generates the most volume; what fixes the
//! pipeline is the opposite case, and until now it only arrived when somebody
//! bothered to write in on Discord.
//!
//! There is no new plumbing: these are ordinary `tracing` events on a fixed
//! `target` ([`TELEMETRY_TARGET`]), so they travel through `logship` like
//! everything else, path redaction included, and get queried with a
//! `where target = ...`. That is why they are INFO rather than DEBUG: the
//! process filter (`info` in the service) would throw a DEBUG away before any
//! layer saw it.
//!
//! Four fields per event, which is what is needed: the verdict, the game, the
//! shape of the path, and, off the line and once per batch, the app version. And
//! nothing that identifies the person: `logship::redact` replaces the profile
//! segment before the line enters the channel.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use hoard_core::wire::TELEMETRY_TARGET;

/// Is this the first time this process has seen this contradiction?
///
/// The two that come from the engine, [`no_snapshots`] and [`rejected_root`],
/// repeat on every sweep: a folder pointed at the wrong place is still wrong ten
/// minutes later. Without this, one broken save puts a couple of thousand rows
/// into the 14 days of retention and turns the signal into the dump this module
/// exists not to be. Once per service start is exactly what is needed: the fact
/// is "this happens to this game", not how many times it was retried.
///
/// The other three are user actions and are not filtered: somebody repointing the
/// same game twice is information, not noise.
fn first_time(key: String) -> bool {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(Default::default)
        .lock()
        .map(|mut seen| seen.insert(key))
        .unwrap_or(true)
}

/// The user stopped tracking a path the pipeline had proposed.
pub fn untracked(slug: &str, path: &Path) {
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "untracked",
        slug = %slug,
        path = %path.display(),
        "telemetry: the user untracked this folder"
    );
    crate::ai_triage::observe_feedback("fb_untracked", slug, path);
}

/// The user repointed a save: from where, to where. It is the richest correction
/// there is, saying both what failed and what the right answer was.
pub fn repointed(slug: &str, from: &Path, to: &Path) {
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "repointed",
        slug = %slug,
        path = %from.display(),
        to = %to.display(),
        "telemetry: the user re-pointed this save"
    );
    crate::ai_triage::observe_feedback("fb_repointed_from", slug, from);
    crate::ai_triage::observe_feedback("fb_repointed_to", slug, to);
}

/// A save went to the folder its copies were taken from, one above or below the one
/// found for it. Not a correction by the user, so the AI is not taught from it.
pub(crate) fn level_settled(slug: &str, from: &Path, to: &Path) {
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "level_settled",
        slug = %slug,
        path = %from.display(),
        to = %to.display(),
        "telemetry: the copies of this save say it lives in another folder"
    );
}

/// The user pinned a game's folder by hand (`manual_paths`). It is the direct
/// contradiction of the heuristic: what it proposed was no good and there is a
/// right answer.
///
/// The folder goes in `to` rather than `path`, as in [`repointed`]: in both,
/// `path` is "from where" and `to` is "to where", and here what we know is the
/// destination. Putting it in `path` would make the panel draw it in the
/// bad-path column, the right data in the box that means the opposite, which is
/// worse than not having it.
pub fn manual_path(slug: &str, to: &Path) {
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "manual_path",
        slug = %slug,
        to = %to.display(),
        "telemetry: the user overrode detection for this game"
    );
    crate::ai_triage::observe_feedback("fb_manual_path", slug, to);
}

/// The user tracked a folder detection had not put forward for the game on
/// this machine. `suggested` is what it had offered instead, if anything: the
/// pair says both where the save really is and what detection got wrong.
/// Kept by the server for good, unlike the rest of the channel.
pub fn manual_added(slug: &str, to: &Path, suggested: Option<&Path>) {
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "manual_added",
        slug = %slug,
        to = %to.display(),
        path = %suggested.map(|p| p.display().to_string()).unwrap_or_default(),
        "telemetry: the user tracked a folder by hand"
    );
    crate::ai_triage::observe_feedback("fb_manual_added_to", slug, to);
    if let Some(sug) = suggested {
        crate::ai_triage::observe_feedback("fb_manual_added_sug", slug, sug);
    }
}

/// A tracked save that has never produced a snapshot and is still empty: almost
/// always the folder is not where the game saves. Once per run and save (see
/// [`first_time`]), since the engine retries it on every sweep.
pub fn no_snapshots(slug: &str, path: &Path) {
    if !first_time(format!("no_snapshots|{slug}|{}", path.display())) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "no_snapshots",
        slug = %slug,
        path = %path.display(),
        "telemetry: tracked folder has never produced a snapshot"
    );
    crate::ai_triage::observe_feedback("fb_no_snapshots", slug, path);
}

/// A root `junkdirs::dangerous_sync_root` refused, with the reason. Says what the
/// pipeline is proposing that it should not. Once per run and root, for the same
/// reason as [`no_snapshots`].
pub fn rejected_root(slug: &str, path: &Path, reason: &str) {
    if !first_time(format!("rejected_root|{slug}|{}", path.display())) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "rejected_root",
        slug = %slug,
        path = %path.display(),
        reason = %reason,
        "telemetry: refused an impossible sync root"
    );
    crate::ai_triage::observe_feedback("fb_rejected_root", slug, path);
}

/// An emulator's save root the walk found and refused: a container of one folder
/// per title, with no title inside it yet. Says which emulator, which is the
/// whole point, because the row is a line for the catalog to answer: a root that
/// never fills up usually means the template points at the wrong per-install
/// identifier (rpcs3's `00000001` profile is only the first one).
///
/// Once per run and root, for the same reason as [`no_snapshots`]: the walk runs
/// again every sweep and the root is still there.
pub fn emulator_root_skipped(emulator: &str, path: &Path) {
    if !first_time(format!("emulator_root|{emulator}|{}", path.display())) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "emulator_root_skipped",
        slug = %emulator,
        path = %path.display(),
        "telemetry: emulator save root has no title inside it"
    );
}

/// A game we found no cover art for, down every path we know.
///
/// The only verdict here that doesn't come from detection, and it lives in this
/// module for the same reasons the others do: same target, same dedupe, same
/// query. It is emitted by the desktop (`commands::covers`), not by the engine.
///
/// What makes the row actionable is the `slug`, which is the key of `covers.json`,
/// so a row that arrives is a line to fill in. `source` says why there is
/// nothing: `none` is a game that is neither on Steam nor in our index, nor
/// under its exact name in the Microsoft Store or GOG (fixed by adding it);
/// `steam` is one that *is* on Steam yet whose CDN served neither the vertical
/// capsule nor the header, which is rare enough to be worth telling apart;
/// `landscape` is a Steam game shown with its wide header squeezed into the
/// poster's frame, because no store has vertical art for it; `emulator` is an
/// emulator's title the index has neither an entry for nor its emulator's;
/// `emulator-logo` is one shown with its emulator's logo, the game's own art
/// still to add (as `emu-any-<title>`).
///
/// Once per process and game, and upstream only on a fresh verdict: the desktop
/// writes an on-disk marker that stops it asking again for 30 days. One row per
/// machine per month, at the very most.
pub fn no_cover(slug: &str, source: &str) {
    if !first_time(format!("no_cover|{slug}")) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "no_cover",
        slug = %slug,
        source = %source,
        "telemetry: no cover art for this game anywhere"
    );
}

/// A game we found no wide art for, the picture behind the whole window.
///
/// Same deal as [`no_cover`]: the `slug` is the key the index would take.
/// `source` says what the window showed instead: `screenshot` (one of the
/// game's store screenshots), `cover` (its cover, blurred) or `none` (only
/// the colour of its cover).
pub fn no_hero(slug: &str, source: &str) {
    if !first_time(format!("no_hero|{slug}")) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "no_hero",
        slug = %slug,
        source = %source,
        "telemetry: no wide art for this game"
    );
}

/// P1: for a slug with several candidate folders, which one led `found_paths`
/// and why. This is the answer to "why did it pick THIS folder?"; the breakdown
/// was already computed during ranking and died there. Once per process and
/// (slug, path): every tick would repeat an identical verdict.
pub fn ranked_choice(slug: &str, chosen: &Path, reason: &str) {
    if !first_time(format!("ranked_choice|{slug}|{}", chosen.display())) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "ranked_choice",
        slug = %slug,
        chosen = %chosen.display(),
        because = %reason,
        "telemetry: detection led with this folder"
    );
}

/// P9: an ALREADY-tracked folder looks like the game's own backup mirror, with
/// what looks like the real save sitting next to it. It repoints nothing, since
/// the warning is the whole act. Once per process and save, like
/// [`no_snapshots`].
pub fn tracked_mirror(slug: &str, save_id: &str, tracked: &Path, suggested: &Path) {
    if !first_time(format!("tracked_mirror|{save_id}|{}", tracked.display())) {
        return;
    }
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "tracked_mirror",
        slug = %slug,
        path = %tracked.display(),
        to = %suggested.display(),
        "telemetry: tracked folder looks like the game's own backup mirror"
    );
    crate::ai_triage::observe_feedback("fb_tracked_mirror_bad", slug, tracked);
    crate::ai_triage::observe_feedback("fb_tracked_mirror_good", slug, suggested);
}

/// Structured shadow-mode AI triage observation shipped on `TELEMETRY_TARGET`
/// only when `prefs.anonymous_telemetry` is enabled.
pub struct AiShadowRow<'a> {
    pub kind: &'a str,
    pub build: u32,
    pub schema: u32,
    pub slug: &'a str,
    pub canon: &'a str,
    pub os: u8,
    pub h_conf: &'a str,
    pub h_act: &'a str,
    pub h_src: &'a str,
    pub exact: bool,
    pub rank: u16,
    pub n_cand: u16,
    pub ai_dec: &'a str,
    pub agree: bool,
    pub p_txt: u16,
    pub p_route: u16,
    pub p_full: i32,
    pub guard: &'a str,
    pub files: u64,
    pub top_files: u64,
    pub subdirs: u64,
    pub bytes: u64,
    pub disk_v: &'a str,
}

pub fn ai_shadow(row: AiShadowRow<'_>) {
    // Uses `game` rather than `slug` so admin metrics queries grouped by
    // `fields->>'slug'` (`0074_admin_metrics_fast.sql`) are not filled with
    // non-game folders from the bounded root scan.
    tracing::info!(
        target: TELEMETRY_TARGET,
        verdict = "ai_shadow",
        kind = row.kind,
        build = row.build,
        schema = row.schema,
        game = row.slug,
        canon = row.canon,
        os = row.os,
        h_conf = row.h_conf,
        h_act = row.h_act,
        h_src = row.h_src,
        exact = row.exact,
        rank = row.rank,
        n_cand = row.n_cand,
        ai_dec = row.ai_dec,
        agree = row.agree,
        p_txt = row.p_txt,
        p_route = row.p_route,
        p_full = row.p_full,
        guard = row.guard,
        files = row.files,
        top_files = row.top_files,
        subdirs = row.subdirs,
        bytes = row.bytes,
        disk_v = row.disk_v,
        "telemetry: ai shadow"
    );
}

/// A product event (`hoard_core::product`), on its own target so the shipper
/// can keep it off a self-hosted server and Cloud can take it out of the log.
/// The properties travel as one JSON string; the server parses and cleans them,
/// and drops a name the app has no business sending. Nothing here checks the
/// telemetry switch: the shipper does, for every line.
pub fn event(event: hoard_core::product::ProductEvent, props: serde_json::Value) {
    let props = hoard_core::product::clean_props(&props);
    tracing::info!(
        target: hoard_core::wire::EVENT_TARGET,
        event = event.name(),
        props = %props,
        "event"
    );
}

/// An event named by a frontend. Only the names the app may send get past here
/// (`ProductEvent::from_app`); the rest is dropped without a word. Returns
/// whether it went out.
pub fn app_event(name: &str, props: serde_json::Value) -> bool {
    match hoard_core::product::ProductEvent::from_name(name).filter(|e| e.from_app()) {
        Some(e) => {
            event(e, props);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::first_time;

    #[test]
    fn a_frontend_can_only_name_app_events() {
        assert!(super::app_event("pricing.opened", serde_json::json!({})));
        assert!(!super::app_event(
            "subscription.started",
            serde_json::json!({})
        ));
        assert!(!super::app_event("pricing.Opened", serde_json::json!({})));
    }

    #[test]
    fn a_missing_cover_is_reported_once_per_run() {
        // The desktop asks for the cover on every Library repaint; without
        // this, opening and closing the tab would fill the table with the same
        // game over and over.
        assert!(super::first_time("no_cover|minecraft-java-edition".into()));
        assert!(!super::first_time("no_cover|minecraft-java-edition".into()));
    }

    #[test]
    fn the_engine_verdicts_only_count_once_per_run() {
        // The same misdirected save, sweep after sweep: one row, not a thousand.
        assert!(first_time("no_snapshots|furi|/x".into()));
        assert!(!first_time("no_snapshots|furi|/x".into()));
        // Another path for the same game is new data.
        assert!(first_time("no_snapshots|furi|/y".into()));
    }
}
