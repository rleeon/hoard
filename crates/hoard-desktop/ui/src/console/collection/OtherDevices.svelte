<script lang="ts">
  /**
   * Where the account's other machines keep this save: one row whose name is a
   * button that drops the list of machines, also when there is only one (his
   * choice, 23-12-2026). Nothing is drawn until there is a machine to show.
   */
  import { ChevronDown, Copy, Gamepad2, Laptop, Monitor } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { navPopup } from "../../lib/actions/spatialNav";
  import * as api from "../../lib/api";
  import type { SavePlace, TrackedSave } from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { fmtRelativeTime } from "../../lib/utils/format";
  import { copyText } from "../../lib/utils/pathLink";
  import { portal } from "../portal";

  let { save }: { save: TrackedSave } = $props();

  let places = $state<SavePlace[]>([]);
  let picked = $state<string | null>(null);
  let button = $state<HTMLButtonElement>();
  let at = $state<{ left: number; top: number | null; bottom: number | null } | null>(null);

  const now = $derived(places.find((p) => p.device_id === picked) ?? places[0]);

  // The list reloads every few seconds as new objects; only another save is
  // worth asking again.
  const id = $derived(save.save_id);
  $effect(() => {
    const asked = id;
    places = [];
    api
      .savePlaces({ save_id: asked, game_slug: save.game_slug, label: save.label })
      .then((p) => {
        if (asked === id) places = p;
      })
      .catch(() => {});
  });

  function icon(p: SavePlace) {
    if (p.device_kind === "steamdeck" || /\b(deck|ally|legion go|claw)\b/i.test(p.device_name)) return Gamepad2;
    return /laptop|portátil|book/i.test(p.device_name) ? Laptop : Monitor;
  }
  function when(p: SavePlace): string {
    const ago = p.version_at ? $fmtRelativeTime(p.version_at) : "";
    // It goes on after the number, and "Yesterday" is written to open a line.
    const lower = ago.charAt(0).toLocaleLowerCase() + ago.slice(1);
    return [p.version_num == null ? "" : `v${p.version_num}`, lower].filter(Boolean).join(" · ");
  }

  function open() {
    const r = button?.getBoundingClientRect();
    if (!r) return;
    // About forty pixels a machine: enough to tell which side has the room.
    const below = window.innerHeight - r.bottom > Math.min(places.length, 7) * 56 + 60;
    at = {
      left: r.left,
      top: below ? r.bottom : null,
      bottom: below ? null : window.innerHeight - r.top,
    };
  }
  const close = () => (at = null);

  function pick(p: SavePlace) {
    picked = p.device_id;
    close();
  }

  async function copy() {
    if (await copyText(now.path)) toastSuccess($_("console.path_copied"));
    else toastError($_("console.path_not_copied"));
  }

  /** The arrows start from the machine on show, also when a click opened the
   *  list. A turn later: `portal` is still to move it, and moving drops focus. */
  function take(node: HTMLElement) {
    setTimeout(() => node.querySelector<HTMLElement>("[aria-current]")?.focus({ preventScroll: true }), 0);
  }
</script>

{#if now}
  {@const Icon = icon(now)}
  <div class="cx-grp">{$_("console.other_devices")}</div>
  <div class="cx-row">
    <Icon size="1.3em" />
    <div>
      <div class="rt">
        <button
          type="button"
          class="cx-where"
          bind:this={button}
          aria-haspopup="menu"
          aria-expanded={at !== null}
          data-tip={$_("tip.other_devices")}
          onclick={open}>{now.device_name}<ChevronDown size="1em" /></button
        ><span class="cx-wherewhen">{when(now)}</span>
      </div>
      <div class="rd mono">{now.path}</div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        aria-label={$_("console.copy_path")}
        data-tip={$_("console.copy_path")}
        onclick={copy}><Copy size="1.05em" /></button
      >
    </div>
  </div>
{/if}

{#if at}
  <!-- Hidden: what stays behind in the page, empty, would still take a gap. -->
  <div hidden use:portal>
    <div class="cx cx-layer">
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div class="cx-whereback" aria-hidden="true" onclick={close}></div>
      <div
        class="cx-wherelist"
        class:up={at.top === null}
        role="menu"
        tabindex="-1"
        style:left="{at.left}px"
        style:top={at.top === null ? null : `${at.top}px`}
        style:bottom={at.bottom === null ? null : `${at.bottom}px`}
        use:navPopup={close}
        use:take
      >
        {#each places as p (p.device_id)}
          {@const Icon = icon(p)}
          <button type="button" role="menuitem" aria-current={p === now || undefined} onclick={() => pick(p)}
            ><Icon size="1.1em" />{p.device_name}<span>{when(p)}</span></button
          >
        {/each}
      </div>
    </div>
  </div>
{/if}
