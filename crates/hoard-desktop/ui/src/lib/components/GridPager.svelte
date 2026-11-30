<script lang="ts">
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { tick } from "svelte";
  import Cover from "./Cover.svelte";
  import { navFocus } from "../actions/spatialNav";

  type Peek = { appId?: number | null; slug?: string | null; name: string };

  let {
    page,
    pages,
    onPage,
    compact = false,
    size = 0,
    total = 0,
    peek,
    shape = "poster",
  }: {
    /** Zero-based. */
    page: number;
    pages: number;
    onPage: (page: number) => void;
    /** Among the small tiles (the cloud saves), so it doesn't make its row
     *  taller than theirs. */
    compact?: boolean;
    /** Games per page and in all, for the range each side leads to. */
    size?: number;
    total?: number;
    /** The games page `n` opens with, shown small on the side that goes there. */
    peek?: (n: number) => Peek[];
    /** Posters on the Panel, the Library's small squares. */
    shape?: "poster" | "square";
  } = $props();

  const first = $derived(page <= 0);
  const last = $derived(page >= pages - 1);

  // What is behind each side: null at the ends.
  function side(n: number) {
    if (n < 0 || n >= pages) return null;
    return {
      games: peek?.(n).slice(0, 3) ?? [],
      from: n * size + 1,
      to: Math.min((n + 1) * size, total),
    };
  }
  const before = $derived(side(page - 1));
  const after = $derived(side(page + 1));

  // For the arrows the pager is one stop, like a game: Enter goes in, onto the
  // side that leads somewhere (`data-nav-start`), and the side that leads
  // nowhere is disabled, so it is never a stop. Disabled under the focus, a
  // button drops it to the body: the side just pressed dies on reaching the
  // last page, and the focus moves to the other side first.
  async function go(dir: -1 | 1, button: HTMLButtonElement) {
    const n = page + dir;
    if (n < 0 || n >= pages) return;
    const arrows = button.hasAttribute("data-nav-focus");
    onPage(n);
    if (!arrows || (dir > 0 ? n < pages - 1 : n > 0)) return;
    await tick();
    const other = button.parentElement?.querySelector<HTMLButtonElement>(
      `[data-pager-dir="${-dir}"]`,
    );
    if (other && !other.disabled) navFocus(other);
  }

  const compactHalf =
    "flex flex-1 items-center justify-center text-zinc-400 transition-colors hover:bg-[var(--surface-2)] hover:text-zinc-100 disabled:cursor-default disabled:text-zinc-700 disabled:hover:bg-transparent";
</script>

