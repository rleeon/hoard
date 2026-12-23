<script lang="ts">
  /**
   * What else a version can do, behind its "⋯": a short list that opens under
   * the button, or over it when there is no room below. It hangs from
   * `<body>`, since the page it belongs to scrolls and fades its edges and
   * would cut it. Escape, B or a click anywhere else closes it.
   */
  import { Ellipsis } from "@lucide/svelte";
  import type { Component } from "svelte";
  import { _ } from "svelte-i18n";
  import { navPopup } from "../../lib/actions/spatialNav";
  import { portal } from "../portal";

  type Item = {
    icon: Component<{ size?: string | number }>;
    text: string;
    tip?: string;
    danger?: boolean;
    run: () => void;
  };
  let { items }: { items: Item[] } = $props();

  let button = $state<HTMLButtonElement>();
  let at = $state<{ right: number; top: number | null; bottom: number | null } | null>(null);

  function open() {
    const r = button?.getBoundingClientRect();
    if (!r) return;
    // About forty pixels an item: enough to tell which side has the room.
    const below = window.innerHeight - r.bottom > items.length * 56 + 60;
    at = {
      right: window.innerWidth - r.right,
      top: below ? r.bottom : null,
      bottom: below ? null : window.innerHeight - r.top,
    };
  }
  const close = () => (at = null);

  function run(item: Item) {
    close();
    item.run();
  }

  /** The list takes the focus even when a click opened it: Escape is heard
   *  from wherever the focus is, and the page behind has its own answer. */
  function take(node: HTMLElement) {
    node.querySelector("button")?.focus({ preventScroll: true });
  }
</script>

<button
  type="button"
  class="cx-btn muted cx-mark"
  bind:this={button}
  aria-label={$_("console.version_more")}
  aria-haspopup="menu"
  aria-expanded={at !== null}
  data-tip={$_("console.version_more")}
  onclick={open}><Ellipsis size="1.05em" /></button
>

{#if at}
  <!-- Hidden: what stays behind in the row, empty, would still take a gap. -->
  <div hidden use:portal>
    <div class="cx cx-layer">
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div class="cx-menuback" aria-hidden="true" onclick={close} onwheel={close}></div>
      <div
        class="cx-menu"
        class:up={at.top === null}
        role="menu"
        tabindex="-1"
        style:right="{at.right}px"
        style:top={at.top === null ? null : `${at.top}px`}
        style:bottom={at.bottom === null ? null : `${at.bottom}px`}
        use:navPopup={close}
        use:take
      >
        {#each items as item (item.text)}
          {@const Icon = item.icon}
          <button
            type="button"
            role="menuitem"
            class:danger={item.danger}
            data-nav-danger={item.danger || undefined}
            data-tip={item.tip}
            onclick={() => run(item)}><Icon size="1.1em" />{item.text}</button
          >
        {/each}
      </div>
    </div>
  </div>
{/if}
