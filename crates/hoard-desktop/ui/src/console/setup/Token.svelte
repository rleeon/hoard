<script lang="ts">
  /** The access key the server's admin gave you, for the address of the step
   *  before. */
  import { onMount } from "svelte";
  import { push, router } from "svelte-spa-router";
  import { ArrowRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import Coded from "../../lib/components/Coded.svelte";
  import { signIn } from "../../lib/stores/auth";
  import { wizardPreview } from "../../lib/stores/debug";
  import { loadUrl, saveStep } from "../../lib/stores/onboarding";
  import { toastError } from "../../lib/stores/toasts";
  import SetupShell from "./SetupShell.svelte";

  // Carries the mark of where the steps were opened from (`Server.svelte`).
  const from = $derived(router.querystring ? `?${router.querystring}` : "");

  const TOKEN_RE = /^hoard_v1_[0-9a-f]{64}$/;

  let token = $state("");
  let url = $state("");
  let loading = $state(false);
  let problem = $state<string | null>(null);

  onMount(async () => {
    url = await loadUrl();
    // No address means this step was reached out of order.
    if (!url && !$wizardPreview) push(`/onboarding/server${from}`);
  });

  async function submit() {
    if ($wizardPreview) {
      push("/onboarding/done");
      return;
    }
    problem = null;
    const key = token.trim();
    if (!TOKEN_RE.test(key)) {
      problem = $_("token.invalid_key");
      return;
    }
    loading = true;
    try {
      await signIn(url, key);
      await saveStep("done");
      push("/onboarding/done");
    } catch (e) {
      problem = typeof e === "string" ? e : (e as Error).message;
      toastError(problem);
    } finally {
      loading = false;
    }
  }
</script>

<SetupShell step="token" title={$_("token.title")} onBack={() => push(`/onboarding/server${from}`)}>
  <p class="cx-steplead">{$_("token.subtitle")} <span class="mono">{url || $_("token.your_server")}</span>.</p>
  <form
    class="cx-stepform"
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <label class="cx-field">
      <span>{$_("token.access_key_label")}</span>
      <input
        class="cx-input"
        type="password"
        bind:value={token}
        placeholder="hoard_v1_…"
        autocomplete="off"
        spellcheck="false"
        autocapitalize="off"
        data-nav-start
      />
      <span class:bad={problem}><Coded text={problem ?? $_("token.access_key_hint")} /></span>
    </label>
    <div class="cx-stepacts">
      <button type="submit" class="cx-btn" disabled={loading || !token.trim()}
        >{$_("token.sign_in")}<ArrowRight size="1.05em" /></button
      >
    </div>
  </form>
</SetupShell>
