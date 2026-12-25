<script lang="ts">
  /** A console's page: its photo and what can be done with all of its games at
   *  once, then the games, one per row. A row opens the game's own page, which
   *  goes back here (`Collection.svelte`). */
  import { _ } from "svelte-i18n";
  import { ChevronRight, FolderOpen, Search, Upload, X } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import Cover from "../../lib/components/Cover.svelte";
  import { toastError } from "../../lib/stores/toasts";
  import { formatBytes } from "../../lib/utils/format";
  import { consoleName } from "./consoles";
  import { sizeOf, type ConsoleGame, type GameState } from "./model";
  import StateMark from "./StateMark.svelte";

  let {
    tile,
    status,
    statusOf,
    nameOf,
    versionCounts,
    now,
    onOpen,
    onChanged,
  }: {
    tile: ConsoleGame;
    status: GameState;
    statusOf: (g: ConsoleGame) => GameState;
    nameOf: (g: ConsoleGame) => string;
    versionCounts: Record<string, number>;
    now: number;
    onOpen: (slug: string) => void;
    onChanged: () => void;
  } = $props();

  const id = $derived(tile.console?.id ?? "");
  const games = $derived(tile.console?.games ?? []);
  const name = $derived(consoleName(id));
  const here = $derived(tile.kind === "tracked" ? tile.saves : []);
  const bytes = $derived(tile.kind === "tracked" ? sizeOf(tile) : 0);
  const active = $derived(here.filter((s) => !s.paused));

  let find = $state("");
  const fold = (s: string) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase();
  const shown = $derived(games.filter((g) => fold(nameOf(g)).includes(fold(find.trim()))));

  const versionsOf = (g: ConsoleGame) =>
    g.saves.reduce((n, s) => n + (versionCounts[s.save_id] ?? s.cloud_version_num ?? 0), 0);

  let busy = $state(false);
  // One after another: forty at once would be forty uploads at once.
  async function backUp() {
    if (busy) return;
    busy = true;
    try {
      for (const s of active) await api.backupNow(s.save_id);
      onChanged();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      busy = false;
    }
  }
</script>

<section data-game-page>
  <div class="cx-hero">
    <div class="cover photo"><Cover slug={`console:${id}`} name={name.long} class="h-full w-full" fit="photo" /></div>
    <h1>{name.long}</h1>
    <div class="cx-meta">
      <StateMark {status} {now} />
      <span>{$_("console.games_count", { values: { count: games.length } })}</span>
      {#if bytes > 0}<span>{$_("console.size_here", { values: { size: formatBytes(bytes) } })}</span>{/if}
    </div>
    <div class="cx-acts">
      {#if here.length > 0}
        <button
          type="button"
          class="cx-btn"
          disabled={busy || active.length === 0}
          data-tip={$_("tip.back_up_console")}
          onclick={backUp}><Upload size="1.05em" />{$_("dashboard.back_up")}</button
        >
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.open_folder")}
          onclick={() => api.openFolder(here[0].local_path).catch((e) => toastError(String(e)))}
          ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
        >
      {/if}
    </div>
  </div>

  <div class="cx-body">
    <div class="head">
      <div class="cx-grp">{$_("console.games_title")}</div>
      <label class="cx-search">
        <Search size="1.05em" />
        <input
          class="cx-search-in"
          bind:value={find}
          placeholder={$_("console.find_in", { values: { name: name.short } })}
          aria-label={$_("console.find_in", { values: { name: name.long } })}
          spellcheck="false"
        />
        {#if find}
          <button type="button" class="cx-search-x" aria-label={$_("console.art_clear")} onclick={() => (find = "")}
            ><X size="1em" /></button
          >
        {/if}
      </label>
    </div>
    <div class="cx-row list">
      {#each shown as g (g.slug)}
        {@const versions = versionsOf(g)}
        {@const size = sizeOf(g)}
        <button type="button" class="game" data-slug={g.slug} onclick={() => onOpen(g.slug)}>
          <Cover appId={g.steamAppId} slug={g.slug} name={nameOf(g)} class="thumb" fit="smart" />
          <b>{nameOf(g)}</b>
          <span class="num">{versions > 0 ? `v${versions}` : ""}</span>
          <span class="num">{size > 0 ? formatBytes(size) : ""}</span>
          <span class="state"><StateMark status={statusOf(g)} {now} tile /></span>
          <ChevronRight size="1.1em" />
        </button>
      {:else}
        <p class="none">{$_("console.find_none")}</p>
      {/each}
    </div>
  </div>
</section>

<style>
  .photo {
    overflow: hidden;
    background: #fff;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    max-width: calc(var(--u) * 940);
    margin-bottom: calc(var(--u) * 6);
  }
  /* Dark on its own: a console's screen can be white right behind it. */
  .head .cx-search {
    background: rgb(0 0 0 / 0.66);
  }
  .head .cx-search-in {
    width: calc(var(--u) * 170);
  }
  .head .cx-search-in::placeholder {
    color: var(--ink2);
  }
  .list {
    display: block;
    padding: 0;
    overflow: hidden;
  }
  .game {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 12);
    width: 100%;
    padding: calc(var(--u) * 7) calc(var(--u) * 20) calc(var(--u) * 7) calc(var(--u) * 24);
    border: 0;
    border-top: 1px solid var(--line);
    background: none;
    color: var(--ink);
    text-align: left;
    cursor: pointer;
  }
  .game:first-child {
    border-top: 0;
  }
  .game:hover,
  .game:focus-visible {
    background: rgb(255 255 255 / 0.06);
  }
  /* Inside the row: the list cuts off what sticks out of it. */
  .game:global([data-nav-focus]) {
    outline-offset: calc(var(--u) * -3);
    border-radius: calc(var(--r-row) - var(--u) * 2);
  }
  .game :global(.thumb) {
    width: calc(var(--u) * 34);
    height: calc(var(--u) * 46);
    border-radius: calc(var(--u) * 5);
  }
  .game b {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 850;
    font-size: calc(var(--u) * 15);
  }
  .game > :global(svg) {
    color: var(--ink3);
  }
  .num {
    width: calc(var(--u) * 72);
    text-align: right;
    color: var(--ink3);
    font-weight: 700;
    font-size: calc(var(--u) * 13);
    font-variant-numeric: tabular-nums;
  }
  .state {
    width: calc(var(--u) * 112);
    display: flex;
    justify-content: flex-end;
  }
  /* The mark is drawn for a cover, pinned to its corner over a dark pill. */
  .state :global(.cx-stl) {
    position: static;
    padding: 0;
    background: none;
    max-width: 100%;
  }
  .none {
    padding: calc(var(--u) * 16) calc(var(--u) * 24);
    color: var(--ink3);
  }
</style>
