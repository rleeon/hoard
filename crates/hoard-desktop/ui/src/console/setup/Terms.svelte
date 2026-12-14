<script lang="ts">
  /**
   * Hoard One only: the terms, and then the sign-in, which opens the browser.
   * Nothing starts until they are accepted. A server of your own has no
   * account and no hosted terms, so that branch never comes here.
   */
  import { push } from "svelte-spa-router";
  import { ArrowRight, ExternalLink } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { openExternal, startCloudLogin } from "../../lib/stores/cloud";
  import { wizardPreview } from "../../lib/stores/debug";
  import { toastError } from "../../lib/stores/toasts";
  import SetupShell from "./SetupShell.svelte";

  const TERMS_URL = "https://hoard.services/legal/terms";
  const PRIVACY_URL = "https://hoard.services/legal/privacy";

  let accepted = $state(false);
  let loading = $state(false);

  async function signIn() {
    if (!accepted || loading || $wizardPreview) return;
    loading = true;
    try {
      await startCloudLogin();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      loading = false;
    }
  }
</script>

<SetupShell
  step="terms"
  title={$_("onboarding.terms_title")}
  lead={$_("onboarding.terms_intro")}
  onBack={() => push("/onboarding/choose")}
>
  <div class="cx-row">
    <div><div class="rt">{$_("onboarding.terms_link_terms")}</div></div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={() => openExternal(TERMS_URL)}
        ><ExternalLink size="1.05em" />{$_("console.open_link")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div><div class="rt">{$_("onboarding.terms_link_privacy")}</div></div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={() => openExternal(PRIVACY_URL)}
        ><ExternalLink size="1.05em" />{$_("console.open_link")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div><div class="rt">{$_("onboarding.terms_accept")}</div></div>
    <div class="rc">
      <button
        type="button"
        class="cx-sw"
        role="switch"
        aria-checked={accepted}
        aria-label={$_("onboarding.terms_accept")}
        data-nav-start
        onclick={() => (accepted = !accepted)}
      ></button>
    </div>
  </div>
  <div class="cx-stepacts">
    <button type="button" class="cx-btn" disabled={!accepted || loading} onclick={signIn}
      >{$_("onboarding.terms_continue")}<ArrowRight size="1.05em" /></button
    >
  </div>
</SetupShell>
