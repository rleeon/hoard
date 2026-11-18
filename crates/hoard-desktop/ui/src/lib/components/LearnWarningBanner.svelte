<script lang="ts">
  /**
   * A tracked folder that holds the whole game (`hoard_agent::learned`).
   *
   * Amber while nothing in it is known to be a save, because then nothing is
   * uploaded until the game is played. A folder that was backed up whole before
   * gets a quieter word instead: the next version is smaller than the last, on
   * purpose, and the older ones stay as they were. Both go once the game has
   * been played, and both can be put away.
   */
  import { FileCheck2, Hourglass } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { customNames } from "../stores/gameNames";
  import { prettifySlug } from "../utils/format";
  import { dismiss, isDismissed } from "../stores/dismissedWarnings.svelte";
  import Button from "./Button.svelte";
  import { glow } from "../actions/glow";
  import type { LearnWarning } from "../api";

  type Props = {
    warnings: LearnWarning[];
    /** How many are on screen, for the tray's count. */
    shown?: number;
  };

  let { warnings, shown = $bindable(0) }: Props = $props();

  const visible = $derived(warnings.filter((w) => !isDismissed("learn", w.save_id)));
  $effect(() => {
    shown = visible.length;
  });
</script>

{#each visible as w (w.save_id)}
  {@const game = $customNames[w.game_slug] ?? prettifySlug(w.game_slug)}
  <div
    use:glow
    class="glow tray-card mb-2 flex items-start gap-2.5 rounded-md border px-3.5 py-2.5 text-[13px] last:mb-0 hover:-translate-y-0.5 {w.waiting
      ? 'border-amber-500/25 bg-amber-500/[0.08] text-amber-200 hover:border-amber-500/55 hover:bg-amber-500/[0.15]'
      : 'border-white/[0.08] bg-layer-2 text-zinc-200 hover:border-white/[0.16]'}"
  >
    {#if w.waiting}
      <Hourglass size={15} class="mt-0.5 shrink-0 text-amber-400" data-anim="pop" />
    {:else}
      <FileCheck2 size={15} class="mt-0.5 shrink-0 text-emerald-400" data-anim="pop" />
    {/if}
    <div class="min-w-0 flex-1">
      <p class="font-medium">
        {$_(w.waiting ? "learnwarn.waiting_title" : "learnwarn.seeded_title", {
          values: { game },
        })}
      </p>
      <p class="mt-1 {w.waiting ? 'text-amber-200/80' : 'text-zinc-400'}">
        {$_(w.waiting ? "learnwarn.waiting_body" : "learnwarn.seeded_body")}
      </p>
      <p class="mt-2 break-all font-mono text-[11px] {w.waiting ? 'text-amber-200/50' : 'text-zinc-500'}">
        {w.tracked_path}
      </p>
      <div class="mt-1.5 flex flex-wrap items-center gap-2">
        <Button variant="ghost" onclick={() => dismiss("learn", w.save_id)}>
          {$_("folderkind.dismiss")}
        </Button>
      </div>
    </div>
  </div>
{/each}
