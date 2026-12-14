<script lang="ts">
  /**
   * The window buttons' glyphs, shared by the old title bar and the console's
   * top bar. Drawn here rather than taken from the icon set so they can be
   * thicker and round-capped: at 10 px a hairline stroke reads as a smudge.
   * `data-anim` is the hover move each one already had (close spins).
   */
  let { kind, size = 14 }: { kind: "minimize" | "maximize" | "restore" | "close"; size?: number } = $props();
</script>

{#if kind === "minimize"}
  <svg width={size * (13 / 14)} height={size * (13 / 14)} viewBox="0 0 13 13" fill="none" aria-hidden="true" data-anim="pop">
    <rect x="2.6" y="5.3" width="7.8" height="2.4" rx="1.2" fill="currentColor" />
  </svg>
{:else if kind === "restore"}
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" aria-hidden="true" data-anim="pop">
    <path
      d="M5 3.6h4.4c1.1 0 2 .9 2 2V9"
      stroke="currentColor"
      stroke-width="2.4"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      fill-rule="evenodd"
      clip-rule="evenodd"
      d="M2 7.2a2.4 2.4 0 012.4-2.4h3.8a2.4 2.4 0 012.4 2.4v2.4a2.4 2.4 0 01-2.4 2.4H4.4A2.4 2.4 0 012 9.6V7.2zm2.4-.4a.4.4 0 00-.4.4v2.4c0 .22.18.4.4.4h3.8a.4.4 0 00.4-.4V7.2a.4.4 0 00-.4-.4H4.4z"
      fill="currentColor"
    />
  </svg>
{:else if kind === "maximize"}
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" aria-hidden="true" data-anim="pop">
    <path
      fill-rule="evenodd"
      clip-rule="evenodd"
      d="M2 5.4A2.6 2.6 0 014.6 2.8h4.8A2.6 2.6 0 0112 5.4v3.2a2.6 2.6 0 01-2.6 2.6H4.6A2.6 2.6 0 012 8.6V5.4zm2.6-.5a.5.5 0 00-.5.5v3.2c0 .28.22.5.5.5h4.8a.5.5 0 00.5-.5V5.4a.5.5 0 00-.5-.5H4.6z"
      fill="currentColor"
    />
  </svg>
{:else}
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" aria-hidden="true" data-anim="spin">
    <rect x="2.4" y="5.7" width="9.2" height="2.6" rx="1.3" fill="currentColor" transform="rotate(45 7 7)" />
    <rect x="2.4" y="5.7" width="9.2" height="2.6" rx="1.3" fill="currentColor" transform="rotate(-45 7 7)" />
  </svg>
{/if}
