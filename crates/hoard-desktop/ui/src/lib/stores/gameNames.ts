/**
 * Local, per-device display-name overrides for tracked games.
 *
 * The backend key for a game is its `game_slug`, that never changes; it's
 * what ties detection, cover art and the server row together. But detection
 * sometimes guesses an ugly or wrong-looking name, so we let the user pick a
 * prettier *visible* name. That override lives only on this machine
 * (`tauri-plugin-store`, a JSON file) and is a pure presentation layer: the
 * slug keeps flowing through sync untouched.
 *
 * The map is `slug -> custom name`. An absent entry means "show the slug"
 * (the previous behaviour). Setting an empty name deletes the override, which
 * reverts the card to the auto-detected name.
 */
import { derived, writable } from "svelte/store";

import { LazyStore } from "@tauri-apps/plugin-store";

import { prettifySlug } from "../utils/format";

const STORE_FILE = "game_names.json";
const KEY = "overrides";

const store = new LazyStore(STORE_FILE);

/** Reactive `slug -> custom name` map. Empty until {@link hydrateGameNames}
 *  runs; components read it through `$customNames` so cards re-render the
 *  moment an override changes. */
export const customNames = writable<Record<string, string>>({}, () => {
  // The first screen that shows a name loads them all.
  void hydrateGameNames();
});

/** The catalogue's titles by slug, as the pages that read it hand them in. */
const catalogNames = writable<Record<string, string>>({});

export function learnNames(names: Record<string, string>): void {
  catalogNames.update((m) => (Object.keys(names).every((s) => m[s] === names[s]) ? m : { ...m, ...names }));
}

/** What to call a game, everywhere: the user's own name for it, the
 *  catalogue's title, or the slug in words. A panel with its own rule wrote
 *  "R E P O" beside the grid's "R.E.P.O.". */
export const gameTitle = derived(
  [customNames, catalogNames],
  ([$own, $catalog]) =>
    (slug: string): string =>
      $own[slug] ?? $catalog[slug] ?? prettifySlug(slug),
);

let hydrated: Promise<void> | null = null;

/** Pull overrides from disk, once: the first subscriber to `customNames`
 *  asks, and every write waits for it. Until 13-12-2026 only the old Library
 *  asked, and the console never did: a name was gone at the next start, and
 *  the next rename wrote its one entry over the whole file, wiping the rest. */
export function hydrateGameNames(): Promise<void> {
  hydrated ??= (async () => {
    try {
      const map = await store.get<Record<string, string>>(KEY);
      // A rename made while the disk was being read wins over what it held.
      if (map) customNames.update((m) => ({ ...map, ...m }));
    } catch {
      // Corrupt or missing file: keep the empty map, falling back to slugs.
    }
  })();
  return hydrated;
}

/** Set (or, with an empty name, clear) the display-name override for a slug
 *  and persist it. Resolves once the write hits disk so the caller can toast. */
export async function setGameName(slug: string, name: string): Promise<void> {
  await hydrateGameNames();
  const trimmed = name.trim();
  let next: Record<string, string> = {};
  customNames.update((m) => {
    next = { ...m };
    if (trimmed) next[slug] = trimmed;
    else delete next[slug];
    return next;
  });
  await store.set(KEY, next);
  await store.save();
}
