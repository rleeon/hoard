<script lang="ts">
  /**
   * First step: the language. Picking one applies it at once (`setLocale` keeps
   * it in the service's prefs) and the rest of the steps read in it; it is not
   * final, Settings changes it later, so Continue works with whatever is on.
   */
  import { push } from "svelte-spa-router";
  import { ArrowRight } from "@lucide/svelte";
  import { _, locale } from "svelte-i18n";
  import { setLocale, supportedLocales } from "../../lib/i18n";
  import { saveStep } from "../../lib/stores/onboarding";
  import SetupShell from "./SetupShell.svelte";

  let busy = $state(false);

  async function pick(code: string) {
    if (busy || code === $locale) return;
    busy = true;
    try {
      await setLocale(code, "onboarding");
    } finally {
      busy = false;
    }
  }

  async function next() {
    await saveStep("choose");
    push("/onboarding/choose");
  }
</script>

<SetupShell step="language" title={$_("onboarding.language_title")} lead={$_("onboarding.language_subtitle")}>
  <div class="cx-langs">
    {#each supportedLocales as l (l.code)}
      <button
        type="button"
        class="cx-choice"
        aria-pressed={$locale === l.code}
        data-nav-start={$locale === l.code ? "" : undefined}
        disabled={busy}
        onclick={() => pick(l.code)}>{l.label}</button
      >
    {/each}
  </div>
  <div class="cx-stepacts">
    <button type="button" class="cx-btn" onclick={next}>{$_("common.continue")}<ArrowRight size="1.05em" /></button>
  </div>
</SetupShell>