{#snippet half(dir: -1 | 1, to: ReturnType<typeof side>)}
  {@const label = $_(dir < 0 ? "common.page_previous" : "common.page_next")}
  <button
    type="button"
    aria-label={label}
    title={label}
    disabled={to == null}
    data-pager-dir={dir}
    data-nav-start={to && (dir > 0 || !after) ? "" : undefined}
    onclick={(e) => go(dir, e.currentTarget)}
    class="group/half flex min-w-0 flex-col items-center justify-center px-2 transition-colors {shape ===
    'poster'
      ? 'gap-4'
      : 'gap-2.5'} {to
      ? 'flex-1 text-emerald-400 hover:bg-emerald-500/10 hover:text-emerald-300'
      : 'flex-[0.4] cursor-default text-zinc-700'}"
  >
    {#if to && to.games.length > 0}
      <!-- The cards fan out towards where they lead, a little more under the
           pointer. Only their transform moves. -->
      <div
        aria-hidden="true"
        class="pointer-events-none relative shrink-0 [--spread:1] group-hover/half:[--spread:1.6] {shape ===
        'poster'
          ? 'h-36 w-24 [--rot:6deg] [--step:16px]'
          : 'h-10 w-10 [--rot:0deg] [--step:15px]'}"
        style="--dir: {dir}"
      >
        {#each [...to.games].reverse() as game, r (game.slug ?? game.appId ?? r)}
          {@const i = to.games.length - 1 - r}
          <div
            class="absolute inset-0 origin-bottom transition-transform duration-300 ease-out"
            style="transform: translateX(calc({i} * var(--step) * var(--dir) * var(--spread))) rotate(calc({i} * var(--rot) * var(--dir) * var(--spread))) scale({1 -
              i * 0.07}); opacity: {1 - i * 0.2}"
          >
            <Cover
              appId={game.appId ?? null}
              slug={game.slug ?? null}
              name={game.name}
              class="h-full w-full rounded-lg shadow-[0_6px_16px_rgba(0,0,0,0.6)]"
              initialClass="text-sm"
            />
          </div>
        {/each}
      </div>
    {/if}
    {#if dir < 0}
      <ChevronLeft
        size={shape === "poster" ? 30 : 24}
        class="shrink-0 transition-transform duration-200 group-hover/half:-translate-x-1"
      />
    {:else}
      <ChevronRight
        size={shape === "poster" ? 30 : 24}
        class="shrink-0 transition-transform duration-200 group-hover/half:translate-x-1"
      />
    {/if}
    {#if to}
      <span class="flex flex-col items-center gap-0.5 text-center">
        <span class="text-xs font-medium">{label}</span>
        {#if size > 0 && total > 0}
          <span class="text-[11px] tabular-nums text-zinc-500">{to.from}–{to.to}</span>
        {/if}
      </span>
    {/if}
  </button>
{/snippet}

{#if compact}
  <div
    role="group"
    aria-label={$_("common.page_of", { values: { page: page + 1, total: pages } })}
    data-pager
    data-nav-frame
    data-nav-layer
    tabindex="-1"
    class="panel relative flex min-h-16 overflow-hidden"
  >
    <button
      type="button"
      aria-label={$_("common.page_previous")}
      title={$_("common.page_previous")}
      disabled={first}
      data-pager-dir="-1"
      data-nav-start={!first && last ? "" : undefined}
      onclick={(e) => go(-1, e.currentTarget)}
      class={compactHalf}
    >
      <ChevronLeft size={20} />
    </button>
    <span class="w-px self-stretch bg-[var(--edge)]"></span>
    <button
      type="button"
      aria-label={$_("common.page_next")}
      title={$_("common.page_next")}
      disabled={last}
      data-pager-dir="1"
      data-nav-start={last ? undefined : ""}
      onclick={(e) => go(1, e.currentTarget)}
      class={compactHalf}
    >
      <ChevronRight size={20} />
    </button>
    <span
      class="pointer-events-none absolute inset-x-0 bottom-1 text-center text-[10px] tabular-nums text-zinc-500"
    >
      {page + 1} / {pages}
    </span>
  </div>
{:else}
  <!-- Where it sits, a poster's place, a plain pair of arrows read as a poster
       that never loaded. The count leads, and each side shows the games it
       goes to. -->
  <div
    role="group"
    aria-label={$_("common.page_of", { values: { page: page + 1, total: pages } })}
    data-pager
    data-nav-frame
    data-nav-layer
    tabindex="-1"
    class="panel relative flex min-h-24 flex-col overflow-hidden"
  >
    <div
      class="flex shrink-0 flex-col items-center gap-3 border-b border-[var(--edge)] {shape ===
      'poster'
        ? 'py-6'
        : 'py-3.5'}"
    >
      <div class="flex items-baseline gap-1.5 tabular-nums">
        <span class="text-4xl font-semibold leading-none text-zinc-100">{page + 1}</span>
        <span class="text-xl leading-none text-zinc-500">/ {pages}</span>
      </div>
      {#if pages <= 12}
        <div class="flex w-24 gap-1" aria-hidden="true">
          {#each Array.from({ length: pages }, (_x, n) => n) as i (i)}
            <span
              class="h-1 flex-1 rounded-full transition-colors duration-300 {i === page
                ? 'bg-emerald-500'
                : 'bg-zinc-800'}"
            ></span>
          {/each}
        </div>
      {:else}
        <div class="h-1 w-24 overflow-hidden rounded-full bg-zinc-800" aria-hidden="true">
          <div
            class="h-full w-full origin-left rounded-full bg-emerald-500 transition-transform duration-300"
            style="transform: scaleX({(page + 1) / pages})"
          ></div>
        </div>
      {/if}
    </div>
    <div class="flex flex-1">
      {@render half(-1, before)}
      <span class="w-px self-stretch bg-[var(--edge)]"></span>
      {@render half(1, after)}
    </div>
  </div>
{/if}
