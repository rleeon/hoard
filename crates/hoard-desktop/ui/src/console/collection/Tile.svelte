<script lang="ts">
  /** One game in the grid: its cover, its state written on it, and a pin when
   *  it is pinned. Focus moving onto it is what selects it (`Collection`).
   *
   *  Tab stops at the chosen game alone and goes on to its page; the arrows go
   *  from one to another. Stopping at each, it opened every game on the way and
   *  only the last one's page could be reached.
   *
   *  The box that picks several (`PickedBar.svelte`) is the mouse's alone: it
   *  shows while the pointer is over the cover, never on the one the arrows or a
   *  controller lit, and stays on the picked ones.
   *
   *  A console (`consoles.ts`) is one too: its photo, its name and how many
   *  games are in it.
   *
   *  Out of sight it is an empty box of its size (`far`): still there for the
   *  arrows and a screen reader, with nothing in it to paint. A frame of a cover
   *  growing cost twice as much with 400 games as with 60, all of it in covers
   *  nobody was looking at. */
  import { Pin } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { nearView } from "../../lib/actions/nearView";
  import Cover from "../../lib/components/Cover.svelte";
  import StateMark from "./StateMark.svelte";
  import { consoleName } from "./consoles";
  import type { ConsoleGame, GameState } from "./model";

  let {
    game,
    name,
    status,
    selected,
    pinned,
    picked = false,
    now,
    onpick,
    onbox,
  }: {
    game: ConsoleGame;
    name: string;
    status: GameState;
    selected: boolean;
    pinned: boolean;
    picked?: boolean;
    now: number;
    onpick: () => void;
    /** Missing for a double of the test library. */
    onbox?: () => void;
  } = $props();

  let near = $state(false);
  const real = $derived(game.doubleOf ?? game);
</script>

<div
  role="button"
  tabindex={selected ? 0 : -1}
  class="cx-tile"
  class:cx-stack={!!game.console}
  class:sel={selected}
  class:picked
  class:far={!near}
  use:nearView={(v) => (near = v)}
  data-tile
  data-nav-stop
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
  {#if near}
    {#if game.console}
      <Cover slug={`console:${game.console.id}`} {name} class="cx-cover" fit="photo" />
      <span class="cx-ctag">{consoleName(game.console.id).short} · {game.console.games.length}</span>
    {:else}
      <!-- A console's box can be wide or square, and cropped it lost its title. So can
           what a phone game has instead of one, its icon. -->
      <Cover
        appId={real.steamAppId}
        slug={real.slug}
        {name}
        class="cx-cover"
        fit={/^(emu|android)-/.test(real.slug) ? "smart" : "cover"}
      />
    {/if}
    {#if pinned}<span class="pin"><Pin size="0.85em" /></span>{/if}
    <StateMark {status} {now} tile />
    {#if onbox}
      <button
        type="button"
        class="cx-tpick"
        class:on={picked}
        tabindex="-1"
        data-nav-skip
        role="checkbox"
        aria-checked={picked}
        aria-label={$_("many.pick", { values: { name } })}
        onclick={(e) => {
          e.stopPropagation();
          onbox();
        }}><span class="cx-check" aria-checked={picked} aria-hidden="true"></span></button
      >
    {/if}
  {/if}
</div>
