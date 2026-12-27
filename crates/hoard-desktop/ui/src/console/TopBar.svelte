<script lang="ts">
  /**
   * The top bar: the name, the three sections (drawn, each named in its
 * tooltip and for screen readers), the cloud only when it has
   * something to say (offline, uploading), the panels (update, activity, eye,
   * bell) and the clock. Sync and Automatic live in the bottom bar.
   *
   * When the window draws its own frame this is also the title bar: the old
   * strip hides on console routes (`html.console-shell`), the bar becomes the
   * drag region and ends in the window buttons. The resize grips and the edge
   * stay with the old bar's component, which is still mounted.
   *
   * The sections are the bumpers' pages: `spatialNav.ts` reads the entries of
   * `[data-nav-tabs]` the way it reads the sidebar's.
   */
  import { untrack } from "svelte";
  import { _, locale } from "svelte-i18n";
  import { push, router } from "svelte-spa-router";
  import {
    Languages,
    AlertCircle,
    Bell,
    CloudOff,
    CloudUpload,
    Eye,
    EyeOff,
    Gamepad2,
    Scroll,
    ScrollText,
    Trophy,
  } from "@lucide/svelte";
  import { prefs } from "../lib/stores/prefs";
  import { notifications } from "../lib/stores/notifications";
  import {
    eyeOpen,
    langOpen,
    notifOpen,
    openRepoPage,
    toggleEye,
    toggleLang,
    toggleLiveActivity,
    toggleNotif,
    updatePromptOpen,
  } from "../lib/stores/panels";
  import { lastReport } from "../lib/stores/updates";
  import WindowButtons from "./WindowButtons.svelte";
  import { cloudLoop } from "../lib/stores/live";
  import { activity } from "../lib/stores/agent";
  import { intlLocale } from "../lib/utils/format";
  import { current } from "./language";
  import Glyph from "./Glyph.svelte";
  import AnimIcon from "../lib/components/AnimIcon.svelte";
  import MarioStar from "../lib/components/MarioStar.svelte";
  import ListControls from "./collection/ListControls.svelte";
  import VaultDoor from "../lib/components/VaultDoor.svelte";

  // `main.ts` mounts the old bar, and sets this class, before the app exists.
  const ownFrame = document.documentElement.classList.contains("has-titlebar");
  const drag = ownFrame ? "" : undefined;

  const activityVisible = $derived($prefs?.live_activity_visible ?? true);
  const hasUpdate = $derived(!!($lastReport && ($lastReport.client.available || $lastReport.server?.available)));
  const updateTitle = $derived(
    $lastReport?.client.available
      ? $_("updates.client_available", { values: { latest: $lastReport.client.latest ?? "?" } })
      : $_("updates.server_available", { values: { latest: $lastReport?.server?.latest ?? "?" } }),
  );

  // Settings is the shelter door, in line like the two beside it.
  const SECTIONS = [
    { route: "/collection", key: "console.collection", icon: Gamepad2, props: {} },
    { route: "/stats", key: "console.stats", icon: Trophy, props: {} },
    { route: "/preferences", key: "nav.settings", icon: VaultDoor, props: { outline: true } },
  ];

  const offline = $derived($cloudLoop.status === "offline");
  const uploading = $derived(Object.values($activity).filter((a) => a.state === "uploading").length);

  // How much of its size the bar can keep: what it holds is as long as the
  // language, the filter and the zoom make it. Everything in it is sized in
  // `--u`, so what it asks for at full size is its width now over `fit`.
  let bar = $state<HTMLElement | null>(null);
  let fit = $state(1);
  $effect(() => {
    const el = bar;
    void router.location; // the list's controls come and go with the page
    if (!el) return;
    const measure = () => {
      const css = getComputedStyle(el);
      const parts = [...el.children].map((c) => c.getBoundingClientRect().width);
      const gaps = parseFloat(css.columnGap) * (parts.length - 1);
      const asked = parts.reduce((a, b) => a + b, parseFloat(css.paddingLeft) + parseFloat(css.paddingRight) + gaps);
      const now = untrack(() => fit);
      const next = Math.min(1, (el.clientWidth * now) / asked);
      if (Math.abs(next - now) > 0.004 || (next === 1 && now !== 1)) fit = next;
    };
    const seen = new ResizeObserver(measure);
    for (const part of [el, ...el.children]) seen.observe(part);
    return () => seen.disconnect();
  });

  // The clock repaints once a minute, on the minute, and not at all while the
  // window is hidden: nothing here may keep the CPU awake for a number that
  // nobody is looking at.
  let now = $state(new Date());
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = () => {
      now = new Date();
      clearTimeout(timer);
      if (!document.hidden) timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    };
    const onVisibility = () => (document.hidden ? clearTimeout(timer) : tick());
    tick();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  });
  const clock = $derived(
    now.toLocaleTimeString(intlLocale($locale), { hour: "2-digit", minute: "2-digit" }),
  );
