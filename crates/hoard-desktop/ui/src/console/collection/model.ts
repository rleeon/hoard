/**
 * The Collection's one list of games, built from the four places a game can
 * come from: a folder this machine backs up, a save that only lives in the
 * cloud, a detection result nobody acted on yet, and an online game Hoard only
 * counts hours for. One entry per slug, whatever it is, so the grid never shows
 * the same game twice and never has to be split by state.
 *
 * Pure on purpose: no stores, no i18n, no invoke. The screen feeds it what the
 * service returned and draws what comes out.
 */
import type {
  DetectedGame,
  PlaytimeGameInfo,
  PlaytimeSummary,
  TrackedSave,
} from "../../lib/api";
import type { SaveActivity } from "../../lib/stores/agent";
import { decimalMark, inWords, isNumbered, serialOf, titleFromSharedPath } from "../../lib/utils/format";

export type Kind = "tracked" | "cloud" | "detected" | "played";

export type ConsoleGame = {
  slug: string;
  kind: Kind;
  /** The catalog's name, when something on the wire carried one. The screen
   *  puts the user's own name and the slug fallback on top. */
  catalogName: string | null;
  /** Rows of this machine (`tracked`) or the cloud orphans (`cloud`), slot 1
   *  first. Empty for the other two kinds. */
  saves: TrackedSave[];
  /** The slug's rows that live only in the cloud, folders another machine
   *  has and this one does not. What a folder added here can join. */
  cloudOnly: TrackedSave[];
  /** What detection found for the slug. A `cloud` game can carry one too:
   *  the folder it would link to on this machine. */
  detected: DetectedGame | null;
  played: PlaytimeGameInfo | null;
  /** This device has no good name for it: `gameNames.ts` asks for one. */
  nameless?: boolean;
  steamAppId: number | null;
  /** Seconds played on every device. A server that knows less than this device
   *  counted alone is behind, so the larger of the two. */
  seconds: number;
  /** Seconds played on this one. */
  secondsHere: number;
  /** Last day with a session, `YYYY-MM-DD`. */
  lastPlayed: string | null;
  /** Exact epoch-ms instant of the latest session tick, when recorded. */
  lastPlayedMs: number | null;
  /** Newest `last_backup_at` across its saves. */
  lastBackup: string | null;
  /** A console's tile (`consoles.ts`): the console, and the games in it. */
  console?: { id: string; games: ConsoleGame[] };
  /** Debug only (`padLibrary`): the real game this one is a double of. */
  doubleOf?: ConsoleGame;
};

export type Sources = {
  tracked: TrackedSave[];
  detected: DetectedGame[];
  played: PlaytimeGameInfo[];
  /** This device's hours. */
  playtime: PlaytimeSummary | null;
  /** Every device's (`allHours.ts`). They add to a game's hours, and bring the
   *  games played on another device that keep no saves, as most of a phone's. */
  allHours?: PlaytimeSummary | null;
  /** Ignored games. Their hours stay in the statistics, and would bring them
   *  back here on their own. */
  ignored?: string[];
  /** The names asked for (`gameNames.ts`). */
  phoneNames?: Record<string, string>;
};

/** Less than this on another device is a game opened by mistake. */
const PLAYED_ELSEWHERE_MIN_SECS = 60;

const bySlot = (a: TrackedSave, b: TrackedSave) => (a.slot ?? 99) - (b.slot ?? 99);

function parseMs(iso: string | null | undefined): number {
  if (!iso) return 0;
  const ms = Date.parse(iso);
  return Number.isNaN(ms) ? 0 : ms;
}

function newest(saves: TrackedSave[]): string | null {
  let best: string | null = null;
  let bestMs = -1;
  for (const s of saves) {
    if (!s.last_backup_at) continue;
    const ms = Date.parse(s.last_backup_at);
    if (Number.isNaN(ms)) {
      if (!best) best = s.last_backup_at;
    } else if (ms > bestMs) {
      bestMs = ms;
      best = s.last_backup_at;
    }
  }
  return best;
}

