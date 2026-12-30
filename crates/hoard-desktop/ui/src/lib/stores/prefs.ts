/**
 * User preferences store.
 *
 * Mirrors the Rust `Prefs` struct. The store holds `null` until we've
 * round-tripped Rust on first load, components that depend on prefs should
 * check for `null` and render a sensible "loading" placeholder, not a
 * defaults-baked UI that would flicker.
 *
 * `update()` writes through to disk before resolving so the rest of the app
 * (and the tray's close-to-tray check, which reads on every window-close)
 * sees the new value immediately.
 */
import { writable, type Writable } from "svelte/store";

import * as api from "../api";
import type { Prefs } from "../api";

export const prefs: Writable<Prefs | null> = writable(null);

// ---- one at a time
// Every read and write of the file goes through here, in the order asked.
// A save sends the whole struct, built from what the store holds: two saves
// in flight at once (two switches pressed in a row) were built from the same
// copy, and the second put the first switch back. A read that left before a
// save and came back after it painted the old value over the new one, which
// is the switch going on, off and on again (Dec 2026).
let queue: Promise<unknown> = Promise.resolve();
function inTurn<T>(fn: () => Promise<T>): Promise<T> {
  const run = queue.then(fn, fn);
  queue = run.catch(() => {});
  return run;
}

/** A command that changes prefs on the other side and answers with all of
 *  them (`set_global_sync`, `set_sync_mode`...): run in turn with every other
 *  read and write, its answer stored before the next one starts. */
export function writePrefs(fn: () => Promise<Prefs>): Promise<Prefs> {
  return inTurn(async () => {
    const saved = await fn();
    prefs.set(saved);
    return saved;
  });
}

/** Pull prefs from disk. Call once at boot. Failures fall back to defaults
 * so the Settings page can still render, the user can hit "Save" to repair
 * the file if it was corrupt. */
/** A change made by a command that answers with something else (a
 *  notification switch, autostart): run in turn, then the file read again
 *  within the same turn. */
export function changePrefs<T>(fn: () => Promise<T>): Promise<T> {
  return inTurn(async () => {
    const out = await fn();
    await hydrateNow();
    return out;
  });
}

export function hydratePrefs(): Promise<void> {
  return inTurn(hydrateNow);
}

async function hydrateNow(): Promise<void> {
  try {
    const p = await api.getPrefs();
    prefs.set(p);
  } catch (e) {
    console.error("getPrefs failed:", e);
    // Pessimistic defaults so the rest of the UI keeps functioning.
    prefs.set({
      close_to_tray: true,
      system_titlebar: false,
      notify_on_success: false,
      notify_on_failure: true,
      notify_on_restore_success: false,
      notify_on_restore_failure: true,
      notify_on_game_activity: false,
      notify_on_update: true,
      notify_on_tracking: true,
      autostart: true,
      start_minimised: true,
      seen_tray_hint: false,
      anonymous_telemetry: true,
      ai_notice_seen: false,
      wrapple_telemetry: true,
      language: null,
      auto_restore: false,
      global_sync: false,
      manual_only: false,
      automatic_mode: false,
      automatic_scan_interval_secs: 300,
      automatic_backup_interval_secs: 3600,
      auto_track_max_folder_mb: 3072,
      conflict_retention_days: 14,
      cloud_savings_mode: false,
      live_activity_visible: true,
      data_saving: 0.3,
      backup_wait_secs: 5,
      backup_on_close: false,
      adult: null,
      adult_art: false,
      steamgriddb_key: null,
      steam_games: "both",
    });
  }
}

/** Persist a partial update and fan it out to subscribers. Returns the new
 * full Prefs object. Throws on disk-write failure so the Settings page can
 * surface a toast. */
export function updatePrefs(patch: Partial<Prefs>): Promise<Prefs> {
  return inTurn(async () => {
    // Read the current value once it is this save's turn, so it carries
    // whatever the saves before it wrote, and send the full struct to Rust
    // (the command replaces wholesale; partials are a footgun).
    let current: Prefs | null = null;
    prefs.subscribe((p) => (current = p))();
    if (!current) {
      current = await api.getPrefs();
    }
    const next: Prefs = { ...current, ...patch };
    const saved = await api.savePrefs(next);
    prefs.set(saved);
    return saved;
  });
}