</script>

<header
  class="cx-top"
  bind:this={bar}
  style:--bar-fit={fit < 1 ? fit : undefined}
  data-nav-zone
  data-tauri-drag-region={drag}
>
  <div class="cx-logo" data-tauri-drag-region={drag}>Hoard</div>
  <nav class="cx-tabs" data-nav-tabs data-nav-region data-tauri-drag-region={drag}>
    <Glyph btn="lb" />
    {#each SECTIONS as s (s.route)}
      <button
        type="button"
        class="cx-tab"
        data-nav-entry
        data-tour="cx-tab-{s.route.slice(1)}"
        aria-current={router.location.startsWith(s.route) ? "page" : undefined}
        aria-label={$_(s.key)}
        data-tip={$_(s.key)}
        onclick={() => push(s.route)}><s.icon size="1.3em" {...s.props} /></button
      >
    {/each}
    <Glyph btn="rb" />
  </nav>
  {#if router.location.startsWith("/collection")}<ListControls />{/if}
  <div class="cx-topr" data-nav-region data-tauri-drag-region={drag}>
    {#if offline}
      <span class="cx-ico warn" data-tip={$_("overlay.status_cloud_offline")} role="img" aria-label={$_("overlay.status_cloud_offline")}
        ><CloudOff size="1.1em" /></span
      >
    {:else if uploading > 0}
      <span class="cx-cloud" data-tip={$_("console.uploading_n", { values: { count: uploading } })} data-tauri-drag-region={drag}
        ><CloudUpload size="1.1em" />{uploading}</span
      >
    {/if}
    {#if hasUpdate}
      <button
        type="button"
        class="cx-ico upd"
        aria-label={$_("updates.button_label")}
        data-tip={updateTitle}
        onclick={() => updatePromptOpen.set(true)}
      >
        <AnimIcon icon={AlertCircle} on={hasUpdate} kind="pop" size="1.1em" />
      </button>
    {/if}
    <button
      type="button"
      class="cx-ico star"
      aria-label={$_("github.star_label")}
      data-tip={$_("github.star_label")}
      onclick={openRepoPage}
    >
      <AnimIcon icon={MarioStar} on={false} kind="hop" size="1.1em" />
    </button>
    <button
      type="button"
      class="cx-ico"
      class:on={activityVisible}
      data-activity-toggle
      aria-label={$_("activity.toggle_label")}
      data-tip={$_("activity.toggle_label")}
      aria-pressed={activityVisible}
      onclick={toggleLiveActivity}
    >
      <AnimIcon icon={ScrollText} iconOff={Scroll} on={activityVisible} kind="unfurl" size="1.1em" />
    </button>
    <button
      type="button"
      class="cx-ico"
      class:on={$eyeOpen}
      aria-label={$_("eye.title")}
      data-tip={$_("eye.title")}
      aria-expanded={$eyeOpen}
      onclick={toggleEye}
    >
      <AnimIcon icon={Eye} iconOff={EyeOff} on={$eyeOpen} kind="pop" size="1.1em" />
    </button>
    <!-- The language, his pick D (21-12-2026): the same choice as the first
         row of Settings › General, from any screen. -->
    <button
      type="button"
      class="cx-ico lang"
      class:on={$langOpen}
      aria-label={$_("settings.language_label")}
      data-tip={$_("tip.language_bar")}
      aria-expanded={$langOpen}
      onclick={toggleLang}
    >
      <AnimIcon icon={Languages} on={$langOpen} kind="pop" size="1.05em" />{current($locale).toUpperCase()}
    </button>
    <button
      type="button"
      class="cx-ico"
      class:on={$notifOpen}
      aria-label={$_("notifications.title")}
      data-tip={$_("notifications.title")}
      aria-expanded={$notifOpen}
      onclick={toggleNotif}
    >
      <AnimIcon icon={Bell} on={$notifOpen} kind="ring" size="1.15em" />
      {#if $notifications.length > 0}<span class="n">{$notifications.length}</span>{/if}
    </button>
    <span class="cx-clock" data-tauri-drag-region={drag}>{clock}</span>
    {#if ownFrame}<WindowButtons />{/if}
  </div>
</header>
