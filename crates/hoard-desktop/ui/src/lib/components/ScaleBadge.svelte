<script lang="ts">
  /**
   * The interface scale, flashed at the bottom centre whenever it moves: the
   * slider, the typed field, Ctrl + wheel, Ctrl +/-/0. Only the number and a
   * magnifier, so there is nothing to translate. It lives inside the zoomed
   * page, so it grows and shrinks along with everything else, which is the
   * point. Not bottom-right any more: there it sat on the dock's storage
   * figure and hid it (14-12-2026).
   */
  import { ZoomIn, ZoomOut } from "@lucide/svelte";
  import { scaleChanged, uiScale } from "../stores/uiScale";

  const SHOW_MS = 1200;

  let shown = $state(false);

  $effect(() => {
    if ($scaleChanged === 0) return;
    shown = true;
    const t = setTimeout(() => (shown = false), SHOW_MS);
    return () => clearTimeout(t);
  });
</script>

<div data-nav-hint-avoid class="zoombadge" class:is-shown={shown} aria-hidden="true">
  {#if $uiScale < 1}<ZoomOut size="1.15em" />{:else}<ZoomIn size="1.15em" />{/if}
  {Math.round($uiScale * 100)} %
</div>

<style>
  /* The durations are `!important` against the reduced-motion rule in
     `app.css`, which flattens every transition: on Windows that query is on for
     anyone with "animation effects" off, and the badge blinked out instead of
     fading. */
  /* Its own look rather than `console.css`'s: it can flash before the
     console's sheet is in (the first steps), so the unit and the inks are
     worked out here, the console's own values. */
  .zoombadge {
    --u: var(--wu, calc(min(100vh / 800, 100vw / 1180) * var(--ui-scale, 1)));
    position: fixed;
    left: 50%;
    bottom: calc(var(--u) * 26);
    z-index: 60;
    translate: -50% 0;
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 10);
    padding: calc(var(--u) * 9) calc(var(--u) * 18) calc(var(--u) * 9) calc(var(--u) * 14);
    border-radius: 999px;
    background: oklch(0.13 0.008 var(--tint-hue, 160) / 0.92);
    border: 1px solid oklch(0.96 0.004 var(--tint-hue, 160) / 0.1);
    box-shadow: 0 calc(var(--u) * 10) calc(var(--u) * 30) oklch(0 0 0 / 0.45);
    color: oklch(0.96 0.004 var(--tint-hue, 160));
    font-size: calc(var(--u) * 16);
    font-weight: 900;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translateY(6px) scale(0.97);
    transition-property: opacity, transform;
    transition-duration: 450ms !important;
    transition-timing-function: ease-out;
  }
  .zoombadge :global(svg) {
    color: oklch(0.76 0.008 var(--tint-hue, 160));
  }
  .zoombadge.is-shown {
    opacity: 1;
    transform: none;
    transition-duration: 120ms !important;
  }
</style>