function lastDayOf(slug: string, playtime: PlaytimeSummary | null): string | null {
  const days = playtime?.daily_by_game;
  if (!days) return null;
  let best: string | null = null;
  for (const [day, games] of Object.entries(days)) {
    if ((games[slug] ?? 0) > 0 && (!best || day > best)) best = day;
  }
  return best;
}

export function buildGames(src: Sources): ConsoleGame[] {
  const local = new Map<string, TrackedSave[]>();
  const orphans = new Map<string, TrackedSave[]>();
  for (const t of src.tracked) {
    const into = t.orphan ? orphans : local;
    const list = into.get(t.game_slug);
    if (list) list.push(t);
    else into.set(t.game_slug, [t]);
  }
  const detected = new Map(src.detected.map((d) => [d.slug, d]));

  const out = new Map<string, ConsoleGame>();
  const base = (slug: string, kind: Kind): ConsoleGame => ({
    slug,
    kind,
    catalogName: null,
    saves: [],
    cloudOnly: orphans.get(slug) ?? [],
    detected: detected.get(slug) ?? null,
    played: null,
    steamAppId: detected.get(slug)?.steam_app_id ?? null,
    seconds: Math.max(src.playtime?.by_game[slug] ?? 0, src.allHours?.by_game[slug] ?? 0),
    secondsHere: src.playtime?.by_game[slug] ?? 0,
    lastPlayed: lastDayOf(slug, src.playtime),
    lastPlayedMs: src.playtime?.last_played_ms?.[slug] ?? null,
    lastBackup: null,
  });

  // A folder on this machine wins: whatever else is known about the slug, the
  // game is one Hoard already backs up here.
  for (const [slug, saves] of local) {
    const g = base(slug, "tracked");
    g.saves = saves.sort(bySlot);
    g.lastBackup = newest(saves);
    out.set(slug, g);
  }
  for (const [slug, saves] of orphans) {
    if (out.has(slug)) continue;
    const g = base(slug, "cloud");
    g.saves = saves.sort(bySlot);
    g.lastBackup = newest(saves);
    out.set(slug, g);
  }
  // A detection with no folder to offer is an installed game, not a save, and
  // the grid is about saves.
  for (const d of src.detected) {
    if (out.has(d.slug) || d.found_paths.length === 0) continue;
    const g = base(d.slug, "detected");
    g.catalogName = d.display_name;
    out.set(d.slug, g);
  }
  for (const p of src.played) {
    // A game with saves is counted too; its page offers the same switch.
    const known = out.get(p.slug);
    if (known) {
      known.played = p;
      known.steamAppId ??= p.steam_app_id ?? null;
      continue;
    }
    const g = base(p.slug, "played");
    g.catalogName = p.display_name;
    g.played = p;
    g.steamAppId ??= p.steam_app_id ?? null;
    out.set(p.slug, g);
  }
  // Surface logged-hour games even if `listPlaytimeGames` has not answered yet
  // or came from an older service that only listed installed curated titles.
  const ignored = new Set(src.ignored ?? []);
  for (const [slug, secs] of Object.entries(src.playtime?.by_game ?? {})) {
    if (secs <= 0 || out.has(slug) || ignored.has(slug)) continue;
    const g = base(slug, "played");
    g.played = { slug, display_name: slug, excluded: false };
    out.set(slug, g);
  }
  for (const [slug, secs] of Object.entries(src.allHours?.by_game ?? {})) {
    if (secs < PLAYED_ELSEWHERE_MIN_SECS || out.has(slug) || ignored.has(slug)) continue;
    const g = base(slug, "played");
    g.played = { slug, display_name: slug, excluded: false };
    g.lastPlayed = lastDayOf(slug, src.allHours ?? null);
    out.set(slug, g);
  }
  for (const g of out.values()) {
    const own = g.catalogName ?? g.detected?.display_name ?? titleFromSharedPath(g.saves[0]?.local_path ?? "");
    // A phone knows its games by what fits under an icon: "Cells" there, and in its shop
    // "Cell to Singularity: Evolution".
    // And an emulator goes by the serial on the disc.
    g.nameless = !own || g.slug.startsWith("android-") || isNumbered(g.slug);
    g.catalogName = (g.nameless ? src.phoneNames?.[g.slug] : null) ?? own;
  }
  // An emulator keeps a folder for each slot of a game, and the disc has one name.
  const numbered = [...out.values()].filter((g) => g.catalogName && isNumbered(g.slug));
  const alike = new Map<string | null, ConsoleGame[]>();
  for (const g of numbered) alike.set(g.catalogName, [...(alike.get(g.catalogName) ?? []), g]);
  for (const games of alike.values()) {
    if (games.length > 1) for (const g of games) g.catalogName += ` · ${serialOf(g.slug)}`;
  }
  return [...out.values()];
}

