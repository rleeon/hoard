<script lang="ts">
  /** The language, above every group of Settings: the one setting someone
   *  who cannot read the rest has to find first. */
  import { _, locale } from "svelte-i18n";
  import { Languages } from "@lucide/svelte";
  import { supportedLocales, setLocale } from "../../lib/i18n";
  import { hydratePrefs } from "../../lib/stores/prefs";
  import { toastError } from "../../lib/stores/toasts";
  import Stepper from "./Stepper.svelte";
  import { errorText } from "./prefs";

  async function pick(code: string) {
    try {
      await setLocale(code, "Settings");
      await hydratePrefs();
    } catch (e) {
      toastError(errorText(e));
    }
  }
</script>

<div class="cx-setlang" role="group" aria-label={$_("settings.language_label")} data-tip={$_("settings.language_label")}>
  <Languages size="1.15em" aria-hidden="true" />
  <Stepper
    value={$locale ?? "en"}
    options={supportedLocales.map((l) => l.code)}
    label={(c) => supportedLocales.find((l) => l.code === c)?.label ?? c}
    onchange={pick}
  />
</div>
