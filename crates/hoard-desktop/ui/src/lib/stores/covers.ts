/**
 * Game cover-art loader, backed by the on-device cache.
 *
 * The Rust `cover_bytes` command downloads each game's art once, persists it
 * under the app cache dir, and returns the raw JPEG bytes as an `ArrayBuffer`
 * thereafter, no network round-trip after the first sight, no canvas-tainting
 * cross-origin draws. Here we wrap those bytes in an object URL and memoise
 * the result so a given game is fetched/decoded at most once per session and
 * size. A `null` entry marks a permanent miss (no art / offline first run) so
 * callers fall back to the initial-letter placeholder without retrying.
 *
 * Ask for the size the frame is drawn at (see {@link coverSize}). The webview
 * keeps an image decoded at its own resolution, so a 600×900 cover in a 36 px
 * list icon costs 2.2 MB of memory for what a 96 px copy shows just as well.
 *
 * Covers are addressed by a **cover key**, not a Steam app id, see
 * {@link coverKey}. Rust owns the whole resolution chain behind that key
 * (local app id → catalog → our hosted index → Steam's fuzzy search), so the
 * UI never has to know which source a given game's art came from.
 *
 * Users can override any game's cover with a custom image stored locally,
 * saved as `{key}_custom.{ext}` in the same cache dir and taking priority over
 * anything downloaded. The picture behind a game's page can be theirs too.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { writable } from "svelte/store";

const cache = new Map<string, string | null>();
const inflight = new Map<string, Promise<string | null>>();
const customCoverCache = new Map<string, boolean>();

/** Sniff the image type from its magic bytes. Steam serves JPEG and the hosted
 *  index can point anywhere, Minecraft's poster on Microsoft's CDN is a PNG,
 *  and a Blob is only as honest as the type you hand it. Browsers do sniff for
 *  `<img>`, so mislabelling happens to render, but the canvas paths in Map and
 *  WrappedCard deserve the truth. */
function mimeOf(buf: ArrayBuffer): string {
  const b = new Uint8Array(buf.slice(0, 12));
  if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47) return "image/png";
  if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46) return "image/gif";
  if (b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50) return "image/webp";
  return "image/jpeg";
}

/** Address a game's cover art.
 *
 *  The slug wins over the app id when both are known, and that ordering is
 *  load-bearing: the slug is the one identifier every screen has, so keying on
 *  it is what makes a custom cover show up on every screen and in Wrapped
 *  too. Games with an app id and
 *  no slug, and there are none today, but the prop allows it, fall back to
 *  the id. Returns `null` when the caller knows neither, i.e. there is nothing
 *  to look up. */
export function coverKey(
  appId: number | null | undefined,
  slug: string | null | undefined,
): string | null {
  if (slug) return `slug-${slug}`;
  if (appId != null) return String(appId);
  return null;
}

/** The steps Rust keeps a scaled copy at (`SIZES` in `commands/covers.rs`),
 *  in device pixels of the frame's longer side. */
const SIZES = [96, 192, 384, 768];

/** The art as stored: frames past the largest step, and the Map. */
export const FULL = 0;

/** The step for a frame whose longer side is `px` device pixels. */
export function coverSize(px: number): number {
  return SIZES.find((s) => s >= px) ?? FULL;
}

/** Whether art fetched at step `have` is sharp enough for step `want`. */
export function coverFits(have: number, want: number): boolean {
  return have === FULL || (want !== FULL && have >= want);
}

/** Resolve a cover key to a usable `<img src>` object URL, or `null` if
 *  there's no cover to show. Safe to call repeatedly, memoised +
 *  de-duplicated per size. */
export function coverUrl(key: string, size: number = FULL): Promise<string | null> {
  return load(`${key}@${size}`, { key, size: size || null });
}

/** The blurred wash a letterboxed poster sits on, made once in Rust
 *  (`make_backdrop`) so the webview draws a plain image instead of running a
 *  `blur()` filter on every repaint. `null` when there is none to be had. */
export function coverBackdropUrl(key: string): Promise<string | null> {
  return load(`${key}@backdrop`, { key, backdrop: true });
}

/** A game's wide art for behind the whole app, softened and its highlights
 *  rolled off in Rust (`make_stage`) so white text reads on it. `null`
 *  when the game has none (not on Steam, or Steam keeps no wide art for it).
 *  `appId` is the one detection found on this machine, when it did: the
 *  surest way to the right picture. */
