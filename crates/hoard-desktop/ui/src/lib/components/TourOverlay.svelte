<script lang="ts" module>
  type Step = {
    titleKey: string;
    bodyKey: string;
    /** Route pushed on entering the step; `null` keeps the current view. */
    route: string | null;
    /**
     * What the spotlight lands on. `content` highlights the whole content
     * viewport, the real screen the step just navigated to, so the section
     * change is what the user sees. `item` highlights a sidebar rail entry,
     * used by the concept / Pro steps that must not open their route. `block`
     * highlights one part of the page (`blockTarget`) and docks the card under it.
     */
    focus: "content" | "item" | "block";
    /** Rail selector, required when `focus === "item"`. */
    itemTarget?: string;
    blockTarget?: string;
    /** The step is left out when this is not on screen as the tour opens: the
     *  storage bar is hidden in the narrow rail. */
    requires?: string;
    pro?: boolean;
  };

  // Only the Collection's own screen is visited; the tabs are lit without
  // going there.
  const CONSOLE_STEPS: Step[] = [
    {
      titleKey: "console.tour_collection_title",
      bodyKey: "console.tour_collection_body",
      route: "/collection",
      focus: "block",
      blockTarget: '[data-tour="cx-grid"]',
    },
    {
      titleKey: "console.tour_page_title",
      bodyKey: "console.tour_page_body",
      route: "/collection",
      focus: "block",
      blockTarget: '[data-tour="cx-page"]',
    },
    {
      titleKey: "console.tour_head_title",
      bodyKey: "console.tour_head_body",
      route: "/collection",
      focus: "block",
      blockTarget: '[data-tour="cx-head"]',
    },
    {
      titleKey: "console.tour_switches_title",
      bodyKey: "console.tour_switches_body",
      route: null,
      focus: "block",
      blockTarget: '[data-tour="cx-switches"]',
    },
    {
      titleKey: "console.tour_stats_title",
      bodyKey: "console.tour_stats_body",
      route: null,
      focus: "block",
      blockTarget: '[data-tour="cx-tab-stats"]',
    },
    {
      titleKey: "console.tour_settings_title",
      bodyKey: "console.tour_settings_body",
      route: null,
      focus: "block",
      blockTarget: '[data-tour="cx-tab-preferences"]',
    },
    {
      titleKey: "console.tour_controls_title",
      bodyKey: "console.tour_controls_body",
      route: null,
      focus: "block",
      blockTarget: '[data-tour="cx-hints"]',
    },
  ];

  /** How many steps the tour has, for the debug panel's "step N". */
  export const TOUR_LENGTH = CONSOLE_STEPS.length;
</script>

