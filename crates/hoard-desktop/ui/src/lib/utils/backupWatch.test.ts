import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { writable } from "svelte/store";

import {
  failureMessage,
  GROUP_MS,
  QUIET_MS,
  watchForFailures,
  type ActivityLike,
  type Failure,
} from "./backupWatch";
import type { Translate } from "./feedText";

const t = ((key: string, opts?: { values?: Record<string, unknown> }) =>
  `${key} ${JSON.stringify(opts?.values ?? {})}`) as unknown as Translate;

const SAVES = [
  { save_id: "a", display_name: "Factorio" },
  { save_id: "b", display_name: "Stellaris" },
  { save_id: "c", display_name: "Satisfactory" },
];

describe("failureMessage", () => {
  it("names the one game and its reason", () => {
    expect(failureMessage(t, [{ name: "Factorio", error: "storage full" }])).toBe(
      'tray.backup_all_failed_one {"name":"Factorio","error":"storage full"}',
    );
  });

  it("lists three names at most", () => {
    const many = ["A", "B", "C", "D"].map((name) => ({ name, error: "x" }));
    expect(failureMessage(t, many)).toBe(
      'tray.backup_all_failed_many {"count":4,"names":"A, B, C, …"}',
    );
  });
});

describe("watchForFailures", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  function start(initial: ActivityLike = {}) {
    const source = writable<ActivityLike>(initial);
    const reports: Failure[][] = [];
    const stop = watchForFailures(source, SAVES, (f) => reports.push(f));
    const set = (id: string, state: string, error?: string) =>
      source.update((m) => ({ ...m, [id]: { state, error } }));
    return { set, reports, stop };
  }

  it("groups failures that land together into one report", () => {
    const { set, reports } = start();
    set("a", "uploading");
    set("b", "uploading");
    set("a", "failed", "offline");
    set("b", "failed", "offline");
    expect(reports).toEqual([]);
    vi.advanceTimersByTime(GROUP_MS);
    expect(reports).toEqual([
      [
        { name: "Factorio", error: "offline" },
        { name: "Stellaris", error: "offline" },
      ],
    ]);
  });

  it("says nothing about a card that was already red and did not move", () => {
    const { set, reports } = start({ c: { state: "failed", error: "old" } });
    set("a", "ok");
    vi.advanceTimersByTime(QUIET_MS + GROUP_MS);
    expect(reports).toEqual([]);
  });

  it("reports a red card the press retried and that failed again", () => {
    const { set, reports } = start({ c: { state: "failed", error: "old" } });
    set("c", "uploading");
    set("c", "failed", "new");
    vi.advanceTimersByTime(GROUP_MS);
    expect(reports).toEqual([[{ name: "Satisfactory", error: "new" }]]);
  });

  it("stops caring about a save once it is up", () => {
    const { set, reports } = start();
    set("a", "uploading");
    set("a", "ok");
    // A later failure of the same save is the engine's own business, not the press's.
    set("a", "failed", "later");
    vi.advanceTimersByTime(GROUP_MS);
    expect(reports).toEqual([]);
  });

  it("lets go of quiet saves, so a failure much later is not blamed on the press", () => {
    const { set, reports } = start();
    vi.advanceTimersByTime(QUIET_MS);
    set("b", "uploading");
    set("b", "failed", "autosave");
    vi.advanceTimersByTime(GROUP_MS);
    expect(reports).toEqual([]);
  });

  it("hands over what it was holding when stopped early", () => {
    const { set, reports, stop } = start();
    set("a", "failed", "offline");
    stop();
    expect(reports).toEqual([[{ name: "Factorio", error: "offline" }]]);
  });
});
