<script lang="ts">
  /** The list under the bar's language button (his pick D, 21-12-2026): each
   *  language by its own name, with its name in the one on screen beside it.
   *  The same choice as the row on top of Settings › General. */
  import { _, locale } from "svelte-i18n";
  import { Check } from "@lucide/svelte";
  import { langOpen } from "../lib/stores/panels";
  import { LANGUAGES, current, nameHere, pickLanguage } from "./language";

  async function pick(code: string) {
    langOpen.set(false);
    await pickLanguage(code, "the bar");
  }
</script>

<div class="cx-langmenu" role="menu" aria-label={$_("settings.language_label")}>
  {#each LANGUAGES as l (l.code)}
    {@const here = nameHere(l.code, $locale)}
    {@const on = current($locale) === l.code}
    <button type="button" class="cx-setitem" class:on role="menuitemradio" aria-checked={on} data-nav-start={on ? "" : undefined} lang={l.code} onclick={() => pick(l.code)}>
      <b>{l.label}</b>
      {#if here}<small>{here}</small>{/if}
      {#if on}<Check size="1.05em" aria-hidden="true" />{/if}
    </button>
  {/each}
</div>
