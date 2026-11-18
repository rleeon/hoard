<script lang="ts">
  /**
   * Dev-only console for the states that are otherwise a pain to reach: a quota
   * about to burst, an account at its device limit, a plan that changed. It
   * paints over the account snapshot the UI reads (`stores/debug.ts`), it does
   * not talk to the server, so nothing here changes the account or the saves.
   *
   * Ctrl+Shift+D toggles it. `import.meta.env.DEV` keeps it out of the build the
   * users get.
   */
  import { X, Bug } from "@lucide/svelte";
  import { push, router } from "svelte-spa-router";

  import { cloud } from "../stores/cloud";
  import {
    applySurfaces,
    SURFACE_DEFAULTS,
    surfaceTune,
    type SurfaceTune,
    clearOverrides,
    cloudOverrides,
    debugDeviceLimit,
    debugPanelOpen,
    debugTourRequest,
    setOverrides,
    wizardPreview,
  } from "../stores/debug";
  import { routeForStep, type OnboardingStep } from "../stores/onboarding";
  import {
    christmas,
    setDebugDay,
    setSpecialChoice,
    specialActive,
    specialChoice,
  } from "../stores/theme";
  import {
    SPIDER_DEFAULTS,
    garlandRoll,
    penguinTrick,
    skyShow,
    spiderTune,
    spiderWalkNow,
    type SpiderTune,
  } from "../stores/spider";
  import {
    PERF_SWITCHES,
    perfCounts,
    perfOff,
    setAllPerfOff,
    setPerfOff,
  } from "../stores/perf";

  const GB = 1024 ** 3;

  // Frames in the last second, the slowest of them and how many card refits ran.
  // The meter's own requestAnimationFrame loop costs a little, so it is opt-in.
  let meter = $state(false);
  let fps = $state(0);
  let worstMs = $state(0);
  let refits = $state(0);
  $effect(() => {
    if (!meter || !$debugPanelOpen) return;
    let raf = 0;
    let frames = 0;
    let worst = 0;
    let last = performance.now();
    let since = last;
    let seenRefits = perfCounts.refit ?? 0;
    const step = (t: number) => {
      frames++;
      worst = Math.max(worst, t - last);
      last = t;
      if (t - since >= 1000) {
        fps = Math.round((frames * 1000) / (t - since));
        worstMs = Math.round(worst);
        const r = perfCounts.refit ?? 0;
        refits = r - seenRefits;
        seenRefits = r;
        frames = 0;
        worst = 0;
        since = t;
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  /** The calendar as the special modes see it, to look at December in
   *  November. A clock that keeps running from where it is set: "31 Dec" is
   *  ten seconds before midnight. */
  const DAYS = [
    ["real", null],
    ["24 Oct", "10-24T12:00:00"],
    ["20 Dec", "12-20T12:00:00"],
    ["31 Dec", "12-31T23:59:50"],
    ["1 Jan", "01-01T12:00:00"],
    ["5 Jan 21h", "01-05T21:00:00"],
    ["6 Jan 15h", "01-06T15:00:00"],
  ] as const;
  let day = $state<string>("real");
  function pickDay(label: string, md: string | null) {
    day = label;
    const year = new Date().getFullYear() + (md?.startsWith("01") ? 1 : 0);
    setDebugDay(md ? new Date(`${year}-${md}`) : null);
  }
  // Cloud branch first, then the self-hosted one, in the order a user meets them.
  const WIZARD_STEPS: OnboardingStep[] = ["language", "choose", "terms", "server", "token", "done"];

  function previewStep(step: OnboardingStep) {
    wizardPreview.set(true);
    push(routeForStep(step));
  }

  function replayTour() {
    wizardPreview.set(false);
    debugTourRequest.update((n) => n + 1);
  }

  $effect(() => {
    if (!router.location.startsWith("/onboarding")) wizardPreview.set(false);
  });

  const SPIDER_SLIDERS: { key: keyof SpiderTune; label: string; min: number; max: number; step: number }[] = [
    { key: "size", label: "size (px)", min: 24, max: 80, step: 1 },
    { key: "speed", label: "speed (px/s)", min: 6, max: 90, step: 1 },
    { key: "restMin", label: "rest, shortest (s)", min: 0.5, max: 20, step: 0.5 },
    { key: "restMax", label: "rest, longest (s)", min: 0.5, max: 30, step: 0.5 },
    { key: "maxSteps", label: "crossings per walk, at most", min: 1, max: 8, step: 1 },
    { key: "webMax", label: "web radius, at most (px)", min: 60, max: 320, step: 2 },
    { key: "legSwing", label: "leg swing (deg)", min: 0, max: 35, step: 1 },
    { key: "beat", label: "leg tempo (ms per swing)", min: 60, max: 400, step: 10 },
    { key: "lean", label: "lean (deg)", min: 0, max: 20, step: 1 },
    { key: "lookReach", label: "eyes, how far they follow", min: 0, max: 2, step: 0.05 },
    { key: "idleMin", label: "idle gesture, soonest (s)", min: 0.5, max: 15, step: 0.5 },
    { key: "idleMax", label: "idle gesture, latest (s)", min: 0.5, max: 20, step: 0.5 },
  ];
  function setSpider(key: keyof SpiderTune, value: number) {
    spiderTune.update((t) => ({ ...t, [key]: value }));
  }

  const tune = $derived($surfaceTune ?? SURFACE_DEFAULTS);
  function setTune(key: keyof SurfaceTune, value: number) {
    applySurfaces({ ...tune, [key]: value });
  }
  const SURFACE_SLIDERS: { key: keyof SurfaceTune; label: string; min: number; max: number; step: number }[] = [
    { key: "floor", label: "floor (0 = pure black)", min: 0, max: 0.2, step: 0.005 },
    { key: "sidebar", label: "left rail (0 = pure black)", min: 0, max: 0.3, step: 0.005 },
    { key: "sidebarAlpha", label: "left rail opacity", min: 0, max: 1, step: 0.01 },
    { key: "panel", label: "panel", min: 0.05, max: 0.35, step: 0.005 },
    { key: "raised", label: "raised", min: 0.05, max: 0.4, step: 0.005 },
    { key: "pop", label: "floating", min: 0.05, max: 0.45, step: 0.005 },
    { key: "hue", label: "tint hue", min: 0, max: 360, step: 1 },
    { key: "chroma", label: "tint strength", min: 0, max: 0.05, step: 0.001 },
  ];

  const account = $derived($cloud.account);
  // The real limit, ignoring an override, so the percentage slider means the
  // same thing after you have already moved it.
  const limitGb = $derived(
    account && account.storage_limit_bytes > 0
      ? account.storage_limit_bytes / GB
      : 5,
  );

  let pct = $state(0);
  $effect(() => {
    if (!account || account.storage_limit_bytes <= 0) return;
    if ($cloudOverrides?.storage_used_bytes === undefined) {
      pct = Math.round(
        (account.storage_used_bytes / account.storage_limit_bytes) * 100,
      );
    }
  });

  /** A plan is not one field. The server resolves the whole set from it
   *  (`plans.rs`), so switching to Pro here has to move the device and storage
   *  ceilings with it or the panel shows a Pro account still capped at 3
   *  devices, which is a state that cannot happen. */
  function applyPlan(next: "free" | "pro") {
    const GB_ = 1024 ** 3;
    setOverrides(
      next === "pro"
        ? {
            plan: "pro",
            devices_limit: -1,
            storage_limit_bytes: 100 * GB_,
            max_save_size_bytes: 10 * GB_,
          }
        : {
            plan: "free",
            devices_limit: 3,
            storage_limit_bytes: 2 * GB_,
            max_save_size_bytes: 1 * GB_,
          },
    );
  }

  /** A Pro account on a pass whose year ends `daysFromEnd` days from now
   *  (negative: still running). The month of Pro after it comes with it, as
   *  the server would send it. */
  function applyPass(daysFromEnd: number) {
    const DAY = 24 * 60 * 60 * 1000;
    const end = Date.now() - daysFromEnd * DAY;
    applyPlan("pro");
    setOverrides({
      subscription_status: "active",
      subscription_interval: "once",
      renews_at: new Date(end).toISOString(),
      pro_until: new Date(end + 30 * DAY).toISOString(),
      cancel_at: null,
    });
  }

  function applyQuota(next: number) {
    pct = next;
    const limit = limitGb * GB;
    setOverrides({
      storage_used_bytes: Math.round((limit * next) / 100),
      storage_limit_bytes: limit,
      storage_status: next >= 100 ? "full" : next >= 80 ? "purging" : "ok",
    });
  }
</script>

{#if $debugPanelOpen}
  <div
    class="fixed bottom-4 right-4 z-[200] max-h-[80vh] w-80 overflow-y-auto rounded-lg border border-violet-500/40 bg-layer-3 p-3 font-mono text-xs text-zinc-300 shadow-2xl"
  >
    <header class="mb-3 flex items-center justify-between">
      <span class="flex items-center gap-1.5 font-semibold text-violet-300">
        <Bug size={13} /> debug
      </span>
      <button
        type="button"
        class="text-zinc-500 hover:text-zinc-200"
        onclick={() => debugPanelOpen.set(false)}
        aria-label="close"
      >
        <X size={14} />
      </button>
    </header>

    {#if !account}
      <p class="text-zinc-500">
        No cloud account in this session, so there is nothing to paint over.
      </p>
    {:else}
      <label class="mb-1 flex items-baseline justify-between" for="dbg-quota">
        <span>storage used</span>
        <span class="text-zinc-100">{pct}% of {limitGb.toFixed(0)} GB</span>
      </label>
      <input
        id="dbg-quota"
        type="range"
        min="0"
        max="110"
        bind:value={pct}
        oninput={() => applyQuota(pct)}
        class="mb-1 w-full accent-violet-500"
      />
      <div class="mb-3 flex gap-1">
        {#each [0, 50, 80, 95, 100] as p (p)}
          <button
            type="button"
            class="rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500 hover:text-zinc-100"
            onclick={() => applyQuota(p)}
          >
            {p}%
          </button>
        {/each}
      </div>

      <div class="mb-3">
        <span class="mb-1 block">plan</span>
        <div class="flex gap-1">
          {#each ["free", "pro"] as p (p)}
            <button
              type="button"
              class="flex-1 rounded border px-1.5 py-0.5 {account.plan === p
                ? 'border-violet-500 text-zinc-100'
                : 'border-zinc-700 hover:border-violet-500'}"
              onclick={() => applyPlan(p as "free" | "pro")}
            >
              {p}
            </button>
          {/each}
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">
          devices {account.devices_used} / {account.devices_limit < 0
            ? "∞"
            : account.devices_limit}
        </span>
        <div class="flex gap-1">
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() => setOverrides({ devices_used: 3, devices_limit: 3 })}
          >
            3 / 3
          </button>
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() => setOverrides({ devices_used: 6, devices_limit: 3 })}
          >
            6 / 3
          </button>
          <button
            type="button"
            class="flex-1 rounded border border-zinc-700 px-1.5 py-0.5 hover:border-violet-500"
            onclick={() =>
              debugDeviceLimit.set({ used: 4, limit: 3, plan: "free" })}
          >
            refused
          </button>
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">storage status</span>
        <div class="flex gap-1">
          {#each ["ok", "purging", "full", "grace"] as st (st)}
            <button
              type="button"
              class="flex-1 rounded border border-zinc-700 px-1 py-0.5 hover:border-violet-500"
              onclick={() =>
                setOverrides({
                  storage_status: st as "ok" | "purging" | "full" | "grace",
                })}
            >
              {st}
            </button>
          {/each}
        </div>
      </div>

      <div class="mb-3">
        <span class="mb-1 block">one-year pass (days from the end of its year)</span>
        <div class="grid grid-cols-4 gap-1">
          {#each [-60, -20, -1, 3, 24] as d (d)}
            <button
              type="button"
              class="rounded border border-zinc-700 px-1 py-0.5 hover:border-violet-500"
              onclick={() => applyPass(d)}
            >
              {d > 0 ? `+${d}` : d}
            </button>
          {/each}
        </div>
      </div>

      <button
        type="button"
        class="w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
        onclick={clearOverrides}
      >
        show reality again
      </button>
      {#if $cloudOverrides}
        <p class="mt-2 text-[10px] leading-tight text-amber-400/80">
          The account on screen is painted over. The service is unaffected.
        </p>
      {/if}
    {/if}
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">onboarding</span>
      <button
        type="button"
        class="mb-2 w-full rounded border border-zinc-700 px-2 py-1 hover:border-violet-400 hover:text-violet-200"
        onclick={replayTour}
      >
        replay the tour from the start
      </button>
      <span class="mb-1 block text-zinc-500">welcome, step by step</span>
      <div class="mb-2 grid grid-cols-3 gap-1">
        {#each WIZARD_STEPS as step (step)}
          {@const here = router.location === routeForStep(step)}
          <button
            type="button"
            class="rounded border px-1 py-1 {here
              ? 'border-violet-400 text-violet-200'
              : 'border-zinc-700 hover:border-violet-400 hover:text-violet-200'}"
            onclick={() => previewStep(step)}
          >
            {step}
          </button>
        {/each}
      </div>
      {#if $wizardPreview}
        <button
          type="button"
          class="mb-2 w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
          onclick={() => push("/account")}
        >
          back to the app
        </button>
        <p class="text-[10px] leading-tight text-amber-400/80">
          Preview: the wizard's buttons only move between steps. Picking a
          language is real.
        </p>
      {/if}
    </div>
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300"
        >special mode ({$specialActive ? "worn" : "off"})</span
      >
      <div class="grid grid-cols-3 gap-1">
        {#each ["auto", "on", "off"] as const as choice (choice)}
          <button
            type="button"
            class="rounded border px-1 py-1 {$specialChoice === choice
              ? 'border-violet-400 text-violet-200'
              : 'border-zinc-700 hover:border-violet-400 hover:text-violet-200'}"
            onclick={() => setSpecialChoice(choice)}
          >
            {choice === "auto" ? "by date" : choice}
          </button>
        {/each}
      </div>
      <div class="mt-1 grid grid-cols-4 gap-1">
        {#each DAYS as [label, md] (label)}
          <button
            type="button"
            class="rounded border px-1 py-1 {day === label
              ? 'border-violet-400 text-violet-200'
              : 'border-zinc-700 hover:border-violet-400 hover:text-violet-200'}"
            onclick={() => pickDay(label, md)}
          >
            {label}
          </button>
        {/each}
      </div>
    </div>
    {#if $christmas}
      <div class="mt-4 border-t border-white/[0.08] pt-3">
        <span class="mb-2 block font-semibold text-violet-300">penguin</span>
        <div class="grid grid-cols-3 gap-1">
          {#each ["walk", "slip", "sneeze", "shake", "flap", "horn", "wave"] as const as what (what)}
            <button
              type="button"
              class="rounded border border-zinc-700 px-1 py-1 hover:border-violet-400 hover:text-violet-200"
              onclick={() => penguinTrick.set({ what, at: performance.now() })}
            >
              {what}
            </button>
          {/each}
          <button
            type="button"
            class="rounded border border-zinc-700 px-1 py-1 hover:border-orange-400 hover:text-orange-200"
            onclick={() => garlandRoll.update((n) => n + 1)}
          >
            new lights
          </button>
          {#each ["fireworks", "star"] as const as what (what)}
            <button
              type="button"
              class="rounded border border-zinc-700 px-1 py-1 hover:border-orange-400 hover:text-orange-200"
              onclick={() => skyShow.set({ what, at: performance.now() })}
            >
              {what}
            </button>
          {/each}
        </div>
      </div>
    {/if}
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">spider</span>
      {#each SPIDER_SLIDERS as sl (sl.key)}
        <label class="mb-1 flex items-baseline justify-between" for="dbg-sp-{sl.key}">
          <span>{sl.label}</span>
          <span class="text-zinc-100">{$spiderTune[sl.key]}</span>
        </label>
        <input
          id="dbg-sp-{sl.key}"
          type="range"
          min={sl.min}
          max={sl.max}
          step={sl.step}
          value={$spiderTune[sl.key]}
          oninput={(e) => setSpider(sl.key, Number((e.currentTarget as HTMLInputElement).value))}
          class="mb-2 w-full accent-violet-500"
        />
      {/each}
      <div class="grid grid-cols-2 gap-1">
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-violet-400 hover:text-violet-200"
          onclick={() => spiderWalkNow.update((n) => n + 1)}
        >
          walk now
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
          onclick={() => spiderTune.set({ ...SPIDER_DEFAULTS })}
        >
          defaults
        </button>
        <button
          type="button"
          class="col-span-2 rounded border border-zinc-700 px-2 py-1 hover:border-orange-400 hover:text-orange-200"
          onclick={() => garlandRoll.update((n) => n + 1)}
        >
          new garland
        </button>
      </div>
    </div>
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">surfaces</span>
      {#each SURFACE_SLIDERS as sl (sl.key)}
        <label class="mb-1 flex items-baseline justify-between" for="dbg-s-{sl.key}">
          <span>{sl.label}</span>
          <span class="text-zinc-100">{tune[sl.key]}</span>
        </label>
        <input
          id="dbg-s-{sl.key}"
          type="range"
          min={sl.min}
          max={sl.max}
          step={sl.step}
          value={tune[sl.key]}
          oninput={(e) => setTune(sl.key, Number((e.currentTarget as HTMLInputElement).value))}
          class="mb-2 w-full accent-violet-500"
        />
      {/each}
      <button
        type="button"
        class="w-full rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
        onclick={() => applySurfaces(null)}
      >
        surfaces back to the stylesheet
      </button>
    </div>
    <div class="mt-4 border-t border-white/[0.08] pt-3">
      <span class="mb-2 block font-semibold text-violet-300">perf</span>
      {#each PERF_SWITCHES as sw (sw.key)}
        <label class="mb-1 flex items-center gap-2" for="dbg-p-{sw.key}">
          <input
            id="dbg-p-{sw.key}"
            type="checkbox"
            class="accent-violet-500"
            checked={$perfOff[sw.key] === true}
            onchange={(e) => setPerfOff(sw.key, (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>off: {sw.label}</span>
        </label>
      {/each}
      <div class="my-2 grid grid-cols-2 gap-1">
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-violet-500 hover:text-zinc-100"
          onclick={() => setAllPerfOff(true)}
        >
          all off
        </button>
        <button
          type="button"
          class="rounded border border-zinc-700 px-2 py-1 hover:border-emerald-500 hover:text-emerald-300"
          onclick={() => setAllPerfOff(false)}
        >
          all on
        </button>
      </div>
      <label class="mb-1 flex items-center gap-2" for="dbg-p-meter">
        <input id="dbg-p-meter" type="checkbox" class="accent-violet-500" bind:checked={meter} />
        <span>fps meter</span>
      </label>
      {#if meter}
        <p class="text-zinc-100">{fps} fps · worst {worstMs} ms · {refits} refits/s</p>
      {/if}
    </div>
  </div>
{/if}
