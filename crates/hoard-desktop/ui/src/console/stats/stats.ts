/**
 * The numbers on the Stats screen, worked out from the playtime summary (day
 * to seconds, and day to game to seconds). Kept apart from the screen so they
 * can be tested: the DST days have bitten the recap before.
 */
import type { PlaytimeSummary } from "../../lib/api";

/** `YYYY-MM-DD` in local time, the summary's own keys. */
export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** Every year with any time played, and this one, latest first. */
export function yearsOf(days: Record<string, number>, today: Date): number[] {
  const years = new Set<number>([today.getFullYear()]);
  for (const [k, secs] of Object.entries(days)) {
    const y = Number(k.slice(0, 4));
    if (secs > 0 && Number.isFinite(y)) years.add(y);
  }
  return [...years].sort((a, b) => b - a);
}

/** The year the page opens on: the latest with any time played. On 1 January
 *  that is the one just over, not an empty one. */
export function openingYear(days: Record<string, number>, today: Date): number {
  const played = Object.keys(days).filter((k) => days[k] > 0);
  return yearsOf(days, today).find((y) => played.some((k) => k.startsWith(`${y}-`))) ?? today.getFullYear();
}

export type YearStats = {
  /** The year's played days, with their seconds. */
  days: Record<string, number>;
  total: number;
  active: number;
  /** How many days the year has had so far: all of a past one's. */
  outOf: number;
  busiest: string | null;
};

export function yearStats(days: Record<string, number>, year: number, today: Date): YearStats {
  const played = Object.fromEntries(Object.entries(days).filter(([k, secs]) => k.startsWith(`${year}-`) && secs > 0));
  let total = 0;
  let busiest: string | null = null;
  for (const [k, secs] of Object.entries(played)) {
    total += secs;
    if (!busiest || secs > played[busiest]) busiest = k;
  }
  // In UTC, where every day lasts 24 h.
  const end =
    year === today.getFullYear() ? Date.UTC(year, today.getMonth(), today.getDate()) : Date.UTC(year, 11, 31);
  const outOf = (end - Date.UTC(year, 0, 1)) / 86_400_000 + 1;
  return { days: played, total, active: Object.keys(played).length, outOf, busiest };
}

/** The year's games by time played, most first. Servers too old to send the
 *  per-day breakdown only have all-time totals: those, then. */
export function topGames(summary: PlaytimeSummary, year: number): { slug: string; secs: number }[] {
  const totals: Record<string, number> = {};
  const daily = summary.daily_by_game ?? {};
  if (Object.keys(daily).length === 0) {
    Object.assign(totals, summary.by_game ?? {});
  } else {
    for (const [day, games] of Object.entries(daily)) {
      if (!day.startsWith(`${year}-`)) continue;
      for (const [slug, secs] of Object.entries(games)) totals[slug] = (totals[slug] ?? 0) + secs;
    }
  }
  return Object.entries(totals)
    .filter(([slug, secs]) => slug !== "__other__" && secs > 0)
    .map(([slug, secs]) => ({ slug, secs }))
    .sort((a, b) => b.secs - a.secs);
}

export type Cell = { key: string; secs: number; level: 0 | 1 | 2 | 3 | 4; out: boolean };

export type Month = {
  /** 0 for January. */
  month: number;
  /** `YYYY-MM`, what picking the month keeps. */
  key: string;
  secs: number;
  /** Blank squares before the 1st, Monday first. */
  lead: number;
  /** The month's days; those still ahead are `out`. */
  days: Cell[];
};

/**
 * The year as twelve wall-calendar months, Monday first: the calendar he
 * picked (14-12-2026) over the one long strip of weeks.
 *
 * Five shades scaled to the busiest day of the year, so a one-hour day and a
 * ten-hour day never look the same, and a month's squares compare with any
 * other month's.
 */
export function months(days: Record<string, number>, year: number, today: Date): Month[] {
  const todayKey = dayKey(today);
  let max = 0;
  for (const [k, secs] of Object.entries(days)) if (k.startsWith(`${year}-`)) max = Math.max(max, secs);

  return Array.from({ length: 12 }, (_, month) => {
    const first = new Date(year, month, 1);
    const count = new Date(year, month + 1, 0).getDate();
    let total = 0;
    const cells: Cell[] = [];
    // Calendar days by number, never 24 h steps: the DST change would land
    // one on the day before.
    for (let d = 1; d <= count; d++) {
      const key = dayKey(new Date(year, month, d));
      const out = key > todayKey;
      const secs = out ? 0 : (days[key] ?? 0);
      total += secs;
      const r = max > 0 ? secs / max : 0;
      const level = secs <= 0 ? 0 : r <= 0.25 ? 1 : r <= 0.5 ? 2 : r <= 0.75 ? 3 : 4;
      cells.push({ key, secs, level, out });
    }
    return {
      month,
      key: `${year}-${String(month + 1).padStart(2, "0")}`,
      secs: total,
      lead: (first.getDay() + 6) % 7,
      days: cells,
    };
  });
}
