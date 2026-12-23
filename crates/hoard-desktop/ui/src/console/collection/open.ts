/**
 * Opening a game in the Collection from anywhere else (Stats, a folder found
 * in Settings), on the tab that goes on with what was being looked at.
 */
import { push } from "svelte-spa-router";
import { listFilter, listQuery } from "./view";

export type GameTab = "details" | "versions" | "stats" | "actions" | "launch" | "compat" | "perf";

const SELECTED_KEY = "hoard-console-selected";
/** Past this it was never drawn (the game is gone): picking it later by hand
 *  opens it where any other opens. */
const TAB_WAIT_MS = 10_000;

let wanted: { slug: string; tab: GameTab; at: number } | null = null;

/** Takes off the list whatever could be leaving a game out. The Collection
 *  opens the first game it shows when the chosen one is not among them. */
export function showEveryGame(): void {
  listFilter.set("all");
  listQuery.set("");
}

export function openGame(slug: string, tab?: GameTab): void {
  wanted = tab ? { slug, tab, at: Date.now() } : null;
  showEveryGame();
  try {
    localStorage.setItem(SELECTED_KEY, JSON.stringify(slug));
  } catch {
    /* best-effort */
  }
  void push("/collection");
}

/** The tab `openGame` asked for on this game, once. */
export function takeWantedTab(slug: string): GameTab | null {
  if (wanted?.slug !== slug) return null;
  const { tab, at } = wanted;
  wanted = null;
  return Date.now() - at < TAB_WAIT_MS ? tab : null;
}
