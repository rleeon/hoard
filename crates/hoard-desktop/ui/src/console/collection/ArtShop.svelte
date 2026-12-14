<script lang="ts">
  /**
   * «Covers and backgrounds»: a game's pictures picked by name from Steam's,
   * laid out like a shop over the whole window. Design A of three, chosen on
   * 14-12-2026 over B (the game's own page turned into the fitting room) and
   * C (inside Rename): a window of its own that opens where you click, with
   * the most pictures in sight at once.
   *
   * The search starts from the game's name. The service compares it with the
   * catalogue, initials and roman numerals included, and a name it lacks
   * brings the series (`GTA 6` brings every Grand Theft Auto); the store
   * fills in a game too new for it (`covers.rs`, `art_search`). The pictures
   * are drawn straight from Steam. Only the one used is downloaded, into the
   * slot a file of your own goes in: nothing is hosted by us, and it changes
   * this device only.
   *
   * What is picked is tried on at once behind the window, on the page and on
   * every cover of the game (`artPreview`), and «Full screen» puts the shop
   * away to show it at its real size, which B had and A lacked. Closing
   * without using it leaves the game as it was.
   *
   * «Download» keeps a copy of what is picked in the pictures folder, for a
   * desktop background, say (asked for on 14-12-2026); the game is left as it
   * is. Screenshots go at the size they were uploaded (`save_art_copy`).
   */
  import { onDestroy, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { _ } from "svelte-i18n";
  import { Check, Download, ImageUp, Maximize2, Search, Undo2, X } from "@lucide/svelte";
  import { navPopup } from "../../lib/actions/spatialNav";
  import PathLink from "../../lib/components/PathLink.svelte";
  import {
    artPreview,
    artScreenshots,
    artStagePreview,
    artSearch,
    coverUrl,
    heroUrl,
    saveArtCopy,
    setCustomCoverFromUrl,
    type ArtGame,
    type ArtShot,
  } from "../../lib/stores/covers";
  import { toastError } from "../../lib/stores/toasts";
  import { portal } from "../portal";
  import StagePicture from "../StagePicture.svelte";
  import { stageShape } from "../stageShape";

  let {
    artKey,
    name,
    appId = null,
    start = "cover",
    ownCover = false,
    ownBackground = false,
    onPickFile,
    onDrop,
    onClose,
  }: {
    artKey: string;
    name: string;
    appId?: number | null;
    start?: "cover" | "background";
    ownCover?: boolean;
    ownBackground?: boolean;
    onPickFile: (background: boolean) => void;
    onDrop: (background: boolean) => void;
    onClose: () => void;
  } = $props();

  type Kind = "cover" | "hero" | "shot";
  type Item = { thumb: string; full: string; game: ArtGame; kind: Kind };

  let query = $state(untrack(() => name));
  let asked = $state("");
  let games = $state<ArtGame[]>([]);
  let searching = $state(true);
  let failed = $state(false);
  let tab = $state<"cover" | "background">(untrack(() => start));
  let only = $state<number | null>(null);
  let shotsOf = $state<Record<number, ArtShot[]>>({});
  const broken = new SvelteSet<string>();
  let cover = $state<Item | null>(null);
  let background = $state<Item | null>(null);
  let saving = $state(false);
  let done = $state(false);
  let peek = $state(false);
  let copying = $state(false);
  let copied = $state<string[]>([]);

  // ---- the search, once the typing rests

  let seq = 0;
  $effect(() => {
    const q = query.trim();
    const mine = ++seq;
    const wait = setTimeout(() => void find(q, mine), asked === "" ? 0 : 320);
    return () => clearTimeout(wait);
  });

  async function find(q: string, mine: number) {
    searching = true;
    failed = false;
    let found: ArtGame[] = [];
    try {
      found = q === "" ? [] : await artSearch(q);
    } catch {
      failed = true;
    }
    if (mine !== seq) return;
    // The game's own art first, when the name finds it.
    const own = found.findIndex((g) => g.appId === appId);
    if (own > 0) found = [found[own], ...found.slice(0, own), ...found.slice(own + 1)];
    games = found;
    asked = q;
    only = null;
    searching = false;
    void countShots(found, mine);
  }

  /** Every game's screenshots, four asks at a time, so the backgrounds are
   *  counted before they are looked at. */
  async function countShots(list: ArtGame[], mine: number) {
    const queue = [...list];
    const worker = async () => {
      for (let g = queue.shift(); g; g = queue.shift()) {
        const shots = await artScreenshots(g.appId);
        if (mine !== seq) return;
        shotsOf[g.appId] = shots;
      }
    };
    await Promise.all([worker(), worker(), worker(), worker()]);
  }

  // ---- what the shelves hold

  const shown = $derived(only == null ? games : games.filter((g) => g.appId === only));
  const covers = $derived(
    shown
      .map((g): Item => ({ thumb: g.coverSmall, full: g.cover, game: g, kind: "cover" }))
      .filter((i) => !broken.has(i.thumb)),
  );
  const backgrounds = $derived(
    shown
      .flatMap((g): Item[] => [
        { thumb: g.hero, full: g.hero, game: g, kind: "hero" },
        ...(shotsOf[g.appId] ?? []).map((s): Item => ({ ...s, game: g, kind: "shot" })),
      ])
      .filter((i) => !broken.has(i.thumb)),
  );
  // Counted over every game, whichever one is picked out.
  const coverCount = $derived(games.filter((g) => !broken.has(g.coverSmall)).length);
  const backgroundCount = $derived(
    games.reduce(
      (n, g) =>
        n +
        (broken.has(g.hero) ? 0 : 1) +
        (shotsOf[g.appId] ?? []).filter((s) => !broken.has(s.thumb)).length,
      0,
    ),
  );

  /** The words every name starts with, when there are two names or more:
   *  the series. `Grand Theft Auto` for the saga, null for a mixed bag. */
  const series = $derived.by(() => {
    if (games.length < 2) return null;
    const bare = (w: string) => w.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    const words = games.map((g) => g.name.split(/\s+/));
    let k = 0;
    while (words.every((w) => w[k] != null && bare(w[k]) === bare(words[0][k]))) k++;
    const lead = words[0].slice(0, k).join(" ").replace(/[\s:,–—-]+$/u, "");
    return lead === "" ? null : lead;
  });

  /** A name short enough for a chip: the series by its initials when that is
   *  how it was asked for (`GTA: Vice City`), else what follows it. */
  function short(full: string): string {
    if (!series || !full.startsWith(series)) return full;
    const initials = series
      .split(/\s+/)
      .map((w) => w[0])
      .join("")
      .toUpperCase();
    if (asked.split(/\s+/)[0]?.toUpperCase() === initials) return initials + full.slice(series.length);
    const rest = full.slice(series.length).replace(/^[\s:,–—-]+/u, "");
    return rest === "" ? full : rest;
  }

  const note = $derived.by(() => {
    if (searching) return null;
    if (failed) return $_("console.art_offline");
    if (asked === "") return null;
    if (games.length === 0) return $_("console.art_none");
    if (games.some((g) => g.whole)) return null;
    return series
      ? $_("console.art_series", { values: { query: asked, series, n: games.length } })
      : $_("console.art_near", { values: { query: asked } });
  });

  // ---- trying on

  function pick(item: Item) {
    done = false;
    copied = [];
    if (item.kind === "cover") cover = cover?.full === item.full ? null : item;
    else background = background?.full === item.full ? null : item;
  }

  $effect(() => {
    const k = artKey;
    artPreview.set(
      cover || background ? { key: k, cover: cover?.full, background: background?.full } : null,
    );
  });
  onDestroy(() => artPreview.set(null));

  // What the game wears now, for the little page when nothing is picked.
  let nowCover = $state<string | null>(null);
  let nowBackground = $state<string | null>(null);
  $effect(() => {
    const k = artKey;
    const id = appId;
    void done;
    let alive = true;
    void coverUrl(k).then((u) => alive && (nowCover = u));
    void heroUrl(k, id).then((u) => alive && (nowBackground = u));
    return () => {
      alive = false;
    };
  });

  // The picked background in the little page as the window will show it
  // (black bands off), once made; its thumbnail until then.
  let bgMade = $state<{ from: string; url: string } | null>(null);
  $effect(() => {
    const from = background?.full;
    if (!from) return;
    let alive = true;
    void artStagePreview(from).then(async (url) => {
      if (!url) return;
      await stageShape(url);
      if (alive) bgMade = { from, url };
    });
    return () => {
      alive = false;
    };
  });
  const miniBackground = $derived(
    background ? (bgMade?.from === background.full ? bgMade.url : background.thumb) : nowBackground,
  );

  const caption = $derived.by(() => {
    const said = (i: Item) =>
      $_(i.kind === "cover" ? "console.art_cover_of" : i.kind === "hero" ? "console.art_hero_of" : "console.art_shot_of", {
        values: { game: i.game.name },
      });
    return [cover, background].filter((i): i is Item => i != null).map(said);
  });

  const useLabel = $derived(
    cover && background
      ? $_("console.art_use_both")
      : background
        ? $_("console.art_use_background")
        : $_("console.art_use_cover"),
  );

  async function use() {
    if (saving || (!cover && !background)) return;
    saving = true;
    try {
      if (cover) await setCustomCoverFromUrl(artKey, cover.full, false);
      if (background) await setCustomCoverFromUrl(artKey, background.full, true);
      cover = null;
      background = null;
      peek = false;
      done = true;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      saving = false;
    }
  }

  // ---- a copy for the user, the game left as it is

  /** The file's name as the user reads it: the game, then what it is. */
  const fileName = (i: Item) =>
    `${i.game.name} - ${$_(i.kind === "cover" ? "console.art_cover" : i.kind === "hero" ? "console.art_hero" : "console.art_shot")}`;

  async function download() {
    const picked = [cover, background].filter((i): i is Item => i != null);
    if (copying || picked.length === 0) return;
    copying = true;
    try {
      const saved: string[] = [];
      for (const item of picked) saved.push(await saveArtCopy(item.full, fileName(item)));
      copied = saved;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      copying = false;
    }
  }

  /** The last part of a path, whichever separator the system uses. */
  const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;

  // ---- full screen: the shop away, the page with what is picked on it

  $effect(() => {
    if (!peek) return;
    const back = (e: Event) => {
      // Before the shop's own Escape, which would close it.
      e.preventDefault();
      e.stopPropagation();
      peek = false;
    };
    window.addEventListener("keydown", back, true);
    return () => window.removeEventListener("keydown", back, true);
  });
</script>

<div use:portal>
  <div class="cx cx-layer cx-shop-layer" class:peek>
    <div class="cx-shop-veil" aria-hidden="true" onclick={onClose}></div>
    <div class="cx-shop" role="dialog" aria-modal="true" aria-label={$_("console.art_title")} use:navPopup={onClose}>
      <header class="head">
        <div class="title">
          <h2>{$_("console.art_title")}</h2>
          <div class="sub">{$_("console.art_for", { values: { name } })}</div>
        </div>
        <label class="cx-search find">
          <Search size="1.1em" />
          <input class="cx-search-in" bind:value={query} placeholder={$_("console.art_search_ph")} spellcheck="false" />
          {#if query !== ""}
            <button type="button" class="cx-search-x" aria-label={$_("console.art_clear")} onclick={() => (query = "")}
              ><X size="0.95em" /></button
            >
          {/if}
        </label>
        <button type="button" class="cx-btn muted close" onclick={onClose}><X size="1.05em" />{$_("common.close")}</button>
      </header>

      {#if note}<div class="note" role="status">{note}</div>{/if}

      <div class="filters">
        <button type="button" class="cx-chip" aria-pressed={tab === "cover"} onclick={() => (tab = "cover")}
          >{$_("console.art_covers")} · {coverCount}</button
        >
        <button type="button" class="cx-chip" aria-pressed={tab === "background"} onclick={() => (tab = "background")}
          >{$_("console.art_backgrounds")} · {backgroundCount}</button
        >
        {#if games.length > 1}
          <span class="sep" aria-hidden="true"></span>
          <div class="games">
            <button type="button" class="cx-chip" aria-pressed={only == null} onclick={() => (only = null)}
              >{$_("console.art_all")}</button
            >
            {#each games as g (g.appId)}
              <button
                type="button"
                class="cx-chip"
                aria-pressed={only === g.appId}
                title={g.name}
                onclick={() => (only = only === g.appId ? null : g.appId)}>{short(g.name)}</button
              >
            {/each}
          </div>
        {/if}
      </div>

      <div class="body">
        <div class="shelf" class:wide={tab === "background"} aria-busy={searching}>
          {#if searching && games.length === 0}
            <div class="empty">{$_("console.art_searching")}</div>
          {/if}
          {#each tab === "cover" ? covers : backgrounds as item (item.thumb)}
            {@const on = (tab === "cover" ? cover : background)?.full === item.full}
            <div class="item">
              <button
                type="button"
                class="pic"
                class:on
                aria-pressed={on}
                aria-label={item.game.name}
                title={item.game.name}
                onclick={() => pick(item)}
              >
                <img src={item.thumb} alt="" loading="lazy" draggable="false" onerror={() => broken.add(item.thumb)} />
                {#if item.kind !== "cover"}
                  <span class="kind">{$_(item.kind === "hero" ? "console.art_hero" : "console.art_shot")}</span>
                {/if}
                {#if on}<span class="tick" aria-hidden="true"><Check size="1em" strokeWidth={3} /></span>{/if}
              </button>
              <div class="cap">{short(item.game.name)}</div>
            </div>
          {/each}
        </div>

        <aside class="room">
          <h3>{$_("console.art_preview")}</h3>
          <div class="mini">
            {#if miniBackground}
              <StagePicture url={miniBackground} />
            {/if}
            <span class="t">{name}</span>
            {#if cover?.thumb ?? nowCover}
              <img class="cv" src={cover?.thumb ?? nowCover} alt="" draggable="false" />
            {/if}
          </div>
          <div class="said" role="status">
            {#if done}
              {$_("console.art_done")}
            {:else if caption.length}
              {#each caption as line (line)}<div>{line}</div>{/each}
            {:else}
              {$_("console.art_pick_hint")}
            {/if}
          </div>
          <button type="button" class="cx-btn use" disabled={saving || (!cover && !background)} onclick={use}>
            {saving ? $_("console.art_saving") : useLabel}
          </button>
          <button
            type="button"
            class="cx-btn muted"
            disabled={!cover && !background}
            data-tip={$_("tip.art_fullscreen")}
            onclick={() => (peek = true)}><Maximize2 size="1.05em" />{$_("console.art_fullscreen")}</button
          >
          <button
            type="button"
            class="cx-btn muted"
            disabled={copying || copied.length > 0 || (!cover && !background)}
            data-tip={$_("tip.art_download")}
            onclick={download}
            ><Download size="1.05em" />{copying ? $_("console.art_saving") : $_("console.art_download")}</button
          >
          {#if copied.length}
            <div class="copied" role="status">
              {$_("console.art_copied")}
              {#each copied as path (path)}<div><PathLink {path} label={baseName(path)} /></div>{/each}
            </div>
          {/if}
          <div class="more">
            <button type="button" class="cx-btn ghost" onclick={() => onPickFile(tab === "background")}
              ><ImageUp size="1.05em" />{$_("console.art_own_file")}</button
            >
            {#if tab === "cover" ? ownCover : ownBackground}
              <button type="button" class="cx-btn ghost" onclick={() => onDrop(tab === "background")}
                ><Undo2 size="1.05em" />{$_("console.drop_own")}</button
              >
            {/if}
          </div>
        </aside>
      </div>
    </div>

    {#if peek}
      <!-- The page with the picks on it; any key or a click brings the shop back. -->
      <button type="button" class="cx-shop-peek" aria-label={$_("console.art_back")} onclick={() => (peek = false)}></button>
      <div class="cx-shop-bar">
        <span>{$_("console.art_peek_hint")}</span>
        <button type="button" class="cx-btn muted" onclick={() => (peek = false)}>{$_("console.art_back")}</button>
        <button type="button" class="cx-btn muted" disabled={copying || copied.length > 0} data-tip={$_("tip.art_download")} onclick={download}
          ><Download size="1.05em" />{copied.length ? $_("console.art_copied_short") : copying ? $_("console.art_saving") : $_("console.art_download")}</button
        >
        <button type="button" class="cx-btn" disabled={saving} onclick={use}>{saving ? $_("console.art_saving") : useLabel}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .cx-shop-layer {
    padding: calc(var(--u) * 26) calc(var(--u) * 34);
  }
  /* A flat dark layer, no blur: WebKitGTK draws a live blur on the CPU on
     some machines. Light enough that the picked background shows round it. */
  .cx-shop-veil {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.55);
    animation: cx-fade-in 0.16s ease-out;
  }
  .cx-shop {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 14);
    padding: calc(var(--u) * 26) calc(var(--u) * 30) calc(var(--u) * 24);
    border-radius: calc(var(--u) * 32);
    border: 1px solid var(--line);
    background: color-mix(in oklab, var(--l1) 94%, transparent);
    box-shadow: 0 calc(var(--u) * 30) calc(var(--u) * 80) rgb(0 0 0 / 0.6);
    overflow: hidden;
    animation: cx-dlg-in 0.2s var(--spring);
    transition: opacity 0.2s ease-out;
  }
  .peek .cx-shop,
  .peek .cx-shop-veil {
    opacity: 0;
    pointer-events: none;
  }
  .head {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 24);
  }
  .title {
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: calc(var(--u) * 28);
    font-weight: 900;
    letter-spacing: -0.01em;
  }
  .sub {
    color: var(--ink2);
    font-weight: 600;
    font-size: calc(var(--u) * 14);
  }
  .find {
    height: calc(var(--u) * 42);
    padding: 0 calc(var(--u) * 10) 0 calc(var(--u) * 16);
    font-size: calc(var(--u) * 16);
  }
  .find .cx-search-in {
    width: calc(var(--u) * 300);
  }
  .close {
    margin-left: auto;
  }
  .note {
    padding: calc(var(--u) * 10) calc(var(--u) * 16);
    border-radius: calc(var(--u) * 14);
    background: var(--fill-lo);
    color: var(--ink2);
    font-weight: 650;
    font-size: calc(var(--u) * 14);
  }
  .filters {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 8);
    min-width: 0;
  }
  .sep {
    flex: none;
    width: 1px;
    align-self: stretch;
    background: var(--line);
    margin: 0 calc(var(--u) * 6);
  }
  /* The games in a row of their own that scrolls sideways, bar hidden. */
  .games {
    display: flex;
    gap: calc(var(--u) * 8);
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
    padding: calc(var(--u) * 4) 0;
  }
  .filters .cx-chip {
    flex: none;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) calc(var(--u) * 320);
    gap: calc(var(--u) * 24);
  }
  .shelf {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: calc(var(--u) * 20) calc(var(--u) * 16);
    align-content: start;
    overflow-y: auto;
    padding: calc(var(--u) * 8);
    min-height: 0;
  }
  .shelf.wide {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
  .empty {
    grid-column: 1 / -1;
    color: var(--ink3);
    font-weight: 650;
  }
  .item {
    min-width: 0;
  }
  .pic {
    all: unset;
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 2 / 3;
    border-radius: var(--r-cover);
    background: var(--l2);
    overflow: hidden;
    cursor: pointer;
    box-shadow: 0 calc(var(--u) * 8) calc(var(--u) * 20) rgb(0 0 0 / 0.45);
    transition: transform 0.3s cubic-bezier(0.22, 0.8, 0.28, 1);
  }
  .wide .pic {
    aspect-ratio: 16 / 9;
    border-radius: calc(var(--u) * 14);
  }
  .pic img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .pic:hover {
    transform: scale(1.03);
  }
  .pic.on {
    outline: calc(var(--u) * 3) solid var(--ink);
    outline-offset: calc(var(--u) * 3);
  }
  .pic:focus-visible,
  .pic:global([data-nav-focus]) {
    outline: 2px solid var(--nav-ring);
    outline-offset: calc(var(--u) * 3);
  }
  .tick {
    position: absolute;
    top: calc(var(--u) * 8);
    right: calc(var(--u) * 8);
    width: calc(var(--u) * 28);
    height: calc(var(--u) * 28);
    border-radius: 50%;
    background: var(--ink);
    color: var(--l1);
    display: grid;
    place-items: center;
    font-size: calc(var(--u) * 16);
  }
  .kind {
    position: absolute;
    left: calc(var(--u) * 8);
    bottom: calc(var(--u) * 8);
    padding: calc(var(--u) * 2) calc(var(--u) * 9);
    border-radius: 999px;
    background: rgb(0 0 0 / 0.62);
    font-weight: 800;
    font-size: calc(var(--u) * 12);
  }
  .cap {
    margin-top: calc(var(--u) * 7);
    font-weight: 700;
    font-size: calc(var(--u) * 13);
    color: var(--ink2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .room {
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 12);
    padding: calc(var(--u) * 18);
    border-radius: calc(var(--u) * 24);
    background: var(--fill-lo);
    min-height: 0;
    overflow-y: auto;
  }
  h3 {
    margin: 0;
    font-size: calc(var(--u) * 17);
    font-weight: 800;
  }
  /* The game's page in small: its background, its name, its cover. */
  .mini {
    position: relative;
    flex: none;
    aspect-ratio: 16 / 10;
    border-radius: calc(var(--u) * 16);
    overflow: hidden;
    background: var(--l2);
  }
  .mini::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, rgb(0 0 0 / 0.7), transparent 70%);
  }
  .mini .cv {
    position: absolute;
    z-index: 1;
    right: calc(var(--u) * 12);
    bottom: calc(var(--u) * 12);
    width: 27%;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    border-radius: calc(var(--u) * 8);
  }
  .mini .t {
    position: absolute;
    z-index: 1;
    left: calc(var(--u) * 14);
    right: 34%;
    bottom: calc(var(--u) * 14);
    font-weight: 900;
    font-size: calc(var(--u) * 22);
    line-height: 1.1;
    text-shadow: var(--halo-lg);
    overflow-wrap: anywhere;
  }
  .said {
    color: var(--ink2);
    font-weight: 600;
    font-size: calc(var(--u) * 14);
    line-height: 1.45;
  }
  .room .cx-btn {
    justify-content: center;
  }
  .copied {
    color: var(--ink2);
    font-weight: 600;
    font-size: calc(var(--u) * 13);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .use {
    font-size: calc(var(--u) * 15);
    padding: calc(var(--u) * 11) calc(var(--u) * 16);
  }
  .more {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 6);
  }
  .cx-shop-peek {
    all: unset;
    position: fixed;
    inset: 0;
    cursor: pointer;
  }
  .cx-shop-bar {
    position: fixed;
    left: 50%;
    bottom: calc(var(--u) * 28);
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 12);
    padding: calc(var(--u) * 8) calc(var(--u) * 8) calc(var(--u) * 8) calc(var(--u) * 20);
    border-radius: 999px;
    background: color-mix(in oklab, var(--l1) 92%, transparent);
    border: 1px solid var(--line);
    color: var(--ink2);
    font-weight: 650;
    font-size: calc(var(--u) * 14);
    white-space: nowrap;
    animation: cx-fade-in 0.2s ease-out;
  }
</style>
