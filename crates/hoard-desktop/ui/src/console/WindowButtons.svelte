<script lang="ts">
  /**
   * Minimise, maximise and close, at the end of the console's top bar when the
   * window draws its own frame. The arrows and the pad reach them walking
   * along the bar, past the bell, and only so: coming into the bar from the
   * page never lands on one (`data-nav-forget`, and `data-nav-danger` on
   * close), because the arrows once landed on the old bar's close button and
   * the next press closed the window. They were mouse-only for that until
   * 27-12-2026, which left no way to close Hoard from the sofa.
   *
   * Round and drawn with the same pen as the bar's other icons, at the
   * console's scale; each makes the move of what it does (minimise drops,
   * maximise grows, close turns).
   */
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { _ } from "svelte-i18n";
  import { Copy, Minus, Square, X } from "@lucide/svelte";

  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    let dispose: (() => void) | null = null;
    void win.isMaximized().then((v) => (maximized = v));
    void win
      .onResized(() => void win.isMaximized().then((v) => (maximized = v)))
      .then((un) => (dispose = un));
    return () => dispose?.();
  });
</script>

<div class="cx-winbar" data-nav-forget>
  <button type="button" class="cx-win" aria-label={$_("titlebar.minimize")} data-tip={$_("titlebar.minimize")} onclick={() => win.minimize()}>
    <Minus size="1.1em" data-anim="drop" />
  </button>
  <button
    type="button"
    class="cx-win"
    aria-label={maximized ? $_("titlebar.restore") : $_("titlebar.maximize")}
    data-tip={maximized ? $_("titlebar.restore") : $_("titlebar.maximize")}
    onclick={() => win.toggleMaximize()}
  >
    {#if maximized}
      <Copy size="0.95em" data-anim="pop" />
    {:else}
      <Square size="0.9em" data-anim="pop" />
    {/if}
  </button>
  <button type="button" class="cx-win close" data-nav-danger aria-label={$_("titlebar.close")} data-tip={$_("titlebar.close")} onclick={() => win.close()}>
    <X size="1.1em" data-anim="spin" />
  </button>
</div>
