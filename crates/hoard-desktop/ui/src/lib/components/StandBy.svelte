<script lang="ts" module>
  let nextId = 0;
</script>

<script lang="ts">
  import { CORNER } from "./standbyShapes";
  import TestPattern from "./TestPattern.svelte";

  /**
   * The cover a dashboard card shows when a game has no art: a nod to
   * Fallout's "Please stand by" screen, drawn from the broadcast test pattern
   * it borrows from rather than traced: the lit phosphor screen, the grid, the
   * big ring and its corner targets, the X, the inner circle with its two
   * shaded wedges, the ladder below. The headdress at the top of the original
   * is left out on purpose. The text is part of the drawing, so it is not
   * translated, and the palette is the screen's own olive, not the accent.
   */

  // Each card carries its own copy, and a pattern id has to be unique in the page.
  const uid = `standby-${nextId++}`;

  const INK = "#262d1c";
</script>

<div class="standby relative h-full w-full overflow-hidden" aria-hidden="true">
  <svg class="absolute inset-0 h-full w-full" preserveAspectRatio="none">
    <defs>
      <pattern id="{uid}-grid" width="34" height="26" patternUnits="userSpaceOnUse">
        <path d="M34 0H0V26" fill="none" stroke={INK} stroke-width="1.2" />
      </pattern>
    </defs>
    <rect width="100%" height="100%" fill="url(#{uid}-grid)" opacity="0.32" />
  </svg>

  {#each ["-left-[3%] top-[3%]", "-right-[3%] top-[3%]", "-left-[3%] bottom-[3%]", "-right-[3%] bottom-[3%]"] as spot (spot)}
    <svg class="absolute aspect-square w-[30%] {spot}" viewBox="0 0 60 60" fill="none">
      {#each CORNER as s (s.d)}
        {#if s.width}
          <path d={s.d} stroke={INK} stroke-width={s.width} stroke-linecap="round" opacity={s.alpha} />
        {:else}
          <path d={s.d} fill={INK} opacity={s.alpha} />
        {/if}
      {/each}
    </svg>
  {/each}

  <TestPattern ink={INK} class="absolute inset-[4%] h-[92%] w-[92%]" />

  <div class="scanlines pointer-events-none absolute inset-0"></div>
</div>

<style>
  /* The lit screen: bright in the middle, falling off to near black at the
     edges, as on a CRT warming up. */
  .standby {
    background:
      radial-gradient(ellipse 70% 45% at 50% 30%, rgb(206 219 196 / 0.55), transparent 70%),
      radial-gradient(
        ellipse 85% 75% at 50% 48%,
        #b9c6a8 0%,
        #8f9c78 34%,
        #56613d 62%,
        #1e2412 88%,
        #0b0d06 100%
      );
  }
  .scanlines {
    background: repeating-linear-gradient(to bottom, rgb(0 0 0 / 0.06) 0 1px, transparent 1px 3px);
  }
</style>
