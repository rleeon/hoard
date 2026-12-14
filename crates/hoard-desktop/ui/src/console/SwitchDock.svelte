<script lang="ts">
  /**
   * Sync and Automatic, floating over the console where the user drags them
   * (`floating.svelte.ts`), bottom right until then. They change what the
   * whole app does, so they stay in sight on every screen, without a strip of
   * the window of their own.
   *
   * One stop for the arrows, entered with A: an arrow passing over the covers
   * must never land on Sync and turn it off with the next press.
   */
  import { _ } from "svelte-i18n";
  import { GripVertical } from "@lucide/svelte";
  import SyncSwitches from "./SyncSwitches.svelte";
  import { Floating } from "./floating.svelte";

  const dock = new Floating("hoard-console-switches", { ax: "right", ay: "bottom", x: 16, y: 16 });

  // At home it shares the corner with the activity panel, which is stacked on
  // it rather than over it (`--cx-dock-room`, read by the stack in `App.svelte`).
  $effect(() => {
    const room = dock.atHome ? `${dock.h + 8}px` : "0px";
    document.documentElement.style.setProperty("--cx-dock-room", room);
    return () => document.documentElement.style.removeProperty("--cx-dock-room");
  });
</script>

<svelte:window onresize={dock.resized} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="cx-float cx-dock"
  class:held={!!dock.dragging}
  style={dock.style}
  bind:offsetWidth={dock.w}
  bind:offsetHeight={dock.h}
  role="group"
  aria-label={$_("console.tour_switches_title")}
  data-tip={$_("activity.panel_move_hint")}
  data-tip-mouse
  data-nav-layer
  data-nav-zone
  tabindex="-1"
  onpointerdown={dock.grab}
  ondblclick={(e) => {
    if (!(e.target as Element).closest("button")) dock.goHome();
  }}
>
  <GripVertical size="1.1em" class="grip" aria-hidden="true" />
  <SyncSwitches />
</div>
