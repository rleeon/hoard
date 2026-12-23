<script lang="ts">
  /**
   * A console dialog: a card over the darkened window, sized in `--u` like the
   * rest of the console. It carries its own `.cx` root because the portal puts
   * it under `<body>`, out of the console's size container, where `--u` would
   * have nothing to measure. The arrows stay inside it (`navPopup`) and B or
   * Escape closes it, unless `dismissible` is off while something runs.
   */
  import type { Snippet } from "svelte";
  import { navPopup } from "../lib/actions/spatialNav";
  import { portal } from "./portal";

  let {
    open,
    title,
    onClose,
    dismissible = true,
    wide = false,
    children,
    actions,
  }: {
    open: boolean;
    title: string;
    onClose: () => void;
    dismissible?: boolean;
    wide?: boolean;
    children?: Snippet;
    actions?: Snippet;
  } = $props();

  const close = () => {
    if (!dismissible) return "stay";
    onClose();
  };
</script>

{#if open}
  <div use:portal>
    <div class="cx cx-layer">
      <div class="cx-scrim" aria-hidden="true" onclick={close}></div>
      <div class="cx-dlg" class:wide role="dialog" aria-modal="true" aria-label={title} use:navPopup={close}>
        <h2>{title}</h2>
        {#if children}<div class="cx-dlgbody">{@render children()}</div>{/if}
        {#if actions}<div class="cx-dlgacts">{@render actions()}</div>{/if}
      </div>
    </div>
  </div>
{/if}
