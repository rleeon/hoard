/**
 * The welcome window of 2.0 (`Welcome.svelte`): which pages somebody gets, and the
 * art behind them.
 */
import { get } from "svelte/store";
import * as api from "../lib/api";
import { coverKey, heroUrl } from "../lib/stores/covers";
import { allHours } from "./allHours";

export type WelcomePage = "thanks" | "news" | "models" | "diagnostics";

/**
 * What is left to tell; empty when nothing is. `seen` is the window closed once on
 * this machine, `told` that the diagnostics page has been on screen.
 *
 * What the models decide only ever goes to Hoard One, so a server of one's own never
 * gets that page. Nor do those rows leave before it has been read: whoever closes the
 * window early, or signs in to Hoard One months later, gets the two pages about the
 * models on the next start.
 */
export function welcomePages(who: { seen: boolean; cloud: boolean; told: boolean }): WelcomePage[] {
  if (who.seen) return who.cloud && !who.told ? ["models", "diagnostics"] : [];
  return who.cloud ? ["thanks", "news", "models", "diagnostics"] : ["thanks", "news", "models"];
}

/** From the first of December to Epiphany. */
export function inSeason(now: Date): boolean {
  return now.getMonth() === 11 || (now.getMonth() === 0 && now.getDate() <= 6);
}

/** The covers behind the news: among the games most people play with Hoard, by Steam
 *  id. Picked by hand (24-12-2026): the plain list opens with Wallpaper Engine. */
export const WALL = [
  1091500, 730, 1174180, 1245620, 2694490, 292030, 2358720, 2379780, 2868840, 1030300, 3321460,
  1422450, 990080, 814380, 892970, 3489700, 1086940, 3241660, 3240220, 427520, 367520,
];

/** For whoever has no games of their own with wide art yet. */
const STAND_INS = [
  { slug: "horizon-forbidden-west", appId: 2420110 },
  { slug: "anno-1800", appId: 916440 },
  { slug: "kerbal-space-program", appId: 220200 },
];

/** The pages with one picture: all but the news. */
const PICTURES = 3;
/** Games looked at before the stand-ins: `heroUrl` keeps the last 16 pictures. */
const LOOKED_AT = 8;
/** Steam's wide art is 3.1:1. A cover blown up or a screenshot loses too much here. */
const WIDE = 2.6;

type Game = { slug: string; appId: number | null };

/** The games with a save on this machine, most hours first. Only those: the hours
 *  also count whatever else Steam runs, wallpapers and overlays included. */
async function mostPlayed(): Promise<Game[]> {
  const [saves, here, report] = await Promise.all([
    api.listLocalSaves(),
    api.listPlaytime(),
    api.cachedDetection().catch(() => null),
  ]);
  const everywhere = get(allHours)?.by_game ?? {};
  const hours = (slug: string) => Math.max(here.by_game[slug] ?? 0, everywhere[slug] ?? 0);
  const ids = new Map(report?.games.map((g) => [g.slug, g.steam_app_id ?? null]));
  return [...new Set(saves.map((s) => s.game_slug))]
    .filter((slug) => hours(slug) > 0)
    .sort((a, b) => hours(b) - hours(a))
    .slice(0, LOOKED_AT)
    .map((slug) => ({ slug, appId: ids.get(slug) ?? null }));
}

async function isWide(url: string): Promise<boolean> {
  const img = new Image();
  img.src = url;
  return img.decode().then(
    () => img.naturalWidth / img.naturalHeight >= WIDE,
    () => false,
  );
}

/** Hands over the pictures one by one, as soon as each can be drawn. */
export async function welcomeArt(give: (url: string) => void): Promise<void> {
  const own = await mostPlayed().catch(() => []);
  const theirs = new Set(own.map((g) => g.slug));
  let given = 0;
  for (const g of [...own, ...STAND_INS.filter((s) => !theirs.has(s.slug))]) {
    const key = coverKey(g.appId, g.slug);
    const url = key ? await heroUrl(key, g.appId) : null;
    if (!url || !(await isWide(url))) continue;
    give(url);
    if (++given === PICTURES) return;
  }
}