/** Debug only: the list padded to `total` with doubles of its own games, to
 *  try the screen with a big library (the debug panel's test library). A
 *  double has its own slug, so the grid counts and draws it as one game more,
 *  and stands for its real game everywhere else: art, name, page and actions
 *  all go to that one, so nothing made up ever reaches the service. */
export function padLibrary(games: ConsoleGame[], total: number): ConsoleGame[] {
  if (games.length === 0 || games.length >= total) return games;
  const out = games.slice();
  for (let i = 0; out.length < total; i++) {
    const real = games[i % games.length];
    out.push({ ...real, slug: `${real.slug}~${Math.floor(i / games.length) + 1}`, doubleOf: real });
  }
  return out;
}

// ---- state

export type GameState =
  | { kind: "running" }
  | { kind: "uploading" }
  | { kind: "failed"; retrying: boolean }
  | { kind: "paused" }
  | { kind: "steam" }
  | { kind: "none" }
  | { kind: "ok"; at: string; via?: "backup" | "played"; dayOnly?: boolean }
  | { kind: "cloud" }
  | { kind: "detected" }
  | { kind: "played"; seconds: number; at?: string | null; dayOnly?: boolean }
  | { kind: "excluded" };

type PlayedStamp = { ms: number; at: string; dayOnly: boolean };

function lastPlayedStamp(g: ConsoleGame): PlayedStamp | null {
  if (g.lastPlayedMs != null) {
    return { ms: g.lastPlayedMs, at: new Date(g.lastPlayedMs).toISOString(), dayOnly: false };
  }
  if (!g.lastPlayed) return null;
  const ms = parseMs(`${g.lastPlayed}T00:00:00`);
  if (ms === 0) return null;
  return { ms, at: g.lastPlayed, dayOnly: true };
}

const isActivityRunning = (a: SaveActivity | undefined): boolean =>
  a != null && (a.running_since != null || a.state === "running");

export function isGameRunning(g: ConsoleGame, activity: Record<string, SaveActivity>): boolean {
  const live = g.saves.map((s) => activity[s.save_id]);
  return (
    live.some(isActivityRunning) ||
    isActivityRunning(activity[`playtime:${g.slug}`]) ||
    Object.values(activity).some((a) => a.game_slug === g.slug && isActivityRunning(a))
  );
}

/** What the cover says about a game, the most urgent thing first. For a game
 *  with several folders, any one running, uploading or failing is the game's. */
export function stateOf(g: ConsoleGame, activity: Record<string, SaveActivity>): GameState {
  // Check `running_since` rather than `state === "running"` alone: mid-session
  // `backup_scheduled`, `backup_started` and `backup_failed` overwrite `state`
  // while leaving `running_since` set until `game_stopped`.
  if (isGameRunning(g, activity)) {
    return { kind: "running" };
  }
  const played = lastPlayedStamp(g);
  switch (g.kind) {
    case "cloud":
      return { kind: "cloud" };
    case "detected":
      return { kind: "detected" };
    case "played":
      return g.played?.excluded
        ? { kind: "excluded" }
        : played
          ? { kind: "played", seconds: g.seconds, at: played.at, dayOnly: played.dayOnly }
          : { kind: "played", seconds: g.seconds, at: null };
  }
  const live = g.saves.map((s) => activity[s.save_id]).filter((a): a is SaveActivity => !!a);
  if (live.some((a) => a.state === "uploading")) return { kind: "uploading" };
  const failed = live.find((a) => a.state === "failed");
  if (failed) return { kind: "failed", retrying: !!failed.will_retry };
  if (g.saves.every((s) => s.paused)) return { kind: g.saves.every((s) => s.left_to_steam) ? "steam" : "paused" };
  if (!g.lastBackup) return { kind: "none" };
  // Keep the cover's stamp aligned with `recency()`: when a game was played
  // more recently than its last backup (no save written), show the session
  // date instead of making an old backup look mis-sorted under "Recent".
  if (played && played.ms > parseMs(g.lastBackup)) {
    return { kind: "ok", at: played.at, via: "played", dayOnly: played.dayOnly };
  }
  return { kind: "ok", at: g.lastBackup };
}

