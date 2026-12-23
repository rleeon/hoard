<script lang="ts">
  /** The language, the first row of Settings › General (his pick B,
   *  21-12-2026): the eight in sight, one press each. The bar's language
   *  button opens the same choice (`../language.ts`), so changing one changes
   *  the other. The icon stays by the title: someone who cannot read the
   *  language on screen looks for the drawing. */
  import { _, locale } from "svelte-i18n";
  import { Languages } from "@lucide/svelte";
  import { LANGUAGES, current, nameHere, pickLanguage } from "../language";
</script>

<div class="cx-row cx-langrow" data-tip={$_("tip.language_row")} data-tip-mouse>
  <div class="rt"><Languages size="1.05em" aria-hidden="true" />{$_("settings.language_label")}</div>
  <div class="rd">{$_("console.language_desc")}</div>
  <div class="cx-langs" role="radiogroup" aria-label={$_("settings.language_label")}>
    {#each LANGUAGES as l (l.code)}
      {@const here = nameHere(l.code, $locale)}
      <button
        type="button"
        class="cx-chip"
        role="radio"
        lang={l.code}
        aria-checked={current($locale) === l.code}
        aria-label={here ? `${l.label} · ${here}` : l.label}
        onclick={() => pickLanguage(l.code, "Settings")}>{l.label}</button
      >
    {/each}
  </div>
</div>