export function heroUrl(key: string, appId: number | null = null): Promise<string | null> {
  const id = key;
  if (heroes.has(id)) {
    const url = heroes.get(id) ?? null;
    heroes.delete(id);
    heroes.set(id, url);
    return Promise.resolve(url);
  }
  const pending = heroInflight.get(id);
  if (pending) return pending;
  const p = invoke<ArrayBuffer>("hero_bytes", { key, appId })
    .then(
      (buf) => URL.createObjectURL(new Blob([buf], { type: mimeOf(buf) })) as string | null,
      // Offline is not "this game has no art": ask again next time.
      (e) => (String(e).includes("unreachable") ? undefined : null),
    )
    .then((url) => {
      heroInflight.delete(id);
      if (url === undefined) return null;
      heroes.set(id, url);
      while (heroes.size > HERO_KEEP) {
        const [old, oldUrl] = heroes.entries().next().value!;
        heroes.delete(old);
        if (oldUrl) URL.revokeObjectURL(oldUrl);
      }
      return url;
    });
  heroInflight.set(id, p);
  return p;
}

/** The debug panel's live copy of a game's wide art, made with `tune` instead
 *  of the defaults (`hero_bytes_tuned`). One at a time: the one before is let
 *  go as the next arrives. */
let tunedHero: string | null = null;
export async function heroTunedUrl(
  key: string,
  appId: number | null,
  tune: unknown,
): Promise<string | null> {
  try {
    const buf = await invoke<ArrayBuffer>("hero_bytes_tuned", { key, appId, tune });
    const url = URL.createObjectURL(new Blob([buf], { type: mimeOf(buf) }));
    if (tunedHero) {
      const old = tunedHero;
      // After the new one is on screen, not before: no blink between them.
      setTimeout(() => URL.revokeObjectURL(old), 1000);
    }
    tunedHero = url;
    return url;
  } catch {
    return null;
  }
}

/** Makes the wide art of `keys` on disk ahead of time, one game after another
 *  in the background, so choosing one later finds it ready. A newer call
 *  replaces the one still running. Older services ignore it. */
export function warmHeroes(games: { key: string; appId: number | null }[]): void {
  invoke("hero_warm", { games }).catch(() => {});
}

/** The wide art is a few hundred kB a game: only the last few stay in memory
 *  (the shown one, the one before, the neighbours fetched ahead), the rest go
 *  back to the disk cache, where Rust keeps them. Oldest first. */
const HERO_KEEP = 16;
const heroes = new Map<string, string | null>();
const heroInflight = new Map<string, Promise<string | null>>();

/** How long a cover the store could not be asked for waits before each new
 *  ask: soon, then later, then once more well after a start-up burst. */
const COVER_RETRY_MS = [4_000, 20_000, 90_000];

function load(
  id: string,
  args: Record<string, unknown>,
  command = "cover_bytes",
): Promise<string | null> {
  const hit = cache.get(id);
  if (hit !== undefined) return Promise.resolve(hit);
  const pending = inflight.get(id);
  if (pending) return pending;

  const p = (async () => {
    try {
      for (let attempt = 0; ; attempt++) {
        try {
          const buf = await invoke<ArrayBuffer>(command, args);
          const url = URL.createObjectURL(new Blob([buf], { type: mimeOf(buf) }));
          cache.set(id, url);
          return url;
        } catch (e) {
          // "Unreachable" is a store that could not be asked (offline, or
          // turned away while a whole shelf asks at once), not a game with no
          // art: the tile waits and asks again. Still nothing after the last
          // wait, it is left out of the cache, so the next time it is shown
          // asks once more.
          const retry = String(e).includes("unreachable") ? COVER_RETRY_MS[attempt] : undefined;
          if (retry === undefined) {
            if (!String(e).includes("unreachable")) cache.set(id, null);
            return null;
          }
          await new Promise((r) => setTimeout(r, retry));
        }
      }
    } finally {
      inflight.delete(id);
    }
  })();
  inflight.set(id, p);
  return p;
}

/** Drop every size of one game's art and its wash, so the next `coverUrl()`
 *  reloads it. */
function forget(key: string): void {
  const prefix = `${key}@`;
  for (const id of [...cache.keys()]) if (id.startsWith(prefix)) cache.delete(id);
  for (const id of [...inflight.keys()]) if (id.startsWith(prefix)) inflight.delete(id);
}

/** The last game whose own cover or background was set or taken away, and a
 *  count so the same game twice is still news: every cover drawing that game
 *  and the picture behind the page load it again. */
export const artEdits = writable<{ key: string; n: number } | null>(null);
let edits = 0;

/** Every cover and background asked again, after the sources changed: a
 *  SteamGridDB key, or adult art let in or taken out. `*` in {@link artEdits}
 *  is every game. */
