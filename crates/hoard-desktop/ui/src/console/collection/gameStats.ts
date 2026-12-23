/** One game's numbers for its Stats tab, worked out from the playtime summary. */
import type { PlaytimeSummary } from "../../lib/api";
import { dayKey } from "../stats/stats";

export type Days = Record<string, number>;
export type Run = { from: string; to: string; days: number };

export function dayDate(key: string): Date {
  const [y, m, d] = key.split("-").map(Number);
  return new Date(y, m - 1, d || 1);
}

/** Moved by calendar days: 24 h lands twice on the October change. */
function shifted(key: string, by: number): string {
  const d = dayDate(key);
  d.setDate(d.getDate() + by);
  return dayKey(d);
}

/** The days this game was played, with their seconds. */
export function gameDays(p: PlaytimeSummary | null, slug: string): Days {
  const out: Days = {};
  for (const [day, games] of Object.entries(p?.daily_by_game ?? {})) {
    if ((games[slug] ?? 0) > 0) out[day] = games[slug];
  }
  return out;
}

/** The longest run of days in a row; between two as long, the later one. */
export function bestRun(days: Days): Run | null {
  let best: Run | null = null;
  let run: Run | null = null;
  for (const key of Object.keys(days).sort()) {
    const last: Run | null = run;
    const next: Run = last && shifted(last.to, 1) === key ? { from: last.from, to: key, days: last.days + 1 } : { from: key, to: key, days: 1 };
    run = next;
    if (!best || next.days >= best.days) best = next;
  }
  return best;
}

/** The run still going. Yesterday counts while today is unplayed: the day is
 *  not over. */
export function currentRun(days: Days, today: Date): Run | null {
  let to = dayKey(today);
  if (!days[to]) to = shifted(to, -1);
  if (!days[to]) return null;
  let from = to;
  let n = 1;
  while (days[shifted(from, -1)]) {
    from = shifted(from, -1);
    n += 1;
  }
  return { from, to, days: n };
}

/** The last twelve months, this one last. */
export function lastMonths(days: Days, today: Date): { month: Date; secs: number }[] {
  const out = Array.from({ length: 12 }, (_, i) => ({
    month: new Date(today.getFullYear(), today.getMonth() - 11 + i, 1),
    secs: 0,
  }));
  const at = new Map(out.map((m) => [dayKey(m.month).slice(0, 7), m]));
  for (const [key, secs] of Object.entries(days)) {
    const m = at.get(key.slice(0, 7));
    if (m) m.secs += secs;
  }
  return out;
}

/** Seconds per day of the week, Monday first. */
export function weekdays(days: Days): number[] {
  const out = Array<number>(7).fill(0);
  for (const [key, secs] of Object.entries(days)) out[(dayDate(key).getDay() + 6) % 7] += secs;
  return out;
}

export function record(days: Days): { key: string; secs: number } | null {
  let best: { key: string; secs: number } | null = null;
  for (const [key, secs] of Object.entries(days)) if (!best || secs > best.secs) best = { key, secs };
  return best;
}

/** Its place among the games by time played, and its share of all of it. */
export function standing(p: PlaytimeSummary | null, slug: string): { rank: number; share: number } | null {
  const games = Object.entries(p?.by_game ?? {});
  const mine = p?.by_game[slug] ?? 0;
  if (mine <= 0) return null;
  const all = games.reduce((n, [, secs]) => n + secs, 0);
  // `__other__` gathers the games too short to list: time played, not a game.
  const ahead = games.filter(([s, secs]) => s !== slug && s !== "__other__" && secs > mine).length;
  return { rank: ahead + 1, share: mine / all };
}