/** States that ask the user to look: they get the label even in a quiet grid. */
export function wantsAttention(s: GameState): boolean {
  return s.kind === "failed" || s.kind === "paused" || s.kind === "none" || s.kind === "detected" || s.kind === "cloud";
}

// ---- order and filters

/** `played`: hours on every device, the same number the game's page shows. */
export type Order = "recent" | "played" | "size" | "name";
/** `no_store_cloud`: the games no store cloud keeps (Steam Cloud, by the
 *  catalogue), asked for in Hoard-help. Games without saves are not in it. */
export type Filter = "all" | Kind | "no_store_cloud";

export function keepsFilter(g: ConsoleGame, filter: Filter, storeCloud: ReadonlySet<string> | null): boolean {
  if (filter === "all") return true;
  if (filter === "no_store_cloud") return g.kind !== "played" && !(storeCloud?.has(g.slug) ?? false);
  return g.kind === filter;
}

/** The last thing that happened to a game, in epoch ms: a backup or a session.
 *  A detection that never became anything has neither and sinks. */
export function recency(g: ConsoleGame): number {
  return Math.max(parseMs(g.lastBackup), lastPlayedStamp(g)?.ms ?? 0);
}

export function sizeOf(g: ConsoleGame): number {
  let n = 0;
  for (const s of g.saves) n += s.local_size_bytes ?? s.total_size_bytes ?? 0;
  return n;
}

export function sortGames(
  games: ConsoleGame[],
  order: Order,
  nameOf: (g: ConsoleGame) => string,
  comparePinned: (a: string, b: string) => number,
  running?: (g: ConsoleGame) => boolean,
): ConsoleGame[] {
  const key =
    order === "size"
      ? (a: ConsoleGame, b: ConsoleGame) => sizeOf(b) - sizeOf(a)
      : order === "played"
        ? (a: ConsoleGame, b: ConsoleGame) => b.seconds - a.seconds
        : order === "name"
          ? (a: ConsoleGame, b: ConsoleGame) => nameOf(a).localeCompare(nameOf(b))
          : (a: ConsoleGame, b: ConsoleGame) =>
              Number(running?.(b) ?? false) - Number(running?.(a) ?? false) || recency(b) - recency(a);
  return [...games].sort(
    (a, b) => comparePinned(a.slug, b.slug) || key(a, b) || nameOf(a).localeCompare(nameOf(b)),
  );
}

export function countByKind(games: ConsoleGame[], storeCloud: ReadonlySet<string> | null = null): Record<Filter, number> {
  const c: Record<Filter, number> = { all: games.length, tracked: 0, cloud: 0, detected: 0, played: 0, no_store_cloud: 0 };
  for (const g of games) {
    c[g.kind]++;
    if (keepsFilter(g, "no_store_cloud", storeCloud)) c.no_store_cloud++;
  }
  return c;
}

/** "64 h", "1.5 h", "40 min": hours played, short enough for a cover, with the
 *  unit as the language shortens it ("64 Std.", "64 時間"). `symbol` keeps the
 *  bare "h" and "min" in all of them, for a chart's labels: twelve in a row
 *  leave no room for "12,5 Std.". */
export function shortHours(seconds: number, symbol = false): string {
  const h = seconds / 3600;
  if (h < 1) {
    const m = Math.round(seconds / 60);
    return symbol ? `${m} min` : inWords("history.dur_m", { m });
  }
  const n = h >= 10 ? String(Math.round(h)) : h.toFixed(1).replace(/\.0$/, "").replace(".", decimalMark());
  return symbol ? `${n} h` : inWords("history.dur_h", { h: n });
}