export function refreshAllArt(): void {
  // Not revoked: a frame still drawing one (the map, a card) keeps it until
  // it loads its own again. Once per change of source, a few kB each.
  cache.clear();
  inflight.clear();
  heroes.clear();
  heroInflight.clear();
  artEdits.set({ key: "*", n: ++edits });
}

/** Drop the adult art kept on this device (`forget_adult_art`) and show the
 *  rest again. */
export async function forgetAdultArt(): Promise<void> {
  await invoke<number>("forget_adult_art");
  refreshAllArt();
}

/** Ask again for every game that had no art (`retry_missing_art`). */
export async function retryMissingArt(): Promise<void> {
  await invoke<number>("retry_missing_art");
  refreshAllArt();
}

/** Does SteamGridDB take this key? Throws when it could not be asked. */
export function checkSteamGridDbKey(key: string): Promise<boolean> {
  return invoke<boolean>("check_steamgriddb_key", { key });
}

/** Drop a game's wide art, so the next `heroUrl()` makes it again. */
function forgetHero(key: string): void {
  heroes.delete(key);
  heroInflight.delete(key);
}

function changed(key: string, background: boolean): void {
  // A game with no wide art has its cover behind the page: a new cover is a
  // new background as well.
  if (!background) forget(key);
  forgetHero(key);
  artEdits.set({ key, n: ++edits });
}

/** Hears of a picture that changed without this window asking: one picked on
 *  another machine, or a newer one found for a game (`covers/worn.rs`). Every
 *  window listens for itself. */
export function followArt(): Promise<() => void> {
  return listen<{ key: string; background: boolean }>("art://changed", ({ payload }) => {
    customCoverCache.delete(customKey(payload.key, payload.background));
    changed(payload.key, payload.background);
  });
}

const customKey = (key: string, background: boolean) => (background ? `${key}|bg` : key);

/** Check if a game has a user-set custom cover on disk, or with `background`,
 *  a picture of their own behind its page. */
export function hasCustomCover(key: string, background = false): Promise<boolean> {
  const hit = customCoverCache.get(customKey(key, background));
  if (hit !== undefined) return Promise.resolve(hit);
  return invoke<boolean>("has_custom_cover", { key, background }).then((v) => {
    customCoverCache.set(customKey(key, background), v);
    return v;
  });
}

/** Set a custom cover (or background) for a game from a local file path.
 *  Invalidates what is cached so the next ask loads the new image. */
export async function setCustomCover(
  key: string,
  sourcePath: string,
  background = false,
): Promise<void> {
  await invoke("set_custom_cover", { key, sourcePath, background });
  customCoverCache.set(customKey(key, background), true);
  changed(key, background);
}

/** Remove a game's custom cover (or background), reverting to the downloaded art. */
export async function removeCustomCover(key: string, background = false): Promise<void> {
  await invoke("remove_custom_cover", { key, background });
  customCoverCache.set(customKey(key, background), false);
  changed(key, background);
}

/** Synchronous peek for already-resolved covers (used by the canvas loop,
 *  which can't await per frame). Returns `undefined` if not yet loaded. */
export function cachedCoverUrl(key: string): string | null | undefined {
  return cache.get(`${key}@${FULL}`);
}

const slugIdCache = new Map<string, number | null>();
const slugIdInflight = new Map<string, Promise<number | null>>();

/** Resolve a game slug to its Steam app id via the embedded Ludusavi catalog.
 *  No longer used for covers, Rust owns that chain end to end now, but kept
 *  as the JS-side handle on the command for anything that needs the id itself
 *  rather than the art. */
export function steamIdForSlug(slug: string): Promise<number | null> {
  const hit = slugIdCache.get(slug);
  if (hit !== undefined) return Promise.resolve(hit);
  const pending = slugIdInflight.get(slug);
  if (pending) return pending;

  const p = (async () => {
    try {
      const id = await invoke<number | null>("steam_app_id_for_slug", { slug });
      slugIdCache.set(slug, id ?? null);
      return id ?? null;
    } catch {
      slugIdCache.set(slug, null);
      return null;
    } finally {
      slugIdInflight.delete(slug);
    }
  })();
  slugIdInflight.set(slug, p);
  return p;
}

// ---- pictures picked by hand (`console/collection/ArtShop.svelte`)

/** A game the shop offers pictures of, with where Steam keeps them. The
 *  window draws them from Steam; only the one picked is downloaded. */
