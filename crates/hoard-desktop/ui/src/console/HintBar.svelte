<script lang="ts">
  /**
   * What the buttons do from where the arrows are, in a small panel floating
   * where the user drags it (`floating.svelte.ts`), bottom left until then.
   * Only while the keyboard or a controller is in use (`navByKeys`), and
   * during the tour, which points at it: with a mouse it says nothing. It
   * takes no strip of the window from the games, and the lists scroll out
   * from under it (`.cx-app .scroll::after`). It reads `navActions`, so a
   * dialog, a text field or a page with nowhere to go back to all say the
   * right thing.
   */
  import { _ } from "svelte-i18n";
  import { fade } from "svelte/transition";
  import { navActions, navByKeys, navMarked } from "../lib/actions/spatialNav";
  import { tourShown } from "../lib/stores/panels";
  import { navInput } from "../lib/actions/gamepad";
  import { canUndo } from "../lib/actions/navUndo";
  import { GripVertical } from "@lucide/svelte";
  import Glyph from "./Glyph.svelte";
  import { Floating } from "./floating.svelte";
  import { backToGame, hotkeyAccel, overGame } from "../lib/stores/hotkey";

  const acts = $derived($navMarked ? navActions($navMarked) : null);
  const onTile = $derived(!!$navMarked?.closest("[data-tile]"));
  // Where B goes from inside a page, named by the page (`data-back`).
  const backTo = $derived($navMarked?.closest<HTMLElement>("[data-back]")?.dataset.back ?? null);

  // A on a field opens the on-screen keyboard only with a controller in hand.
  const padInHand = $derived($navInput.kind === "pad" || $navInput.kind === "steam");
  const aText = $derived(
    acts?.typing && padInHand
      ? $_("console.hint_type")
      : acts?.enter === "enter"
      ? $_("console.hint_enter")
      : onTile
        ? $_("console.hint_view")
        : $_("console.hint_select"),
  );
  const bText = $derived(
    acts?.back === "close" ? $_("console.hint_close") : backTo ? $_(backTo) : $_("console.hint_back"),
  );
  const showB = $derived(acts?.back != null || backTo != null);

  const panel = new Floating("hoard-console-hints", { ax: "left", ay: "bottom", x: 16, y: 16 });
</script>

<svelte:window onresize={panel.resized} />

{#if $navByKeys || $tourShown}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  transition:fade={{ duration: 140 }}
  class="cx-float cx-hints"
  class:held={!!panel.dragging}
  style={panel.style}
  bind:offsetWidth={panel.w}
  bind:offsetHeight={panel.h}
  data-tour="cx-hints"
  data-keeps-keys
  data-tip={$_("activity.panel_move_hint")}
  data-tip-mouse
  onpointerdown={panel.grab}
  ondblclick={(e) => {
    if (!(e.target as Element).closest("button")) panel.goHome();
  }}
>
  <GripVertical size="1.1em" class="grip" aria-hidden="true" />
  <span class="cx-hint"><Glyph btn="lb" /><Glyph btn="rb" /> {$_("console.hint_sections")}</span>
  {#if $overGame}
    <button type="button" class="cx-pill" data-nav-skip onclick={backToGame}
      ><span class="cx-gl key">{$hotkeyAccel}</span> {$_("console.back_to_game")}</button
    >
  {/if}
  {#if $canUndo}
    <span class="cx-hint undo"><Glyph btn="y" /> {$_("console.hint_undo")}</span>
  {/if}
  {#if showB}
    <span class="cx-hint"><Glyph btn="b" /> {bText}</span>
  {/if}
  {#if !acts?.typing || padInHand}
    <span class="cx-hint"><Glyph btn="a" /> {aText}</span>
  {/if}
</div>
{/if}
