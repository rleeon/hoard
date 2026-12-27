<script lang="ts">
  /**
   * Covers and backgrounds: "I'm 18 or over" with the adult-art switch hanging
   * from it (off and grey while the first is off), then the person's own
   * SteamGridDB key. The age is theirs to change here whatever they said in
   * the first steps.
   */
  import { _ } from "svelte-i18n";
  import { ExternalLink } from "@lucide/svelte";
  import { openExternal } from "../../lib/stores/cloud";
  import { prefs } from "../../lib/stores/prefs";
  import { toastError } from "../../lib/stores/toasts";
  import { setAdult, setAdultArt, setSteamGridDbKey, STEAMGRIDDB_KEY_PAGE } from "./artPrefs";
  import { errorText } from "./prefs";
  import Toggle from "./Toggle.svelte";

  const adult = $derived($prefs?.adult === true);
  const saved = $derived($prefs?.steamgriddb_key?.trim() ?? "");

  let key = $state("");
  let busy = $state(false);
  // What is saved, until the person types something else.
  $effect(() => {
    key = saved;
  });

  async function save(value: string) {
    if (busy) return;
    busy = true;
    try {
      await setSteamGridDbKey(value);
    } finally {
      busy = false;
    }
  }
</script>

<Toggle
  title={$_("art.adult_label")}
  desc={$_("art.adult_desc")}
  tip={$_("tip.art_adult")}
  checked={adult}
  onchange={setAdult}
/>
<div class="nest" class:off={!adult}>
  <Toggle
    title={$_("art.adult_art_label")}
    desc={adult ? $_("art.adult_art_desc") : $_("art.adult_art_minor")}
    tip={$_("tip.art_adult_art")}
    checked={adult && !!$prefs?.adult_art}
    disabled={!adult}
    onchange={setAdultArt}
  />
</div>
<div class="cx-row" data-tip={$_("tip.art_sgdb")}>
  <div>
    <div class="rt">{$_("art.sgdb_label")}</div>
    <div class="rd">{$_("art.sgdb_desc")}</div>
    <form
      class="key"
      onsubmit={(e) => {
        e.preventDefault();
        void save(key);
      }}
    >
      <input
        class="cx-input"
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder={$_("art.sgdb_placeholder")}
        aria-label={$_("art.sgdb_label")}
        bind:value={key}
      />
      <button type="submit" class="cx-btn" disabled={busy || key.trim() === saved}
        >{busy ? $_("art.sgdb_checking") : $_("common.save")}</button
      >
      {#if saved}
        <button type="button" class="cx-btn muted" disabled={busy} onclick={() => save("")}
          >{$_("art.sgdb_remove")}</button
        >
      {:else}
        <button
          type="button"
          class="cx-btn muted"
          onclick={() => openExternal(STEAMGRIDDB_KEY_PAGE).catch((e) => toastError(errorText(e)))}
          ><ExternalLink size="1.05em" />{$_("art.sgdb_get")}</button
        >
      {/if}
    </form>
  </div>
</div>

<style>
  .nest {
    position: relative;
    margin-left: calc(var(--u) * 44);
  }
  .nest::before {
    content: "";
    position: absolute;
    left: calc(var(--u) * -24);
    top: calc(var(--u) * -14);
    bottom: 50%;
    width: calc(var(--u) * 16);
    border-left: 2px solid var(--edge);
    border-bottom: 2px solid var(--edge);
    border-bottom-left-radius: calc(var(--u) * 10);
  }
  .nest.off :global(.rt),
  .nest.off :global(.rd) {
    opacity: 0.55;
  }
  .key {
    display: flex;
    gap: calc(var(--u) * 10);
    margin-top: calc(var(--u) * 12);
    max-width: calc(var(--u) * 760);
  }
  .key .cx-input {
    flex: 1;
    min-width: 0;
  }
  :global(html[data-zoomed]) .key {
    flex-wrap: wrap;
  }
  :global(html[data-zoomed]) .key .cx-input {
    flex-basis: calc(var(--u) * 200);
  }
</style>
