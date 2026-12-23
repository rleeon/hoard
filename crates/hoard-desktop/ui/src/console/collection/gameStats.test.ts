import { describe, expect, it } from "vitest";
import type { PlaytimeSummary } from "../../lib/api";
import { bestRun, currentRun, gameDays, lastMonths, record, standing, weekdays } from "./gameStats";

const today = new Date(2026, 11, 21, 21);
const played = (...keys: string[]) => Object.fromEntries(keys.map((k) => [k, 600]));

describe("a game's stats", () => {
  it("finds the longest run, across a month and the October change", () => {
    const days = played("2026-10-24", "2026-10-25", "2026-10-26", "2026-12-01", "2026-12-02");
    expect(bestRun(days)).toEqual({ from: "2026-10-24", to: "2026-10-26", days: 3 });
    expect(bestRun(played("2026-11-30", "2026-12-01"))?.days).toBe(2);
    expect(bestRun({})).toBeNull();
  });

  it("keeps the later of two runs as long", () => {
    expect(bestRun(played("2026-03-01", "2026-03-02", "2026-05-01", "2026-05-02"))?.from).toBe("2026-05-01");
  });

  it("counts the run still going, today played or not yet", () => {
    expect(currentRun(played("2026-12-19", "2026-12-20"), today)?.days).toBe(2);
    expect(currentRun(played("2026-12-20", "2026-12-21"), today)?.to).toBe("2026-12-21");
    expect(currentRun(played("2026-12-18", "2026-12-19"), today)).toBeNull();
  });

  it("splits by month and by day of the week", () => {
    const days = { "2026-12-21": 60, "2026-01-04": 30, "2025-12-31": 999 };
    const months = lastMonths(days, today);
    expect(months).toHaveLength(12);
    expect(months[0].secs).toBe(30);
    expect(months[11].secs).toBe(60);
    // The 21st is a Monday, 4 January a Sunday, 31 December a Wednesday.
    expect(weekdays(days)).toEqual([60, 0, 999, 0, 0, 0, 30]);
    expect(record(days)).toEqual({ key: "2025-12-31", secs: 999 });
  });

  it("ranks it among the games, leaving the leftovers bucket out", () => {
    const p = {
      days: {},
      by_game: { a: 300, b: 100, __other__: 600 },
      daily_by_game: { "2026-12-21": { b: 100, a: 0 } },
      total_secs: 1000,
    } as PlaytimeSummary;
    expect(standing(p, "b")).toEqual({ rank: 2, share: 0.1 });
    expect(standing(p, "c")).toBeNull();
    expect(gameDays(p, "b")).toEqual({ "2026-12-21": 100 });
    expect(gameDays(p, "a")).toEqual({});
  });
});
