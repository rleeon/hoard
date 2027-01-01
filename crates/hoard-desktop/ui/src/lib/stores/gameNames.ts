/**
 * The user's own names for tracked games.
 *
 * The backend key for a game is its `game_slug`, that never changes; it's
 * what ties detection, cover art and the server row together. But detection
 * sometimes guesses an ugly or wrong-looking name, so we let the user pick a
 * prettier *visible* name. That override is a pure presentation layer: the
 * slug keeps flowing through sync untouched. The service keeps it the same on
 * every machine of the account (`hoard_agent::looks`); the copy here
 * (`tauri-plugin-store`, a JSON file) is what shows before it answers.
 *
 * The map is `slug -> custom name`. An absent entry means "show the slug"
 * (the previous behaviour). Setting an empty name deletes the override, which
 * reverts the card to the auto-detected name.
 */
import { derived, writable } from "svelte/store";
import { _ } from "svelte-i18n";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LazyStore } from "@tauri-apps/plugin-store";

import { isStates, prettifySlug } from "../utils/format";

const STORE_FILE = "game_names.json";
const KEY = "overrides";

const store = new LazyStore(STORE_FILE);

/** Reactive `slug -> custom name` map. Empty until {@link hydrateGameNames}
 *  runs; components read it through `$customNames` so cards re-render the
 *  moment an override changes. */
export const customNames = writable<Record<string, string>>({}, () => {
  // The first screen that shows a name loads them all.
  void hydrateGameNames().then(followAccountNames);
});

/** The catalogue's titles by slug, as the pages that read it hand them in. */
const catalogNames = writable<Record<string, string>>({});

export function learnNames(names: Record<string, string>): void {
  catalogNames.update((m) => (Object.keys(names).every((s) => m[s] === names[s]) ? m : { ...m, ...names }));
}

const foundNames = writable<Record<string, string>>({});

/** The names of the games this device found none for, by slug: a phone's have
 *  theirs on Google Play, an emulator's in the lists of discs, a computer's in the
 *  catalogue (`covers.rs`, `phone_game_names`). A game's states say they are, or it
 *  would be there twice under one name. */
export const phoneNames = derived([foundNames, _], ([$found, $_]) =>
  Object.fromEntries(
    Object.entries($found).map(([slug, name]) => [
      slug,
      isStates(slug) ? $_("library.save_state_of", { values: { name } }) : name,
    ]),
  ),
);

let asked: string[] = [];

export async function askPhoneNames(slugs: string[]): Promise<void> {
  asked = slugs;
  const names = await invoke<Record<string, string>>("phone_game_names", { slugs }).catch(() => null);
  if (names) foundNames.set(names);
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

/** One thing picked for a game, as the service has it. */
type GameLook = { game_slug: string; field: string; value: string | null };

/** `own` with the account's names over it, and the ones the account has never
 *  heard of. A null name is one cleared on another machine. */
export function withAccountNames(
  own: Record<string, string>,
  looks: GameLook[],
): { names: Record<string, string>; unheard: [string, string][] } {
  const names = { ...own };
  const heard = new Set<string>();
  for (const { game_slug, field, value } of looks) {
    if (field !== "name") continue;
    heard.add(game_slug);
    if (value) names[game_slug] = value;
    else delete names[game_slug];
  }
  return { names, unheard: Object.entries(own).filter(([slug]) => !heard.has(slug)) };
}

let following = false;

async function followAccountNames(): Promise<void> {
  if (following) return;
  following = true;
  await listen("agent://game-looks", () => {
    void readAccountNames(false);
    // A phone may have said that one of them is its own.
    if (asked.length) void askPhoneNames(asked);
  }).catch(() => {});
  await readAccountNames(true);
}

/** An older service has no such list, and the names stay as they are here. */
async function readAccountNames(offer: boolean): Promise<void> {
  const looks = await invoke<GameLook[] | null>("game_looks").catch(() => null);
  if (!looks) return;
  let before: Record<string, string> = {};
  let next = { names: before, unheard: [] as [string, string][] };
  customNames.update((own) => {
    before = own;
    next = withAccountNames(own, looks);
    return next.names;
  });
  if (JSON.stringify(before) !== JSON.stringify(next.names)) await keep(next.names).catch(() => {});
  if (offer && next.unheard.length) {
    await invoke("offer_game_names", { names: next.unheard }).catch(() => {});
  }
}

async function keep(names: Record<string, string>): Promise<void> {
  await store.set(KEY, names);
  await store.save();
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
  await keep(next);
  await invoke("pick_game_name", { slug, name: trimmed || null }).catch(() => {});
}
