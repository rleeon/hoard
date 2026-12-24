<script lang="ts">
  /**
   * One tile for all the games of an emulator or a console ("SNES, 42 games"),
   * which opens onto them (`utils/shelves.ts`). Its cover is made of theirs.
   *
   * `poster` is the Panel's card, `square` the Library's. What else the page
   * knows about them goes in as children, under the count.
   */
  import type { Snippet } from "svelte";
  import { ChevronRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import type { Shelf } from "../api";
  import { coverAspectStyle } from "../stores/coverAspect.svelte";
  import { shelfKey } from "../utils/shelves";
  import CardResizeHandle from "./CardResizeHandle.svelte";
  import Cover from "./Cover.svelte";

  type Props = {
    shelf: Shelf;
    games: number;
    /** The games its cover is made of; the first four are used. */
    covers: { slug: string; appId?: number | null; name: string }[];
    shape: "poster" | "square";
    /** Cover height ÷ width, on the Panel. */
    aspect?: number;
    /** Some of its games are backed up here. */
    tracked?: boolean;
    navStart?: boolean;
    onOpen: () => void;
    children?: Snippet;
  };

  let {
    shelf,
    games,
    covers,
    shape,
    aspect = 1,
    tracked = false,
    navStart = false,
    onOpen,
    children,
  }: Props = $props();

  const four = $derived([0, 1, 2, 3].map((i) => covers[i] ?? null));
  const label = $derived($_("shelf.open", { values: { name: shelf.name } }));
</script>

{#snippet mosaic(gap: string, corner: string, letter: string)}
  <!-- Inert: each cover brings its own pencil, which belongs on the game's
       tile. -->
  <div class="grid h-full w-full grid-cols-2 grid-rows-2 {gap}" aria-hidden="true" inert>
    <!-- By position: a game with its save in two folders is in here twice. -->
    {#each four as game, i (i)}
      {#if game}
        <Cover
          appId={game.appId ?? null}
          slug={game.slug}
          name={game.name}
          class="h-full w-full {corner}"
          fallback="outline"
          initialClass={letter}
        />
      {:else}
        <div class="h-full w-full bg-white/[0.04] {corner}"></div>
      {/if}
    {/each}
  </div>
{/snippet}

<div
  data-card
  data-nav-key={shelfKey(shelf.id)}
  data-nav-frame
  data-nav-layer
  data-nav-start={navStart ? "" : undefined}
  tabindex="-1"
  class="panel group relative flex flex-col overflow-hidden transition-[background-color,border-color] duration-200 {tracked &&
  shape === 'square'
    ? 'border-emerald-500/25 hover:border-emerald-500/40'
    : 'hover:border-[var(--edge-strong)]'} {shape === 'poster'
    ? 'hover:shadow-[var(--edge-top),var(--shadow-raised)]'
    : 'hover:bg-[var(--surface-2)]'}"
>
  <!-- The button lies over the whole tile and not around it: what the page puts
       inside can have buttons of its own. -->
  <button
    type="button"
    data-nav-start
    data-nav-inset
    class="absolute inset-0 cursor-pointer rounded-[inherit]"
    aria-label={label}
    title={label}
    onclick={onOpen}
  ></button>
  {#if shape === "poster"}
    <div
      data-cover
      class="pointer-events-none relative w-full overflow-hidden"
      style={coverAspectStyle(aspect)}
    >
      <div class="absolute inset-0 p-3">
        {@render mosaic("gap-2", "rounded-lg", "text-2xl")}
      </div>
    </div>
    <div class="pointer-events-none relative flex flex-1 flex-col p-4">
      <div class="flex items-center gap-1">
        <h3
          class="min-w-0 flex-1 truncate text-[15px] font-medium text-zinc-50"
          title={shelf.name}
        >
          {shelf.name}
        </h3>
        <ChevronRight size={16} class="shrink-0 text-zinc-500" />
      </div>
      <p class="mt-1 text-xs tabular-nums text-zinc-400">
        {$_("shelf.games", { values: { count: games } })}
      </p>
      {@render children?.()}
    </div>
  {:else}
    <div class="pointer-events-none relative flex items-center gap-3 p-4 pb-3">
      <div class="h-12 w-12 shrink-0">
        {@render mosaic("gap-0.5", "rounded-[5px]", "text-[9px]")}
      </div>
      <div class="min-w-0 flex-1">
        <h3 class="truncate text-sm font-medium text-zinc-100" title={shelf.name}>
          {shelf.name}
        </h3>
        <p class="truncate text-xs tabular-nums text-zinc-500">
          {$_("shelf.games", { values: { count: games } })}
        </p>
      </div>
      <ChevronRight size={16} class="shrink-0 text-zinc-500" />
    </div>
    <div
      class="pointer-events-none relative flex flex-1 flex-col [&_button]:pointer-events-auto"
    >
      {@render children?.()}
    </div>
  {/if}
  <CardResizeHandle section={shape === "poster" ? "dashboard" : "detected"} />
</div>
