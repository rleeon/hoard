<script lang="ts">
  /** The list's filter, order and collapsible search, in the top bar while the
   *  Collection is open. */
  import { onDestroy, tick } from "svelte";
  import { _ } from "svelte-i18n";
  import { ArrowDownWideNarrow, Check, ChevronLeft, ChevronRight, Cloud, CloudOff, Gamepad2, Plus, Search, X } from "@lucide/svelte";
  import type { Filter, Order } from "./model";
  import { offerUndo } from "../../lib/actions/navUndo";
  import { byKeys, navFocus } from "../../lib/actions/spatialNav";
  import { typeHere } from "../../lib/stores/keyboard";
  import { listCounts, listFilter, listOrder, listQuery } from "./view";

  const ORDERS: Order[] = ["recent", "played", "size", "name"];
  const FILTERS: { id: Filter; key: string; icon?: typeof Check }[] = [
    { id: "all", key: "console.filter_all" },
    { id: "tracked", key: "console.filter_tracked", icon: Check },
    { id: "detected", key: "console.filter_detected", icon: Plus },
    { id: "cloud", key: "console.filter_cloud", icon: Cloud },
    { id: "played", key: "console.filter_played", icon: Gamepad2 },
    { id: "no_store_cloud", key: "console.filter_no_store_cloud", icon: CloudOff },
  ];

  const IDS = FILTERS.map((f) => f.id);
  const shown = $derived(FILTERS.find((f) => f.id === $listFilter) ?? FILTERS[0]);
  const step = <T,>(list: T[], now: T, by: number) => list[(list.indexOf(now) + by + list.length) % list.length];

  let searching = $state(false);
  let input = $state<HTMLInputElement | null>(null);
  let box = $state<HTMLElement | null>(null);
  let opener = $state<HTMLButtonElement | null>(null);
  const searchOpen = $derived(searching || $listQuery.length > 0);

  async function openSearch() {
    searching = true;
    await tick();
    if (input) typeHere(input);
  }

  /** From the keys the focus goes back to what opened it, not to nothing. */
  async function closeSearch() {
    const back = byKeys() && !!box?.contains(document.activeElement);
    listQuery.set("");
    searching = false;
    if (!back) return;
    await tick();
    if (opener) navFocus(opener);
  }

  function onEscape(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    const words = $listQuery;
    void closeSearch();
    offerUndo(async () => {
      if (gone) return;
      searching = true;
      listQuery.set(words);
      await tick();
      if (input) navFocus(input);
    });
  }

  function onWindowKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      void openSearch();
      return;
    }
    if (e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.matches("input, textarea, select, [contenteditable='true']") ||
          target.closest('[role="dialog"]'))
      ) {
        return;
      }
      e.preventDefault();
      void openSearch();
    }
  }

  let gone = false;
  onDestroy(() => {
    gone = true;
    listQuery.set("");
  });
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="cx-listctl" data-nav-region data-tour="cx-head">
  {#if searchOpen}
    <label class="cx-search" data-back="console.hint_close" bind:this={box}>
      <Search size="1em" class="ico" aria-hidden="true" />
      <input
        bind:this={input}
        type="text"
        class="cx-search-in"
        bind:value={$listQuery}
        placeholder={$_("library.search")}
        aria-label={$_("library.search")}
        onkeydown={onEscape}
        onblur={(e) => {
          if (!$listQuery.trim() && !box?.contains(e.relatedTarget as Node | null)) void closeSearch();
        }}
      />
      <button
        type="button"
        class="cx-search-x"
        aria-label={$_("common.close")}
        onmousedown={(e) => e.preventDefault()}
        onkeydown={onEscape}
        onclick={closeSearch}><X size="0.95em" /></button
      >
    </label>
  {:else}
    <span class="cx-lim" data-tip={$_("tip.list_filter")}>
      <button type="button" aria-label={$_("console.less")} onclick={() => listFilter.set(step(IDS, shown.id, -1))}
        ><ChevronLeft size="1em" /></button
      >
      <b>
        {#if shown.icon}<shown.icon size="1em" />{/if}{$_(shown.key)}
        {#if $listCounts}<span class="c">{$listCounts[shown.id]}</span>{/if}
      </b>
      <button type="button" aria-label={$_("console.more")} onclick={() => listFilter.set(step(IDS, shown.id, 1))}
        ><ChevronRight size="1em" /></button
      >
    </span>
    <span class="cx-lim" data-tip={$_("tip.list_order")}>
      <span class="ico" role="img" aria-label={$_("console.order")}
        ><ArrowDownWideNarrow size="1.1em" /></span
      >
      <button type="button" aria-label={$_("console.less")} onclick={() => listOrder.set(step(ORDERS, $listOrder, -1))}
        ><ChevronLeft size="1em" /></button
      >
      <b>{$_(`console.order_${$listOrder}`)}</b>
      <button type="button" aria-label={$_("console.more")} onclick={() => listOrder.set(step(ORDERS, $listOrder, 1))}
        ><ChevronRight size="1em" /></button
      >
    </span>
    <button
      type="button"
      class="cx-search-btn"
      bind:this={opener}
      aria-label={$_("library.search")}
      data-tip={$_("library.search")}
      onclick={() => void openSearch()}><Search size="1em" /></button
    >
  {/if}
</div>
