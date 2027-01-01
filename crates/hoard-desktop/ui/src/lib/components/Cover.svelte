<script lang="ts">
  /**
   * Game cover thumbnail. Shows the downloaded art (served from the on-device
   * cache) when one exists, otherwise the test card (`StandBy.svelte`): a
   * letter in a box reads as a placeholder somebody forgot, the card reads as
   * "no art for this one". It waits for the lookup on plain black, so a game
   * whose art is on its way never flashes the card first.
   * The image is loaded lazily via the `covers` store so the same game is
   * fetched at most once per session, scaled to the frame it is drawn in.
   *
   * A cover of your own, and a background, are set from the game's page
   * (Actions), for every game, including the ones no CDN has art for. There
   * was a pencil on the cover itself, on hover; it was taken off on 13-12-2026:
   * the cover is the game, not a button, and the pointer alone could reach it.
   *
   * Two knobs for how the image meets its frame:
   *
   * - `fit="cover"` (default) fills the box, center-cropping the overflow.
   *   Right for the small square thumbnails in Library / Map, where the frame
   *   is tiny and letterboxing would leave a sliver of art.
   * - `fit="smart"` crops too when the image roughly matches the box, and
   *   stretches to it an image that clearly doesn't: a phone game's icon, the
   *   wide box of a console's game. Chosen on 01-01-2027 over the whole image
   *   between blurred sides: a shelf of covers has no frames inside frames.
   * - `fit="photo"` shows all of it on white, for the photo of a thing (a
   *   console) taken on white.
   *
   * Off screen the frame is an empty box (`actions/nearView.ts`): nothing is
   * fetched for it, and once it scrolls away its image is dropped.
   */
  import { untrack } from "svelte";
  import StandBy from "./StandBy.svelte";
  import { boxSize } from "../actions/boxSize";
  import { nearView } from "../actions/nearView";
  import {
    FULL,
    artEdits,
    artPreview,
    coverFits,
    coverKey,
    coverSize,
    coverUrl,
  } from "../stores/covers";

  let {
    appId = null,
    /** Game slug, the primary identity for cover art. Rust resolves it to
     *  real art through the catalog, our hosted index, or a store search. */
    slug = null,
    name = "",
    /** Tailwind size + radius classes for the outer box. */
    class: klass = "h-10 w-10 rounded-lg",
    /** How the image meets the frame, see the note above. */
    fit = "cover",
    /** The frame's side in CSS px, when `class` fixes it (`h-12 w-12` is 48).
     *  Then the frame is not measured; see `actions/boxSize.ts`. */
    px = null,
  }: {
    appId?: number | null;
    slug?: string | null;
    name?: string;
    class?: string;
    fit?: "cover" | "smart" | "photo";
    px?: number | null;
  } = $props();

  let url = $state<string | null>(null);
  let resolvedKey = $state<string | null>(null);
  // Whether the lookup has answered. Until it does, `url === null` means
  // "still loading", not "no art": the test card only appears for the second,
  // so a cover that is about to arrive doesn't flash it first.
  let settled = $state(false);
  let near = $state(false);

  // Natural size of the loaded image + measured size of the frame. Both are
  // needed to tell "portrait art in a portrait frame" (crop it) from "icon in a
  // portrait frame" (stretch it).
  let imgRatio = $state<number | null>(null);
  let boxW = $state(0);
  let boxH = $state(0);
  const frameW = $derived(px ?? boxW);
  const frameH = $derived(px ?? boxH);
  const measured = (w: number, h: number) => {
    boxW = w;
    boxH = h;
  };

  /**
   * True when image and frame disagree enough that cropping would eat the art.
   * The 40% threshold is calibrated against the four shapes that actually turn
   * up, measured as |imgRatio − boxRatio| / boxRatio:
   *
   *   2:3 art  in a 2:3 frame →   0%  crop
   *   2:3 art  in a square    →  33%  crop (a mild top/bottom one)
   *   square   in a 2:3 frame →  50%  stretch, a phone game's icon
   *   header   in either      → 114%+ stretch, the 460×215 capsule
   */
  const stretch = $derived.by(() => {
    if (fit !== "smart" || imgRatio == null || frameW === 0 || frameH === 0)
      return false;
    const box = frameW / frameH;
    return Math.abs(imgRatio - box) / box > 0.4;
  });

  function onImgLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    imgRatio = img.naturalHeight > 0 ? img.naturalWidth / img.naturalHeight : null;
  }

  // The frame's longer side in device pixels, as a size step (`coverSize`).
  // Null until the box has been measured, so nothing is fetched at a guess.
  const wanted = $derived(
    frameW > 0 && frameH > 0
      ? coverSize(Math.max(frameW, frameH) * (window.devicePixelRatio || 1))
      : null,
  );

  // What `url` currently shows. Plain on purpose: they only decide whether a
  // frame that grew needs a sharper copy, never what gets drawn.
  let shownKey: string | null = null;
  let shownSize: number | null = null;

  $effect(() => {
    // The key is known synchronously, no await, no network. That's what lets
    // the pencil appear for a game with no art at all: the old code resolved a
    // Steam app id first and bailed when there wasn't one, so Minecraft Java
    // couldn't even be given a cover by hand.
    const key = coverKey(appId, slug);
    const size = wanted;
    resolvedKey = key;
    if (key !== shownKey) {
      shownKey = key;
      shownSize = null;
      url = null;
      imgRatio = null;
      settled = key == null;
    }
    // Growing past the art fetches a sharper copy; shrinking keeps what's there,
    // so dragging a card's corner doesn't reload its cover on every step.
    if (key == null || size == null || !near) return;
    if (shownSize != null && coverFits(shownSize, size)) return;
    let alive = true;
    coverUrl(key, size).then((u) => {
      if (alive && shownKey === key) {
        url = u;
        shownSize = size;
        settled = true;
      }
    });
    return () => {
      alive = false;
    };
  });

  // What the picture shop is trying on this game, over its own art.
  const tryOn = $derived(
    $artPreview?.cover && $artPreview.key === resolvedKey ? $artPreview.cover : null,
  );

  async function reload(key: string) {
    const size = wanted ?? FULL;
    url = null;
    imgRatio = null;
    url = await coverUrl(key, size);
    shownSize = size;
  }

  // This game's own cover set or taken away, here or from its page: every
  // frame showing it loads it again.
  let seenEdit = untrack(() => $artEdits?.n ?? 0);
  $effect(() => {
    const edit = $artEdits;
    const key = untrack(() => resolvedKey);
    if (edit == null || edit.n <= seenEdit) return;
    seenEdit = edit.n;
    if (key == null || (edit.key !== key && edit.key !== "*")) return;
    void reload(key);
  });
</script>

<div
  class={`group relative shrink-0 overflow-hidden border border-white/[0.08] ${
    url ? (fit === "photo" ? "bg-white" : "bg-zinc-800") : "bg-black"
  } ${klass}`}
  use:boxSize={px == null ? measured : null}
  use:nearView={(v) => (near = v)}
>
  {#if tryOn}
    <img src={tryOn} alt={name} class="relative h-full w-full object-cover" draggable="false" />
  {:else if url}
    {#if near}
      <img
        src={url}
        alt={name}
        onload={onImgLoad}
        class={`relative h-full w-full ${
          fit === "photo" ? "object-contain" : stretch ? "object-fill" : "object-cover"
        }`}
        draggable="false"
      />
    {/if}
  {:else if settled}
    <StandBy />
  {/if}
</div>