export type ArtGame = {
  name: string;
  /** Its key in the shop: `steam-<app id>`, or the store's name and its id. */
  id: string;
  /** Steam's app id, which its screenshots are asked by; null for a game only
   *  the Microsoft Store or GOG sells. */
  appId: number | null;
  /** Every word asked for is in the name; when none is, these are the series. */
  whole: boolean;
  /** Its covers and wide art from every store that has it, Steam's first,
   *  and the other stores' screenshots. Steam's come from `artScreenshots`. */
  pictures: ArtPic[];
};

/** The stores the shop's pictures come from. */
export type ArtStore = "steam" | "microsoft" | "gog" | "vndb" | "steamgriddb";

/** One picture in the shop: `thumb` for the shelf, `full` for the one picked.
 *  The size is there when the store gives it; `artSize` reads the rest. */
export type ArtPic = {
  thumb: string;
  full: string;
  kind: "cover" | "hero" | "shot";
  store: ArtStore;
  width?: number;
  height?: number;
};

/** One screenshot, small for the shelf and full size for the one picked. */
export type ArtShot = { thumb: string; full: string };

/** The games whose covers and backgrounds can be picked for `query`. */
export function artSearch(query: string): Promise<ArtGame[]> {
  return invoke<ArtGame[]>("art_search", { query });
}

const shots = new Map<number, Promise<ArtShot[]>>();

/** A game's screenshots, asked once a session: the shop counts every game's
 *  as soon as it lists them. */
export function artScreenshots(appId: number): Promise<ArtShot[]> {
  let p = shots.get(appId);
  if (!p) {
    p = invoke<ArtShot[]>("art_screenshots", { appId }).catch(() => []);
    shots.set(appId, p);
  }
  return p;
}

/** Download one of Steam's pictures as a game's own cover (or background),
 *  the same slot a file of theirs goes in. */
export async function setCustomCoverFromUrl(
  key: string,
  url: string,
  background = false,
): Promise<void> {
  await invoke("set_custom_cover_from_url", { key, url, background });
  customCoverCache.set(customKey(key, background), true);
  changed(key, background);
}

/** A copy of a picture from the shop saved in the pictures folder, under
 *  `Hoard` (a desktop background, say), screenshots at the size they were
 *  uploaded. `name` is the file's name without its extension. Resolves to
 *  where it went; the game itself is left as it is. */
const sizes = new Map<string, Promise<[number, number] | null>>();

/** A shop picture's size in pixels, as Download and Use get it, read from
 *  its first bytes; asked once a session. Null when it cannot be had. */
export function artSize(url: string): Promise<[number, number] | null> {
  let p = sizes.get(url);
  if (!p) {
    p = invoke<[number, number] | null>("art_size", { url }).catch(() => null);
    sizes.set(url, p);
  }
  return p;
}

export function saveArtCopy(url: string, name: string): Promise<string> {
  return invoke<string>("save_art_copy", { url, name });
}

/** A copy of what a game wears now, saved where `saveArtCopy` saves: its
 *  cover, or with `background`, its wide art as it came from Steam (or one of
 *  the person's own), never the darkened background the page shows. */
export function saveCurrentArt(
  key: string,
  appId: number | null,
  background: boolean,
  name: string,
): Promise<string> {
  return invoke<string>("save_current_art", { key, appId, background, name });
}

/** Backgrounds the shop has tried on, made as the window will show them, by
 *  the picture they came from. A few at most: each one is a whole picture. */
const stagePreviews = new Map<string, Promise<string | null>>();
const STAGE_PREVIEWS_KEPT = 8;

/** A background the shop is trying on, made the way it will be once used
 *  (`art_stage_preview`: a screenshot's black bands off, toned as every
 *  background is). Null when it cannot be made; the picture as Steam serves
 *  it stands in until then. */
export function artStagePreview(url: string): Promise<string | null> {
  const known = stagePreviews.get(url);
  if (known) return known;
  const made = invoke<ArrayBuffer>("art_stage_preview", { url })
    .then((buf) =>
      buf instanceof ArrayBuffer && buf.byteLength > 0
        ? URL.createObjectURL(new Blob([buf], { type: mimeOf(buf) }))
        : null,
    )
    .catch(() => null);
  stagePreviews.set(url, made);
  if (stagePreviews.size > STAGE_PREVIEWS_KEPT) {
    const [oldest, gone] = stagePreviews.entries().next().value as [string, Promise<string | null>];
    stagePreviews.delete(oldest);
    void gone.then((u) => u && URL.revokeObjectURL(u));
  }
  return made;
}

/** What the shop is trying on a game, drawn in place of its own art while it
 *  is open: its cover on every frame of the game (`Cover.svelte`), and the
 *  picture behind the page (`Stage.svelte`). Null when nothing is. */
export const artPreview = writable<{ key: string; cover?: string; background?: string } | null>(
  null,
);
