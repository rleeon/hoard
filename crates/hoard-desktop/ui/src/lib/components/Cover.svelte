<script lang="ts">
  /**
   * Game cover thumbnail. Shows the downloaded art (served from the on-device
   * cache) when one exists, otherwise a tinted box with the game's initial.
   * The image is loaded lazily via the `covers` store so the same game is
   * fetched at most once per session, scaled to the frame it is drawn in.
   *
   * Users can override the cover with a custom local image. On hover a pencil
   * icon appears; clicking it opens a file picker. If a custom cover is set,
   * the pencil changes to a "restore" icon to revert to the downloaded art.
   * The pencil is offered for **every** game, including the ones no CDN has
   * art for, that is the only way a game like Minecraft Java ever gets a
   * cover, and it used to be the one case where the button never appeared.
   *
   * Two knobs for how the image meets its frame:
   *
   * - `fit="cover"` (default) fills the box, center-cropping the overflow.
   *   Right for the small square thumbnails in Library / Map, where the frame
   *   is tiny and letterboxing would leave a sliver of art.
   * - `fit="smart"` still fills the box when the image roughly matches its
   *   shape, but letterboxes (over a blurred blow-up of itself) when it
   *   clearly doesn't. That's the poster case: Rust now prefers Steam's 2:3
   *   `library_600x900`, yet games with no vertical art still fall back to the
   *   460×215 header, and cropping that to a poster throws ~70% of it away.
   *
   * Off screen the frame is an empty box (`actions/nearView.ts`): nothing is
   * fetched for it, and once it scrolls away its images are dropped.
   */
  import { _ } from "svelte-i18n";
  import { Pencil, RotateCcw } from "@lucide/svelte";
  import StandBy from "./StandBy.svelte";
  import { boxSize } from "../actions/boxSize";
  import { nearView } from "../actions/nearView";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import {
    FULL,
    coverBackdropUrl,
    coverFits,
    coverKey,
    coverSize,
    coverUrl,
    hasCustomCover,
    setCustomCover,
    removeCustomCover,
  } from "../stores/covers";

  let {
    appId = null,
    /** Game slug, the primary identity for cover art. Rust resolves it to
     *  real art through the catalog, our hosted index, or a store search. */
    slug = null,
    name = "",
    /** Tailwind size + radius classes for the outer box. */
    class: klass = "h-10 w-10 rounded-lg",
    /** Font-size class for the fallback initial. */
    initialClass = "text-sm",
    /** How the image meets the frame, see the note above. */
    fit = "cover",
    /** `overlay` dims the whole thumbnail on hover (fine at 40px); `corner`
     *  puts a small button in the bottom-right instead, so a big poster stays
     *  visible while you reach for the pencil. */
    editor = "overlay",
    /** What stands in for missing art. `initial` is the tinted box with the
     *  first letter; `outline` keeps the letter on black inside a thick accent
     *  border (Library); `standby` is the test card (the dashboard). The last
     *  two wait for the lookup on plain black, so a game whose art is on its
     *  way never flashes the stand-in first. */
    fallback = "initial",
    /** Keeps the editor up without the pointer on the cover: the Panel shows
     *  it on the game the arrows are inside. */
    showEditor = false,
    /** `data-nav-*` links for the editor button (see `spatialNav.ts`). */
    editorNav = {},
    /** The frame's side in CSS px, when `class` fixes it (`h-12 w-12` is 48).
     *  Then the frame is not measured; see `actions/boxSize.ts`. */
    px = null,
  }: {
    appId?: number | null;
    slug?: string | null;
    name?: string;
    class?: string;
    initialClass?: string;
    fit?: "cover" | "smart";
    editor?: "overlay" | "corner";
    fallback?: "initial" | "outline" | "standby";
    showEditor?: boolean;
    editorNav?: Record<string, string>;
    px?: number | null;
  } = $props();

  const initial = $derived((name.trim().charAt(0) || "?").toUpperCase());
  let url = $state<string | null>(null);
  let hovered = $state(false);
  let isCustom = $state(false);
  let resolvedKey = $state<string | null>(null);
  // Whether the lookup has answered. Until it does, `url === null` means
  // "still loading", not "no art": the outline only appears for the second,
  // so a cover that is about to arrive doesn't flash a letter first.
  let settled = $state(false);
  let near = $state(false);
  let washUrl = $state<string | null>(null);

  // Natural size of the loaded image + measured size of the frame. Both are
  // needed to tell "portrait art in a portrait frame" (fill it) from "landscape
  // capsule in a portrait frame" (letterbox it).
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
   *   2:3 art  in a 2:3 frame →   0%  fill
   *   2:3 art  in a square    →  33%  fill (a mild top/bottom crop)
   *   square   in a 2:3 frame →  50%  letterbox, custom square art, the case
   *                                   the square option exists for
   *   header   in either      → 114%+ letterbox, the 460×215 capsule
   */
  const letterbox = $derived.by(() => {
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
      washUrl = null;
      imgRatio = null;
      isCustom = false;
      settled = key == null;
      if (key != null) {
        hasCustomCover(key).then((custom) => {
          if (shownKey === key) isCustom = custom;
        });
      }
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

  // The wash behind a letterboxed poster, asked for only once the art turns
  // out not to fit its frame.
  $effect(() => {
    const key = coverKey(appId, slug);
    if (!letterbox || !near || key == null) return;
    let alive = true;
    coverBackdropUrl(key).then((u) => {
      if (alive) washUrl = u;
    });
    return () => {
      alive = false;
    };
  });

  async function reload(key: string) {
    const size = wanted ?? FULL;
    url = null;
    washUrl = null;
    imgRatio = null;
    url = await coverUrl(key, size);
    shownSize = size;
  }

  async function pickCover(e: MouseEvent) {
    e.stopPropagation();
    const key = resolvedKey;
    if (key == null) return;
    try {
      const file = await openDialog({
        multiple: false,
        filters: [
          {
            name: "Images",
            extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"],
          },
        ],
      });
      if (typeof file === "string" && file.length > 0) {
        await setCustomCover(key, file);
        await reload(key);
        isCustom = true;
      }
    } catch {
      // User cancelled or file read error, ignore silently.
    }
  }

  async function restoreOriginal(e: MouseEvent) {
    e.stopPropagation();
    const key = resolvedKey;
    if (key == null) return;
    await removeCustomCover(key);
    await reload(key);
    isCustom = false;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={`group relative shrink-0 overflow-hidden ${
    url
      ? "border border-white/[0.08] bg-zinc-800"
      : fallback === "outline" && settled
        ? "border-2 border-emerald-800 bg-black"
        : fallback === "initial"
          ? "border border-white/[0.08] bg-zinc-800"
          : "border border-white/[0.08] bg-black"
  } ${klass}`}
  use:boxSize={px == null ? measured : null}
  use:nearView={(v) => (near = v)}
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
>
  {#if url}
    {#if near}
      {#if letterbox}
        <!-- Fill the dead space with a blurred blow-up of the same art instead
             of a flat bar: the frame stays a solid block of colour and the real
             image sits on top, whole. Rust blurs it, see `coverBackdropUrl`. -->
        {#if washUrl}
          <img
            src={washUrl}
            alt=""
            aria-hidden="true"
            data-cover-wash
            class="absolute inset-0 h-full w-full object-cover"
            draggable="false"
          />
        {/if}
        <div class="absolute inset-0 bg-layer-2" aria-hidden="true"></div>
      {/if}
      <img
        src={url}
        alt={name}
        onload={onImgLoad}
        class={`relative h-full w-full ${letterbox ? "object-contain" : "object-cover"}`}
        draggable="false"
      />
    {/if}
  {:else if fallback === "standby"}
    {#if settled}
      <StandBy />
    {/if}
  {:else if fallback === "outline"}
    {#if settled}
      <div
        class={`flex h-full w-full items-center justify-center font-semibold text-emerald-100 ${initialClass}`}
      >
        {initial}
      </div>
    {/if}
  {:else}
    <div
      class={`flex h-full w-full items-center justify-center bg-emerald-700/40 font-semibold text-emerald-100 ${initialClass}`}
    >
      {initial}
    </div>
  {/if}

  {#if resolvedKey != null && (hovered || showEditor)}
    {@const isRestore = isCustom}
    {@const label = isRestore ? $_("covers.restore") : $_("covers.change")}
    <button
      {...editorNav}
      type="button"
      onclick={isRestore ? restoreOriginal : pickCover}
      title={label}
      aria-label={label}
      class={editor === "corner"
        ? "absolute bottom-2 right-2 z-10 flex h-7 w-7 items-center justify-center rounded-md border border-white/[0.14] bg-layer-2 text-zinc-100 transition-colors hover:border-white/[0.24] hover:bg-zinc-950/90"
        : "absolute inset-0 z-10 flex items-center justify-center bg-black/50 text-white transition-opacity"}
    >
      {#if isRestore}
        <RotateCcw class="h-3.5 w-3.5" />
      {:else}
        <Pencil class="h-3.5 w-3.5" />
      {/if}
    </button>
  {/if}
</div>
