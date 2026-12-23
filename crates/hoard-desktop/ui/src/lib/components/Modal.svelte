<script lang="ts">
  /**
   * The dialog of the shared panels (restore, edit path, sign in...), drawn as
   * the console's own (`console/Dialog.svelte`): the same card, scrim and
   * entrance, under `<body>` with a `.cx` root of its own so it can open from
   * anywhere, even outside the console.
   *
   * Pressing Escape closes the modal. Clicking the backdrop also closes,
   * unless `dismissible={false}` (used for irreversible mid-action states
   * like an in-flight restore that we don't want the user to cancel by
   * accident).
   */
  import type { Snippet } from "svelte";
  import { onMount } from "svelte";
  import { byKeys, navEnterDialog, navFocus } from "../actions/spatialNav";
  import { X } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { portal } from "../../console/portal";

  type Props = {
    open: boolean;
    title: string;
    description?: string;
    dismissible?: boolean;
    /** Keeps the header and the footer still and scrolls the body alone. For tall
     *  dialogs where the footer's ways out have to stay visible: by default the
     *  whole card scrolls and the footer ends up right at the bottom, off
     *  screen. */
    scrollBody?: boolean;
    onClose: () => void;
    children: Snippet;
    footer?: Snippet;
  };

  let {
    open,
    title,
    description,
    dismissible = true,
    scrollBody = false,
    onClose,
    children,
    footer,
  }: Props = $props();

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || !open || !dismissible) return;
    // A dropdown open inside the modal takes this Escape for itself. Listening
    // in the capture phase, we hear it first, and its own stopPropagation
    // came too late: the whole modal closed, and what was typed in it with it.
    if (
      e.target instanceof Element &&
      e.target.closest('[role="combobox"][aria-expanded="true"]')
    ) {
      return;
    }
    // Nor one meant for something over this dialog (the on-screen keyboard), or
    // for a field in it with an Escape of its own.
    const over = e.target instanceof Element ? e.target.closest('[role="dialog"], [data-own-escape]') : null;
    if (over && over !== card) return;
    e.stopPropagation();
    onClose();
  }

  onMount(() => {
    window.addEventListener("keydown", onKeydown, true);
    return () => window.removeEventListener("keydown", onKeydown, true);
  });

  function backdropClick() {
    if (dismissible) onClose();
  }

  // Opened from the keys, the arrows go into the dialog at once, on its way
  // out when it holds a dangerous button (`navEnterDialog`): left behind on the
  // control that opened it, the next Enter pressed that again. Closed, they go
  // back there, if it is still on the page.
  let card = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (!card) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    navEnterDialog(card);
    return () => {
      if (byKeys() && opener?.isConnected) navFocus(opener);
    };
  });
</script>

{#if open}
  <div use:portal>
    <div class="cx cx-layer">
      <div class="cx-scrim" aria-hidden="true" onclick={backdropClick}></div>
      <div
        bind:this={card}
        class="cx-dlg cx-modal"
        class:scroll={scrollBody}
        role="dialog"
        aria-modal="true"
        aria-labelledby="modal-title"
        tabindex="-1"
      >
        <header class="cx-mhead">
          <div>
            <h2 id="modal-title">{title}</h2>
            {#if description}<p class="cx-mdesc">{description}</p>{/if}
          </div>
          {#if dismissible}
            <button type="button" class="cx-ico" onclick={onClose} aria-label={$_("common.close")}
              ><X size="1.1em" /></button
            >
          {/if}
        </header>
        <div class="cx-mbody">{@render children()}</div>
        {#if footer}<footer class="cx-dlgacts">{@render footer()}</footer>{/if}
      </div>
    </div>
  </div>
{/if}
