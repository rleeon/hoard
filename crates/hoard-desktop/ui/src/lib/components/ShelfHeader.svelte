<script lang="ts">
  /** Over the games of an open shelf: which one it is, and the way back. */
  import type { Snippet } from "svelte";
  import { ArrowLeft } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import type { Shelf } from "../api";
  import Button from "./Button.svelte";

  type Props = {
    shelf: Shelf;
    games: number;
    onBack: () => void;
    children?: Snippet;
  };

  let { shelf, games, onBack, children }: Props = $props();
</script>

<div
  data-nav-layer
  tabindex="-1"
  class="flex min-w-0 flex-wrap items-center gap-3 rounded-lg"
>
  <Button variant="secondary" onclick={onBack} data-nav-back>
    <ArrowLeft size={15} data-anim="pop" />
    {$_("shelf.back")}
  </Button>
  <h2 class="min-w-0 truncate text-base font-medium text-zinc-100">{shelf.name}</h2>
  <span class="text-xs tabular-nums text-zinc-500">
    {$_("shelf.games", { values: { count: games } })}
  </span>
  {@render children?.()}
</div>
