<script lang="ts">
  /**
   * Settings in the console: the language, then the four groups and their
   * sections on the left, the chosen section on the right, scrolling as one
   * page. Same two rules as
   * the Collection: moving the focus down the list is what opens a section, and
   * coming back to the list lands on the open one.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { enter } from "../enter";
  import { byKeys, navFocus } from "../../lib/actions/spatialNav";
  import { auth } from "../../lib/stores/auth";
  import { hydratePrefs } from "../../lib/stores/prefs";
  import AppSections from "./AppSections.svelte";
  import ArtSection from "./ArtSection.svelte";
  import CloudSections from "./CloudSections.svelte";
  import ControlsSection from "./ControlsSection.svelte";
  import SpaceSection from "./SpaceSection.svelte";
  import ProtonSection from "./ProtonSection.svelte";
  import { osTag } from "../../lib/os";
  import LogsSection from "./LogsSection.svelte";
  import HelpSection from "./HelpSection.svelte";
  import AccountSection from "./AccountSection.svelte";
  import DiagnosticsSection from "./DiagnosticsSection.svelte";
  import MoreSections from "./MoreSections.svelte";
  import SavesSections from "./SavesSections.svelte";
  import { visibleGroups, type SectionId } from "./tree";
  import { SECTION_KEY as KEY, wantedSection } from "./open";

  let current = $state<SectionId>((localStorage.getItem(KEY) as SectionId | null) ?? "general");
  $effect(() => {
    const wanted = $wantedSection;
    if (!wanted) return;
    current = wanted;
    wantedSection.set(null);
  });
  $effect(() => {
    try {
      localStorage.setItem(KEY, current);
    } catch {
      /* best-effort */
    }
  });

  let diagnostics = $state(sessionStorage.getItem("hoard-diagnostics-unlocked") === "1");
  const groups = $derived(
    visibleGroups({
      server: $auth.user != null && $auth.user.is_cloud_server !== true,
      linux: osTag() === "linux",
    }),
  );
  const all = $derived(groups.flatMap((g) => g.sections));
  const section = $derived(all.find((s) => s.id === current) ?? all[0]);

  onMount(() => void hydratePrefs());

  // ---- focus

  let list = $state<HTMLElement | null>(null);
  let page = $state<HTMLElement | null>(null);

  // A section opens at its top, not as far down as the last one was read.
  $effect(() => {
    void section.id;
    page?.scrollTo(0, 0);
  });

  function itemOf(id: string): HTMLElement | null {
    return list?.querySelector<HTMLElement>(`[data-section="${id}"]`) ?? null;
  }

  function onListFocusIn(e: FocusEvent) {
    const item = (e.target as HTMLElement).closest<HTMLElement>("[data-section]");
    if (!item || !byKeys()) return;
    const from = e.relatedTarget as Node | null;
    if (!from || !list?.contains(from)) {
      const home = itemOf(section.id);
      if (home && home !== item) {
        navFocus(home);
        return;
      }
    }
    current = item.dataset.section as SectionId;
  }

  function pick(id: SectionId) {
    current = id;
    if (!byKeys()) return;
    // A on a section goes into it, onto the first thing it offers.
    queueMicrotask(() => {
      const first = page?.querySelector<HTMLElement>(
        '.cx-body :is(button, input):not([disabled], [tabindex="-1"])',
      );
      if (first) navFocus(first);
    });
  }

  $effect(() => {
    const el = page;
    if (!el) return;
    el.addEventListener("keydown", onPageKey);
    return () => el.removeEventListener("keydown", onPageKey);
  });

  function onPageKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    if ((e.target as HTMLElement).closest('[role="dialog"], [data-nav-popup]')) return;
    const home = itemOf(section.id);
    if (!home) return;
    e.preventDefault();
    navFocus(home);
  }
</script>

<div class="cx-col set">
  <nav
    class="cx-setnav scroll"
    bind:this={list}
    data-nav-region
    aria-label={$_("nav.settings")}
    onfocusin={onListFocusIn}
  >
    {#each groups as g (g.id)}
      <div class="cx-setgrp">{$_(g.key)}</div>
      {#each g.sections as s (s.id)}
        <button
          type="button"
          class="cx-setitem"
          data-section={s.id}
          data-tip={$_(`tip.sec_${s.id}`)}
          data-nav-start={s.id === section.id ? "" : undefined}
          tabindex={s.id === section.id ? 0 : -1}
          aria-current={s.id === section.id ? "page" : undefined}
          onclick={() => pick(s.id)}
        >
          {$_(s.key)}
        </button>
      {/each}
    {/each}
  </nav>

  <div class="cx-page scroll" bind:this={page} data-nav-region role="region" data-back="console.hint_menu">
    <div class="cx-pagein" use:enter={section.id}>
      <div class="cx-sethead"><h1>{$_(section.key)}</h1></div>
      <div class="cx-body">
        {#if section.id === "general" || section.id === "notifications"}
          <AppSections id={section.id} />
        {:else if section.id === "controls"}
          <ControlsSection />
          <MoreSections id="overlay" />
        {:else if section.id === "space"}
          <SpaceSection />
        {:else if section.id === "proton"}
          <ProtonSection />
        {:else if section.id === "art"}
          <ArtSection />
        {:else if section.id === "help"}
          <HelpSection />
          <LogsSection />
          <!-- Five taps on the version in About unlock it. -->
          {#if diagnostics}<DiagnosticsSection />{/if}
        {:else if section.id === "sync" || section.id === "detection" || section.id === "versions"}
          <SavesSections id={section.id} />
        {:else if section.id === "account"}
          <AccountSection />
        {:else if section.id === "server"}
          <CloudSections />
        {:else if section.id === "privacy"}
          <MoreSections id="privacy" />
        {:else if section.id === "about"}
          <MoreSections id="about" onUnlock={() => (diagnostics = true)} />
        {/if}
      </div>
    </div>
  </div>
</div>
