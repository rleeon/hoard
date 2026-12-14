<script lang="ts">
  /** Stands in for the games that live only in the cloud while the server
   *  does not answer: up to four of the covers it showed last time, in one
   *  tile, and what it is waiting for. Without it those games simply were not
   *  there, which reads as "they are gone". Not a game, so the focus walks
   *  past it and nothing opens on the right.
   *
   *  The art comes from the cover cache on disk (`stores/covers.ts`), which is
   *  why it shows with no network at all. A cell with no art stays an empty
   *  frame: a letter would pretend to be a game it may not be. */
  import { _ } from "svelte-i18n";
  import { CloudOff } from "@lucide/svelte";
  import { coverKey, coverSize, coverUrl } from "../../lib/stores/covers";

  let { covers }: { covers: { slug: string; appId: number | null }[] } = $props();

  // A cell is about 70 px wide; twice that covers a 2x screen.
  const SIZE = coverSize(160);
  let urls = $state<(string | null)[]>([null, null, null, null]);
  $effect(() => {
    const want = covers.slice(0, 4);
    let live = true;
    void Promise.all(
      want.map((c) => {
        const key = coverKey(c.appId, c.slug);
        return key ? coverUrl(key, SIZE).catch(() => null) : Promise.resolve(null);
      }),
    ).then((got) => {
      if (live) urls = [0, 1, 2, 3].map((i) => got[i] ?? null);
    });
    return () => (live = false);
  });
</script>

<div class="cx-tile cx-wait" role="status" data-tip={$_("console.waiting_server_hint")}>
  <div class="cx-wait-grid" aria-hidden="true">
    {#each urls as url, i (i)}
      <span class="cx-wait-cell">{#if url}<img src={url} alt="" draggable="false" />{/if}</span>
    {/each}
  </div>
  <!-- Its own label rather than a game's state pill: two lines fit, and it
       does not read as one more game. -->
  <span class="cx-wait-label"><CloudOff size="1.3em" />{$_("console.waiting_server")}</span>
</div>