<script lang="ts">
  /**
   * Guided app tour, shown once, right after the user finishes signing in for
   * the first time: coach marks over the real console. Each step lights up one
   * part of the screen (`focus: "block"`, the `data-tour="cx-*"` markers),
   * measured with `getBoundingClientRect`, and the card docks beside it. The
   * parent (`App.svelte`) owns navigation and the persisted "seen" flag.
   *
   * Controls: "Skip" (B), "Back", and "Continue" (A); the final step's
   * primary button reads "Get started" and closes the tour.
   */
  import { fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { onMount, onDestroy, tick, untrack } from "svelte";
  import { ArrowLeft } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import Glyph from "../../console/Glyph.svelte";
  import { uiScale } from "../stores/uiScale";
  import { debugTourStep } from "../stores/debug";

  type Props = {
    /** The step to open on, when B skipped it by mistake and it came back. */
    startAt?: number;
    onClose: () => void;
    /** Skipped with B or Escape, from the step `at`. */
    onSkip: (at: number) => void;
    /**
     * Navigate the app content to a route, or pass `null` to stay put (used by
     * the conceptual + Pro steps, opening the Pro routes would start the
     * one-week trial, so we only spotlight their rail item).
     */
    navigate: (route: string | null) => void;
  };
  let { startAt = 0, onClose, onSkip, navigate }: Props = $props();

  // Settled once, as the tour opens: a route change under it must not swap
  // the list halfway through.
  const steps = CONSOLE_STEPS.filter((s) => !s.requires || document.querySelector(s.requires));

  // In the console's unit, so the card and the room around it grow with the
  // window like everything else; at 1180 x 800 a unit is a pixel.
  const CARD_W = 420;
  const CARD_MIN_W = 340;
  const MARGIN = 16;
  const GAP = 18;
  // Breathing room baked around the highlighted element.
  const PAD = 6;

  // svelte-ignore state_referenced_locally
  let i = $state(startAt);
  const step = $derived(steps[i]);
  const isLast = $derived(i === steps.length - 1);
  const isFirst = $derived(i === 0);

  let cardEl = $state<HTMLDivElement | null>(null);
  let cardH = $state(240);
  let vw = $state(typeof window !== "undefined" ? window.innerWidth : 1280);
  let vh = $state(typeof window !== "undefined" ? window.innerHeight : 800);
  // `--vu` (`app.css`) worked out here, for the sizes the script places with.
  const u = $derived(Math.min(vh / 800, vw / 1180) * $uiScale);

  type Rect = { top: number; left: number; width: number; height: number };
  // The spotlight target (the whole content area on navigating steps, the rail
  // item on concept/Pro steps) and the card anchor (always the section's rail
  // item, so the card sits in its place beside the menu entry it describes).
  let spotRect = $state<Rect | null>(null);
  let anchorRect = $state<Rect | null>(null);

  // The spotlight glides only between steps. Any other change (the window
  // resized or zoomed, the rail folding into icons) has to land right on the
  // target at once instead of chasing it for half a second.
  let gliding = $state(false);
  let glideTimer: ReturnType<typeof setTimeout> | undefined;
  let contentObserver: ResizeObserver | undefined;

  function rectOf(selector: string | undefined, pad: number): Rect | null {
    if (!selector) return null;
    const el = document.querySelector(selector) as HTMLElement | null;
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return {
      top: r.top - pad,
      left: r.left - pad,
      width: r.width + pad * 2,
      height: r.height + pad * 2,
    };
  }

  function measure() {
    const spotSel =
      step.focus === "content"
        ? '[data-tour="content"]'
        : step.focus === "block"
          ? step.blockTarget
          : step.itemTarget;
    // Hug the content viewport edge-to-edge; give rail items a little room.
    spotRect = rectOf(spotSel, step.focus === "content" ? 0 : PAD * u);
    anchorRect = step.focus === "block" ? null : rectOf(step.itemTarget, PAD * u);
  }

  // A block can paint a moment after its route (the panel waits for the service
  // before its summary), so keep looking for a second before settling on the
  // centred fallback.
  let findTimer: ReturnType<typeof setTimeout> | undefined;
  function measureUntilFound(tries = 10) {
    clearTimeout(findTimer);
    measure();
    if (spotRect || tries === 0) return;
    findTimer = setTimeout(() => measureUntilFound(tries - 1), 100);
  }

  const spotStyle = $derived(
    spotRect
      ? `top:${spotRect.top}px;left:${spotRect.left}px;width:${spotRect.width}px;height:${spotRect.height}px;`
      : "",
  );

  // Beside the lit part and never over it: right, left, under, over, in that
  // order, the first side where the card fits, narrowing to `CARD_MIN_W` to
  // fit beside it (on the Deck the game page leaves 400 px to its left). Only
  // when no side fits does it settle where there is the most room.
  const cardStyle = $derived.by(() => {
    const ref = anchorRect ?? spotRect;
    const margin = MARGIN * u;
    const minW = CARD_MIN_W * u;
    const full = Math.min(CARD_W * u, vw - margin * 2);
    if (!ref) {
      const left = Math.max(margin, (vw - full) / 2);
      const top = Math.max(margin, (vh - cardH) / 2);
      return `left:${left}px;top:${top}px;width:${full}px;`;
    }
    const gap = GAP * u;
    const clampY = (y: number) => Math.min(Math.max(margin, y), vh - cardH - margin);
    const clampX = (x: number, w: number) => Math.min(Math.max(margin, x), vw - w - margin);
    const toRight = vw - margin - (ref.left + ref.width + gap);
    const toLeft = ref.left - gap - margin;
    const below = ref.top + ref.height + gap;
    const above = ref.top - gap - cardH;
    const sides = [
      { room: toRight - minW, w: Math.min(full, toRight), x: ref.left + ref.width + gap, y: clampY(ref.top) },
      { room: toLeft - minW, w: Math.min(full, toLeft), x: ref.left - gap - Math.min(full, toLeft), y: clampY(ref.top) },
      { room: vh - margin - (below + cardH), w: full, x: ref.left, y: below },
      { room: above - margin, w: full, x: ref.left + ref.width - full, y: above },
    ];
    const at = sides.find((o) => o.room >= 0) ?? sides.reduce((a, b) => (b.room > a.room ? b : a));
    const w = Math.max(at.w, Math.min(minW, full));
    return `left:${clampX(at.x, w)}px;top:${clampY(at.y)}px;width:${w}px;`;
  });

  // Keep the measured card height current so the clamp above stays accurate as
  // the body copy changes length between steps.
  $effect(() => {
    // `i` and `u` are read so this re-runs on every step and every resize.
    void i;
    void u;
    if (cardEl) cardH = cardEl.offsetHeight;
  });

  // Card entrance: a directional fly + scale. Also with the system's reduced
  // motion on, like the rest of the console (`app.css`, "Motion"): on Windows
  // that is a performance setting, and the tour came in as a bare fade.
  function cardIn(_node: Element) {
    const duration = 340;
    return {
      duration,
      css: (t: number) => {
        const e = cubicOut(t);
        const x = (1 - e) * -10;
        const y = (1 - e) * 8;
        const s = 0.97 + e * 0.03;
        return `opacity:${t};transform:translateX(${x}px) translateY(${y}px) scale(${s});`;
      },
    };
  }

  async function applyStep() {
    gliding = true;
    clearTimeout(glideTimer);
    glideTimer = setTimeout(() => (gliding = false), 700);
    navigate(step.route);
    // Let the route swap + any group expansion paint before we measure, then
    // settle focus on the primary action for keyboard users.
    await tick();
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        measureUntilFound();
        focusPrimary();
      }),
    );
  }

  function next() {
    if (isLast) {
      onClose();
      return;
    }
    i += 1;
    void applyStep();
  }

  function prev() {
    if (isFirst) return;
    i -= 1;
    void applyStep();
  }

  function focusables(): HTMLElement[] {
    if (!cardEl) return [];
    return Array.from(
      cardEl.querySelectorAll<HTMLElement>("button:not([disabled])"),
    );
  }

  function focusPrimary() {
    const f = focusables();
    f[f.length - 1]?.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onSkip(i);
      return;
    }
    if (e.key === "ArrowRight") {
      e.preventDefault();
      next();
      return;
    }
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      prev();
      return;
    }
    if (e.key === "Tab") {
      // Trap focus inside the card so tabbing never reaches the (inert) app.
      const f = focusables();
      if (f.length === 0) return;
      const first = f[0];
      const last = f[f.length - 1];
      const active = document.activeElement;
      if (!cardEl?.contains(active)) {
        e.preventDefault();
        first.focus();
      } else if (e.shiftKey && active === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && active === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }

  // The debug panel's "step N" (`debugTourStep`, an index into the whole
  // list): the tour lands on that step, or on the nearest one this machine
  // shows. Read once and cleared, so it also works with the tour already open.
  $effect(() => {
    const want = $debugTourStep;
    if (want === null) return;
    untrack(() => {
      debugTourStep.set(null);
      const k = steps.indexOf(CONSOLE_STEPS[want]);
      i = k >= 0 ? k : Math.min(want, steps.length - 1);
      void applyStep();
    });
  });

  function onResize() {
    vw = window.innerWidth;
    vh = window.innerHeight;
    measure();
  }

  onMount(() => {
    window.addEventListener("keydown", onKeydown);
    window.addEventListener("resize", onResize);
    // The window's resize event is not enough. Under 760 px (a narrow window, or
    // the app zoomed to 160-170 %) the rail folds into icons a frame *after* that
    // event, so the spotlight kept the old layout and cut through the rail or the
    // page. The content area changes size whenever the rail does.
    const content = document.querySelector('[data-tour="content"]');
    if (content) {
      contentObserver = new ResizeObserver(() => measure());
      contentObserver.observe(content);
    }
    void applyStep();
  });

  onDestroy(() => {
    window.removeEventListener("keydown", onKeydown);
    window.removeEventListener("resize", onResize);
    contentObserver?.disconnect();
    clearTimeout(glideTimer);
    clearTimeout(findTimer);
  });
</script>

<div
  class="fixed inset-0 z-[120]"
  role="dialog"
  aria-modal="true"
  aria-label={$_("tour.aria")}
>
  <!-- Click-blocker: keeps the app behind inert while the tour runs. The
       spotlight below is pointer-events:none, so this also swallows clicks on
       the highlighted rail item itself. -->
  <button
    type="button"
    class="absolute inset-0 cursor-default"
    tabindex="-1"
    aria-hidden="true"
    onclick={(e) => e.preventDefault()}
  ></button>

  {#if spotRect}
    <div
      class="tour-spotlight {!gliding ? 'no-motion' : ''}"
      style={spotStyle}
      in:fade={{ duration: 280 }}
      aria-hidden="true"
    ></div>
  {:else}
    <!-- Graceful fallback: dim everything and center the card, as dark as
         around the spotlight, so the dim does not change between steps. -->
    <div class="tour-dim absolute inset-0" aria-hidden="true"></div>
  {/if}

    <!-- The console's card: everything inside one solid box, the way forward
         the light button with the controller's A on it, as the pad's focus
         is drawn everywhere else. Over busy game art the old floating controls
         all but disappeared. -->
    <div bind:this={cardEl} class="tour-cx pointer-events-auto fixed z-10" style={cardStyle} aria-live="polite">
      {#key i}
        <div in:cardIn>
          <div class="head">
            <h2>{$_(step.titleKey)}</h2>
            <span class="n">{i + 1} / {steps.length}</span>
          </div>
          <p class="body">{$_(step.bodyKey)}</p>
        </div>
      {/key}
      <!-- The three buttons in one row left the card in six of the eight
           languages (German by 114 px): the way out goes beside the dots, and
           each pair fits the narrowest card there is. -->
      <div class="foot">
        <div class="dots" aria-hidden="true">
          {#each steps as _s, k (k)}<i class:on={k === i} class:done={k < i}></i>{/each}
        </div>
        <button type="button" class="skip" onclick={onClose}>{$_("tour.skip")}<Glyph btn="b" /></button>
      </div>
      <div class="acts">
        {#if !isFirst}
          <button type="button" class="back" onclick={prev}><ArrowLeft size="1.05em" />{$_("tour.back")}</button>
        {/if}
        <button type="button" class="go" onclick={next}>
          {isLast ? $_("tour.start") : $_("tour.next")}<Glyph btn="a" />
        </button>
      </div>
    </div>
</div>

<style>
  /* Outside `.cx`, so the console's own units and inks are set here;
     `--vu` is the console's `--u` measured from the window, and everything
     in the card is sized in it, so it grows with the window like the rest.
     No green: it is kept for Play and for a switch that is on. */
  .tour-cx {
    --u: var(--vu, 1px);
    --ink: oklch(0.96 0.004 160);
    --l3: oklch(0.25 0.012 160);
    padding: calc(var(--u) * 22) calc(var(--u) * 22) calc(var(--u) * 18);
    border-radius: calc(var(--u) * 24);
    background: oklch(0.155 0.008 160);
    border: 1px solid oklch(0.27 0.012 160);
    color: var(--ink);
  }
  .tour-cx .head {
    display: flex;
    align-items: baseline;
    gap: calc(var(--u) * 12);
  }
  .tour-cx h2 {
    flex: 1;
    margin: 0;
    font-size: calc(var(--u) * 21);
    font-weight: 900;
    letter-spacing: -0.01em;
  }
  .tour-cx .n {
    flex: none;
    padding: calc(var(--u) * 1) calc(var(--u) * 9);
    border-radius: 999px;
    background: var(--l3);
    font-size: calc(var(--u) * 12);
    color: oklch(0.76 0.008 160);
    font-variant-numeric: tabular-nums;
  }
  .tour-cx .body {
    margin: calc(var(--u) * 12) 0 0;
    font-size: calc(var(--u) * 15.5);
    line-height: 1.5;
    color: oklch(0.86 0.006 160);
  }
  .tour-cx .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(var(--u) * 10);
    margin-top: calc(var(--u) * 14);
  }
  .tour-cx .dots {
    display: flex;
    gap: calc(var(--u) * 6);
  }
  .tour-cx .dots i {
    width: calc(var(--u) * 8);
    height: calc(var(--u) * 8);
    border-radius: 999px;
    background: var(--l3);
    transition: width 0.25s;
  }
  .tour-cx .dots i.done {
    background: oklch(0.57 0.01 160);
  }
  .tour-cx .dots i.on {
    width: calc(var(--u) * 24);
    background: var(--ink);
  }
  .tour-cx .acts {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 10);
    margin-top: calc(var(--u) * 12);
  }
  .tour-cx button {
    display: inline-flex;
    align-items: center;
    gap: calc(var(--u) * 8);
    height: calc(var(--u) * 42);
    padding: 0 calc(var(--u) * 16);
    border-radius: 999px;
    font-size: calc(var(--u) * 15);
    font-weight: 900;
    transition:
      background-color 0.12s,
      transform 0.15s;
  }
  .tour-cx button:focus-visible {
    outline: calc(var(--u) * 2) solid var(--ink);
    outline-offset: calc(var(--u) * 2);
  }
  .tour-cx button:active {
    transform: scale(0.97);
  }
  .tour-cx .skip {
    height: calc(var(--u) * 36);
    padding: 0 calc(var(--u) * 8) 0 calc(var(--u) * 14);
    font-size: calc(var(--u) * 14);
  }
  .tour-cx .skip,
  .tour-cx .back {
    background: color-mix(in oklab, var(--ink) 9%, transparent);
    color: var(--ink);
  }
  .tour-cx .skip:hover,
  .tour-cx .back:hover {
    background: color-mix(in oklab, var(--ink) 15%, transparent);
  }
  .tour-cx .go {
    margin-left: auto;
    padding: 0 calc(var(--u) * 10) 0 calc(var(--u) * 20);
    background: var(--ink);
    color: oklch(0.16 0.01 160);
  }
  .tour-cx .go:focus-visible {
    outline-color: color-mix(in oklab, var(--ink) 55%, transparent);
  }
  .tour-cx .go:hover {
    background: oklch(1 0 0);
  }
  .tour-dim {
    background: rgb(0 0 0 / 0.62);
  }
  .tour-spotlight {
    position: fixed;
    border-radius: calc(var(--vu, 1px) * 18);
    pointer-events: none;
    box-shadow:
      0 0 0 9999px rgb(0 0 0 / 0.62),
      0 0 0 calc(var(--vu, 1px) * 2) oklch(0.96 0.004 160 / 0.6);
    transition:
      top 520ms cubic-bezier(0.22, 1, 0.36, 1),
      left 520ms cubic-bezier(0.22, 1, 0.36, 1),
      width 520ms cubic-bezier(0.22, 1, 0.36, 1),
      height 520ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .tour-spotlight.no-motion {
    transition: none;
  }
</style>
