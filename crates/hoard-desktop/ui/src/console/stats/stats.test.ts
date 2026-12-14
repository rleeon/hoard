import { describe, expect, it } from "vitest";
import { months, topGames, yearStats, yearsOf } from "./stats";

const H = 3600;

describe("yearStats", () => {
  it("counts a streak across a week boundary and the October DST change", () => {
    const days = {
      "2025-10-24": H,
      "2025-10-25": H,
      "2025-10-26": H, // 25 h day, a Sunday
      "2025-10-27": H,
      "2025-11-02": 2 * H,
    };
    const s = yearStats(days, 2025, new Date(2026, 5, 1));
    expect(s.longest).toBe(4);
    expect(s.active).toBe(5);
    expect(s.total).toBe(6 * H);
    expect(s.busiest).toEqual({ key: "2025-11-02", secs: 2 * H });
    expect(s.current).toBeNull();
  });

  it("keeps the current streak alive while today is still unplayed", () => {
    const today = new Date(2026, 11, 3, 10);
    const days = { "2026-11-30": H, "2026-12-01": H, "2026-12-02": H };
    expect(yearStats(days, 2026, today).current).toBe(3);
    expect(yearStats({ ...days, "2026-12-03": H }, 2026, today).current).toBe(4);
    expect(yearStats({ "2026-12-01": H }, 2026, today).current).toBe(0);
  });
});

describe("yearsOf", () => {
  it("lists played years and this one, latest first", () => {
    expect(yearsOf({ "2024-03-01": H, "2025-01-01": 0 }, new Date(2026, 0, 5))).toEqual([2026, 2024]);
  });
});

describe("topGames", () => {
  it("adds up the year's days per game and drops the rest bucket", () => {
    const top = topGames(
      {
        days: {},
        by_game: { a: 99 * H },
        total_secs: 0,
        daily_by_game: {
          "2026-01-01": { a: H, b: 3 * H, __other__: 9 * H },
          "2026-02-01": { a: H },
          "2025-12-31": { a: 50 * H },
        },
      },
      2026,
    );
    expect(top).toEqual([
      { slug: "b", secs: 3 * H },
      { slug: "a", secs: 2 * H },
    ]);
  });

  it("falls back to all-time totals without the per-day breakdown", () => {
    expect(topGames({ days: {}, by_game: { a: H }, total_secs: H }, 2026)).toEqual([{ slug: "a", secs: H }]);
  });
});

describe("months", () => {
  it("lays each month out Monday first with the future left empty", () => {
    const year = months({ "2026-01-01": H, "2026-03-29": H, "2026-12-02": 4 * H }, 2026, new Date(2026, 11, 2));
    expect(year).toHaveLength(12);
    // 01-01-2026 is a Thursday: three blanks before it.
    expect(year[0]).toMatchObject({ key: "2026-01", lead: 3, secs: H });
    expect(year[0].days[0]).toMatchObject({ key: "2026-01-01", level: 1, out: false });
    // The spring DST change does not skip or repeat a day.
    expect(year[2].days.map((c) => c.key)).toHaveLength(31);
    expect(year[2].days[28]).toMatchObject({ key: "2026-03-29", secs: H });
    expect(year[1].days).toHaveLength(28);
    expect(year[11].days[1]).toMatchObject({ key: "2026-12-02", level: 4, out: false });
    expect(year[11].days[2].out).toBe(true);
    expect(year[11].secs).toBe(4 * H);
  });
});
