<script lang="ts">
  /**
   * The chosen game's wide art behind the whole window: under the top bar, the
   * shelf, the page and the hints, the way a console's home screen does it.
   * Off the Collection it stays, darker, under Settings, Stats and the rest.
   * Made once in Rust (`make_stage`), so here it is a plain picture under one
   * flat layer: no filter, no blend. A game with no wide art anywhere gets its
   * cover in its place (`make_cover_stage`), and one with no art at all the
   * test card its cover shows (`standbyStage.ts`).
   *
   * A new game's picture fades out with the page and the next comes in once it
   * is out and decoded (`switch.ts`), never painted while it decodes. Never
   * the colour wash in between: half a second of blurred colour before every
   * picture was the flicker. The wash is left for when the test card cannot be
   * painted.
   * Keyed on the game alone, so a reload of the list does not blink the art
   * away and back; new numbers from the debug panel swap in place.
   */
  import { untrack } from "svelte";
  import { router } from "svelte-spa-router";
  import { artEdits, artPreview, artStagePreview, heroTunedUrl, heroUrl } from "../lib/stores/covers";
  import { DEBUG_TOOLS, stagePictureIsDefault, stageTune } from "../lib/stores/debug";
  import { tintOf } from "./collection/tint";
  import { stageGame } from "./stage";
  import StagePicture from "./StagePicture.svelte";
  import { stageShape } from "./stageShape";
  import { standbyStageUrl } from "./standbyStage";
  import { switchOutMs } from "./switch";

  let layers = $state<{ id: number; url: string }[]>([]);
  let noArt = $state(false);
  let tint = $state<string | null>(null);
  let run = 0;
  // The picture fading out for the next game, since when, and whose is on.
  let out = $state(false);
  let outAt = 0;
  let onKey: string | null = null;

  const key = $derived($stageGame?.key ?? null);
  // Bumped when the game on stage gets a background or cover of its own, or
  // loses it: the picture is asked for again, in place.
  const edited = $derived($artEdits?.key === key || $artEdits?.key === "*" ? $artEdits?.n : 0);
  // The debug panel's picture settings, when they are not the defaults: then
  // the picture is made live with them instead of read from disk.
  const tuned = $derived(
    DEBUG_TOOLS && !stagePictureIsDefault($stageTune) ? JSON.stringify($stageTune.picture) : null,
  );
  $effect(() => {
    const k = key;
    const t = tuned;
    void edited;
    const mine = ++run;
    if (!k) {
      noArt = true;
      tint = null;
      out = false;
      onKey = null;
      setTimeout(() => {
        if (mine === run) layers = [];
      }, 250);
      return;
    }
    const game = untrack(() => $stageGame);
    if (k !== onKey && !untrack(() => out)) {
      out = true;
      // With nothing on screen there is nothing to wait out.
      outAt = untrack(() => layers.length) > 0 ? performance.now() : -Infinity;
    }
    // Asked for once the choice rests: holding the stick down the grid passes
    // several games a second.
    const wait = setTimeout(() => void show(k, mine, game?.appId ?? null, game?.slug ?? "", t), t ? 250 : 80);
    return () => clearTimeout(wait);
  });

  async function show(k: string, mine: number, appId: number | null, slug: string, t: string | null) {
    const art = t ? await heroTunedUrl(k, appId, JSON.parse(t)) : await heroUrl(k, appId);
    const url = art ?? (await standbyStageUrl());
    if (mine !== run) return;
    if (!url) {
      tint = await tintOf(appId, slug);
      if (mine !== run) return;
      noArt = true;
      onKey = k;
      out = false;
      // Gone once faded, or the next picture would come in over a stale one.
      setTimeout(() => {
        if (mine === run) layers = [];
      }, 250);
    } else if (layers.at(-1)?.url !== url) {
      const img = new Image();
      img.src = url;
      await img.decode().catch(() => {});
      // Its shape too, so it is drawn the way it stays (`stageShape.ts`).
      await stageShape(url, img);
      if (mine !== run) return;
      // Not before the last one is out.
      const left = outAt + switchOutMs() - performance.now();
      if (out && left > 0) {
        await new Promise((r) => setTimeout(r, left));
        if (mine !== run) return;
      }
      layers = [{ id: mine, url }];
      onKey = k;
      noArt = false;
      out = false;
    } else {
      onKey = k;
      noArt = false;
      out = false;
    }
  }

  // A background the picture shop is trying on this game: over its own, at
  // once, with no fade, so each one picked is there as it is picked.
  // Steam's picture at once, then as it will be made once used (a
  // screenshot's black bands off, `artStagePreview`) as soon as that is ready.
  const tryOn = $derived(
    $artPreview?.background && $artPreview.key === key ? $artPreview.background : null,
  );
  let tryOnMade = $state<{ from: string; url: string } | null>(null);
  $effect(() => {
    const from = tryOn;
    if (!from) return;
    let alive = true;
    void artStagePreview(from).then(async (url) => {
      if (!url) return;
      await stageShape(url);
      if (alive) tryOnMade = { from, url };
    });
    return () => {
      alive = false;
    };
  });
  const tryOnShown = $derived(tryOn && tryOnMade?.from === tryOn ? tryOnMade.url : tryOn);

  const wash = $derived(
    tint ? `linear-gradient(100deg, rgb(${tint} / 0.14), rgb(${tint} / 0.42) 62%, rgb(${tint} / 0.3))` : "none",
  );
  const deep = $derived(!router.location.startsWith("/collection"));
</script>

<div class="cx-stage" class:deep aria-hidden="true">
  <div class="wash" class:on={noArt} style:background={wash}></div>
  <div class="art" class:gone={noArt} class:out>
    {#each layers as l (l.id)}
      <StagePicture url={l.url} />
    {/each}
  </div>
  {#if tryOnShown}
    <div class="art">
      <StagePicture url={tryOnShown} />
    </div>
  {/if}
</div>
