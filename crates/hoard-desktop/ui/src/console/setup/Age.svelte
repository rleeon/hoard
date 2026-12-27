<script lang="ts">
  /**
   * Second step: 18 or over, and under it the switch for covers and
   * backgrounds marked adult, which only the first answer lets on. Nothing is
   * picked until the person picks: Continue waits for an answer. Both change
   * later in Settings › Covers and backgrounds.
   */
  import { onMount } from "svelte";
  import { push } from "svelte-spa-router";
  import { ArrowRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { saveStep } from "../../lib/stores/onboarding";
  import { hydratePrefs, prefs } from "../../lib/stores/prefs";
  import { setAdult, setAdultArt } from "../settings/artPrefs";
  import Toggle from "../settings/Toggle.svelte";
  import SetupShell from "./SetupShell.svelte";

  onMount(() => void hydratePrefs());

  const adult = $derived($prefs?.adult ?? null);

  async function next() {
    await saveStep("choose");
    push("/onboarding/choose");
  }
</script>

<SetupShell
  step="age"
  title={$_("onboarding.age_title")}
  lead={$_("onboarding.age_subtitle")}
  note={$_("onboarding.age_note")}
  onBack={() => push("/onboarding/language")}
>
  <div class="cx-langs">
    <button
      type="button"
      class="cx-choice"
      aria-pressed={adult === true}
      data-nav-start={adult !== false ? "" : undefined}
      onclick={() => void setAdult(true).catch(() => {})}>{$_("onboarding.age_adult")}</button
    >
    <button
      type="button"
      class="cx-choice"
      aria-pressed={adult === false}
      data-nav-start={adult === false ? "" : undefined}
      onclick={() => void setAdult(false).catch(() => {})}>{$_("onboarding.age_minor")}</button
    >
  </div>
  <div class="sw" class:off={adult !== true}>
    <Toggle
      title={$_("art.adult_art_label")}
      desc={adult === true ? $_("art.adult_art_desc") : $_("art.adult_art_minor")}
      checked={adult === true && !!$prefs?.adult_art}
      disabled={adult !== true}
      onchange={setAdultArt}
    />
  </div>
  <div class="cx-stepacts">
    <button type="button" class="cx-btn" disabled={adult === null} onclick={next}
      >{$_("common.continue")}<ArrowRight size="1.05em" /></button
    >
  </div>
</SetupShell>

<style>
  .sw {
    margin-top: calc(var(--u) * 18);
  }
  .sw.off :global(.rt),
  .sw.off :global(.rd) {
    opacity: 0.55;
  }
</style>
