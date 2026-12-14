<script lang="ts">
  /** One game in the grid: its cover, its state written on it, and a pin when
   *  it is pinned. Focus moving onto it is what selects it (`Collection`). */
  import { Pin } from "@lucide/svelte";
  import Cover from "../../lib/components/Cover.svelte";
  import StateMark from "./StateMark.svelte";
  import type { ConsoleGame, GameState } from "./model";

  let {
    game,
    name,
    status,
    selected,
    pinned,
    now,
    onpick,
  }: {
    game: ConsoleGame;
    name: string;
    status: GameState;
    selected: boolean;
    pinned: boolean;
    now: number;
    onpick: () => void;
  } = $props();
</script>

<div
  role="button"
  tabindex="0"
  class="cx-tile"
  class:sel={selected}
  data-tile
  data-nav-start={selected ? "" : undefined}
  data-slug={game.slug}
  aria-label={name}
  aria-pressed={selected}
  onclick={onpick}
  onkeydown={(e) => {
    if (e.key === " ") {
      e.preventDefault();
      onpick();
    }
  }}
>
  <Cover
    appId={(game.doubleOf ?? game).steamAppId}
    slug={(game.doubleOf ?? game).slug}
    {name}
    class="cx-cover"
  />
  {#if pinned}<span class="pin"><Pin size="0.85em" /></span>{/if}
  <StateMark {status} {now} tile />
</div>
