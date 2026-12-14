/**
 * The numbers on the Stats screen, worked out from the playtime summary (day
 * to seconds, and day to game to seconds). Kept apart from the screen so they
 * can be tested: streaks across a week boundary and the DST days have bitten
 * the recap before.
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

export type YearStats = {
  total: number;
  active: number;
  /** Days in a row up to today (yesterday still counts while today is
   *  unplayed: the day is not over). Only for the current year. */
  current: number | null;
  longest: number;
  busiest: { key: string; secs: number } | null;
};

export function yearStats(days: Record<string, number>, year: number, today: Date): YearStats {
  let total = 0;
  let active = 0;
  let busiest: YearStats["busiest"] = null;
  for (const [k, secs] of Object.entries(days)) {
    if (!k.startsWith(`${year}-`) || secs <= 0) continue;
    total += secs;
    active += 1;
    if (!busiest || secs > busiest.secs) busiest = { key: k, secs };
  }

  // Calendar days, stepped with setDate: a 24 h step lands twice on the
  // October change and skips the March one.
  const thisYear = year === today.getFullYear();
  const end = thisYear ? new Date(today.getFullYear(), today.getMonth(), today.getDate()) : new Date(year, 11, 31);
  let longest = 0;
  let run = 0;
  for (const d = new Date(year, 0, 1); d <= end; d.setDate(d.getDate() + 1)) {
    if ((days[dayKey(d)] ?? 0) > 0) longest = Math.max(longest, ++run);
    else run = 0;
  }

  let current: number | null = null;
  if (thisYear) {
    current = 0;
    const d = new Date(end);
    if (!((days[dayKey(d)] ?? 0) > 0)) d.setDate(d.getDate() - 1);
    while ((days[dayKey(d)] ?? 0) > 0) {
      current += 1;
      d.setDate(d.getDate() - 1);
    }
  }
  return { total, active, current, longest, busiest };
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
