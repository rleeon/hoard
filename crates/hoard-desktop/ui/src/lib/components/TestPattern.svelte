<script lang="ts">
  /**
   * The middle of the test card (`standbyShapes.ts`), as SVG: the cover's card
   * (`StandBy.svelte`) draws it whole. `strength` scales every part's opacity
   * and `words` the numbers' and the lettering's on top of it.
   */
  import { MIDDLE, NUMBER_FONT, NUMBERS, WORDS } from "./standbyShapes";

  let {
    ink,
    strength = 1,
    words = 1,
    class: klass = "",
  }: { ink: string; strength?: number; words?: number; class?: string } = $props();

  const o = (v: number) => Math.min(1, v * strength);
</script>

<svg class={klass} viewBox="0 0 200 200" fill="none">
  {#each MIDDLE as s (s.d)}
    {#if s.width}
      <path d={s.d} stroke={ink} stroke-width={s.width} stroke-linecap="round" opacity={o(s.alpha)} />
    {:else}
      <path d={s.d} fill={ink} opacity={o(s.alpha)} />
    {/if}
  {/each}
  {#if words}
    {#each NUMBERS as at (`${at.x},${at.y}`)}
      <text
        x={at.x}
        y={at.y}
        fill={ink}
        font-size={NUMBER_FONT.size}
        font-weight={NUMBER_FONT.weight}
        text-anchor="middle"
        opacity={o(NUMBER_FONT.alpha) * words}>{at.n}</text
      >
    {/each}
    <text
      x={WORDS.x}
      y={WORDS.y}
      text-anchor="middle"
      textLength={WORDS.width}
      lengthAdjust="spacingAndGlyphs"
      fill={ink}
      font-size={WORDS.size}
      font-weight={WORDS.weight}
      class="font-sans"
      opacity={o(WORDS.alpha) * words}>{WORDS.text}</text
    >
  {/if}
</svg>
