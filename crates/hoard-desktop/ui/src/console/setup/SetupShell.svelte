<script lang="ts">
  /**
   * The first steps, in the console's look: the whole window, read from the
   * sofa as well as from the desk and driven by a controller, the arrows or the
   * mouse. What the step asks on the left, the answer on the right, where you
   * are in the steps under the question, and at the bottom what the buttons do.
   * B goes back a step, like the Back button.
   *
   * The steps fork at `choose` and both ends meet at `done`: until a branch is
   * taken the shorter track (Hoard One) is shown, and the self-hosted one
   * grows to seven inside its own steps, so the dots never jump.
   */
  import { onMount, type Snippet } from "svelte";
  import { get } from "svelte/store";
  import { _ } from "svelte-i18n";
  import { ArrowLeft } from "@lucide/svelte";
  import "../console.css";
  import { navActions, navByKeys, navMarked, startWhenDrawn } from "../../lib/actions/spatialNav";
  import { navInput } from "../../lib/actions/gamepad";
  import { canUndo } from "../../lib/actions/navUndo";
  import { auth } from "../../lib/stores/auth";
  import type { OnboardingStep } from "../../lib/stores/onboarding";
  import Glyph from "../Glyph.svelte";
  import Keyboard from "../Keyboard.svelte";
  import WindowButtons from "../WindowButtons.svelte";

  let {
    step,
    title,
    lead,
    note,
    onBack,
    children,
  }: {
    /** Left out for a screen that is not one of the steps (`DeviceLimit`): no dots. */
    step?: OnboardingStep;
    title: string;
    lead?: string;
    /** The why, under the lead and quieter. */
    note?: string;
    onBack?: () => void;
    children: Snippet;
  } = $props();

  const CLOUD: OnboardingStep[] = ["language", "age", "steam", "choose", "terms", "done"];
  const SELF: OnboardingStep[] = ["language", "age", "steam", "choose", "server", "token", "done"];
  const order = $derived(
    step === "server" || step === "token" || (step === "done" && !!$auth.user && !$auth.user.is_cloud_server)
      ? SELF
      : CLOUD,
  );
  const at = $derived(step ? order.indexOf(step) : -1);

  // `main.ts` sets this before the app exists: the window draws its own frame,
  // so this bar is the title bar too.
  const ownFrame = document.documentElement.classList.contains("has-titlebar");
  const drag = ownFrame ? "" : undefined;

  const acts = $derived($navMarked ? navActions($navMarked) : null);
  // A on a field opens the on-screen keyboard only with a controller in hand.
  const padInHand = $derived($navInput.kind === "pad" || $navInput.kind === "steam");

  // The control that brought us here went with its step: with nothing marked, the
  // first arrow was spent on finding out where one was.
  onMount(() => {
    if (get(navByKeys)) startWhenDrawn();
  });

  let root = $state<HTMLElement>();
  $effect(() => {
    const el = root;
    if (!el || !onBack) return;
    const back = onBack;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const t = e.target as HTMLElement;
      // The first Escape in a text field only leaves the field.
      if (t.closest('[role="dialog"], [data-nav-popup], input, textarea')) return;
      e.preventDefault();
      back();
    };
    el.addEventListener("keydown", onKey);
    return () => el.removeEventListener("keydown", onKey);
  });
</script>

<div class="cx cx-setup" bind:this={root}>
  <div class="cx-app">
    <header class="cx-top" data-nav-zone data-nav-region data-tauri-drag-region={drag}>
      <div class="cx-logo" data-tauri-drag-region={drag}>Hoard</div>
      {#if ownFrame}<div class="cx-topr"><WindowButtons /></div>{/if}
    </header>

    <main class="cx-stepmain" data-nav-region aria-label={title}>
      <section class="ask">
        {#if onBack}
          <button type="button" class="cx-btn muted back" onclick={onBack}
            ><ArrowLeft size="1.05em" />{$_("common.back")}</button
          >
        {/if}
        <div class="kicker">{$_("welcome.title")}</div>
        <h1>{title}</h1>
        {#if lead}<p>{lead}</p>{/if}
        {#if note}<p class="note">{note}</p>{/if}
        {#if step}
          <div
            class="dots"
            role="img"
            aria-label={$_("wizard.step_aria", { values: { current: at + 1, total: order.length } })}
          >
            {#each order as s, i (s)}
              <i class:on={i === at} class:done={i < at}></i>
            {/each}
          </div>
        {/if}
      </section>
      <section class="answer">
        {@render children()}
      </section>
    </main>

    <footer class="cx-setfoot">
      {#if acts?.enter || (acts?.typing && padInHand)}
        <span class="cx-hint"
          ><Glyph btn="a" />
          {acts?.typing
            ? $_("console.hint_type")
            : acts?.enter === "enter"
              ? $_("console.hint_enter")
              : $_("console.hint_select")}</span
        >
      {/if}
      {#if $canUndo}
        <span class="cx-hint undo"><Glyph btn="y" /> {$_("console.hint_undo")}</span>
      {/if}
      {#if onBack || acts?.back === "close"}
        <span class="cx-hint"
          ><Glyph btn="b" /> {acts?.back === "close" ? $_("console.hint_close") : $_("console.hint_back")}</span
        >
      {/if}
    </footer>
  </div>
</div>
<Keyboard />
