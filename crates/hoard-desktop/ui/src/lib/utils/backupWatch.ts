/**
 * The bad news of one "Back up everything now" press.
 *
 * The press itself only asks: each backup runs later in the service, whose
 * notifications cover the ones that go up and whose events fill Live activity.
 * What the person who pressed it must not miss is a failure, so this follows the
 * saves that press asked for and reports the ones that end up failed. It only
 * reports a change it sees: a card already red before the press, which the
 * service did not retry (out of manual retries, or held by a 429), says nothing
 * new.
 *
 * Kept apart from the store that drives it so the rules can be tested without
 * Tauri.
 */
import type { Readable } from "svelte/store";

import type { Translate } from "./feedText";

export type Failure = { name: string; error: string };

/** The slice of the agent's per-save activity this needs. */
export type ActivityLike = Record<string, { state: string; error?: string } | undefined>;

/** A save that has not moved this long after the press had nothing new to upload. */
export const QUIET_MS = 3 * 60_000;
/** The longest a press keeps watching, for a big save on a slow uplink. */
export const WATCH_MS = 30 * 60_000;
/** Offline, every save fails within a second or two: one toast for all of them. */
export const GROUP_MS = 1_500;
const NAMES_SHOWN = 3;

/** One toast's text for any number of failures. */
export function failureMessage($_: Translate, failures: Failure[]): string {
  if (failures.length === 1) {
    const [only] = failures;
    return $_("tray.backup_all_failed_one", {
      values: { name: only.name, error: only.error },
    });
  }
  const shown = failures.slice(0, NAMES_SHOWN).map((f) => f.name);
  const names = shown.join(", ") + (failures.length > NAMES_SHOWN ? ", …" : "");
  return $_("tray.backup_all_failed_many", {
    values: { count: failures.length, names },
  });
}

/**
 * Follows `saves` in `source` and calls `report` with the ones that fail, grouped.
 * Returns the function that stops early; it stops by itself once every save has
 * settled or {@link WATCH_MS} has passed.
 */
export function watchForFailures(
  source: Readable<ActivityLike>,
  saves: { save_id: string; display_name: string }[],
  report: (failures: Failure[]) => void,
): () => void {
  const names = new Map(saves.map((s) => [s.save_id, s.display_name]));
  // The state each save was last seen in. A save leaves the map when it is done.
  const last = new Map<string, string | undefined>();
  const moved = new Set<string>();
  let pending: Failure[] = [];
  let groupTimer: ReturnType<typeof setTimeout> | null = null;
  let stopped = false;

  const flush = () => {
    if (groupTimer) clearTimeout(groupTimer);
    groupTimer = null;
    if (pending.length > 0) report(pending);
    pending = [];
  };

  let unsubscribe: (() => void) | null = null;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    clearTimeout(quietTimer);
    clearTimeout(hardTimer);
    unsubscribe?.();
    flush();
  };

  let first = true;
  unsubscribe = source.subscribe((map) => {
    if (first) {
      first = false;
      for (const id of names.keys()) last.set(id, map[id]?.state);
      return;
    }
    for (const [id, prev] of last) {
      const now = map[id];
      if (now?.state === prev) continue;
      moved.add(id);
      last.set(id, now?.state);
      if (now?.state === "failed") {
        last.delete(id);
        pending.push({ name: names.get(id) ?? id, error: now.error ?? "" });
        groupTimer ??= setTimeout(flush, GROUP_MS);
      } else if (prev === "uploading") {
        // Up (ok, partial) or back on a game that is still running: done.
        last.delete(id);
      }
    }
    if (last.size === 0) queueMicrotask(stop);
  });

  // The ones that never moved had nothing to back up.
  const quietTimer = setTimeout(() => {
    for (const id of [...last.keys()]) if (!moved.has(id)) last.delete(id);
    if (last.size === 0) stop();
  }, QUIET_MS);
  const hardTimer = setTimeout(stop, WATCH_MS);

  return stop;
}
