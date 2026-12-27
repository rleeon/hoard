<script lang="ts">
  /**
   * A server of your own: its address, checked before going on. What the field
   * holds after the check is the address as it will be used, scheme included
   * (`lib/utils/serverUrl.ts`).
   */
  import { onMount } from "svelte";
  import { push, router } from "svelte-spa-router";
  import { ArrowRight, PlugZap } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import { wizardPreview } from "../../lib/stores/debug";
  import { loadUrl, saveStep, saveUrl } from "../../lib/stores/onboarding";
  import { toastError } from "../../lib/stores/toasts";
  import { normalizeServerUrl } from "../../lib/utils/serverUrl";
  import { openSettings } from "../settings/open";
  import SetupShell from "./SetupShell.svelte";

  let url = $state("");
  let loading = $state(false);
  let problem = $state<string | null>(null);
  let reached = $state<string | null>(null);

  onMount(async () => {
    url = await loadUrl();
  });

  // A new address undoes the green mark of the last one.
  $effect(() => {
    void url;
    reached = null;
  });

  async function check() {
    problem = null;
    reached = null;
    const normalized = normalizeServerUrl(url);
    if (!normalized) {
      problem = $_("server.invalid_url");
      return;
    }
    url = normalized;
    loading = true;
    try {
      const info = await api.healthCheck(normalized);
      reached = info.version;
      await saveUrl(normalized);
    } catch (e) {
      problem = typeof e === "string" ? e : (e as Error).message;
      toastError(problem);
    } finally {
      loading = false;
    }
  }

  // Settings › Account opens this step with `?from=account`, and the mark
  // travels to the key step and back. Back follows the mark, not the session:
  // someone signed in to Hoard One can also be here from `choose` (the debug
  // panel's preview walks that way), and goes back there.
  const from = $derived(router.querystring ? `?${router.querystring}` : "");
  const fromAccount = $derived(new URLSearchParams(router.querystring ?? "").get("from") === "account");

  async function next() {
    if (loading) return;
    if ($wizardPreview) {
      push(`/onboarding/token${from}`);
      return;
    }
    if (!reached) {
      await check();
      if (!reached) return;
    }
    await saveStep("token");
    push(`/onboarding/token${from}`);
  }

  function back() {
    if (fromAccount) openSettings("account");
    else push("/onboarding/choose");
  }
</script>

<SetupShell step="server" title={$_("server.title")} lead={$_("server.subtitle")} onBack={back}>
  <form
    class="cx-stepform"
    onsubmit={(e) => {
      e.preventDefault();
      void next();
    }}
  >
    <label class="cx-field">
      <span>{$_("server.address_label")}</span>
      <input
        class="cx-input"
        type="url"
        bind:value={url}
        placeholder="http://192.168.1.20:12421"
        autocomplete="url"
        spellcheck="false"
        autocapitalize="off"
        data-nav-start
        onkeydown={(e) => {
          // The engine sends no form whose button is off, and this one is until
          // the server answers: Enter did nothing at all.
          if (e.key !== "Enter" || e.isComposing || !url.trim()) return;
          e.preventDefault();
          void next();
        }}
      />
      <span class:bad={problem}>{problem ?? $_("server.address_hint")}</span>
    </label>
    <div class="cx-stepacts">
      {#if reached}
        <span class="cx-tag on">{$_("server.reached_server", { values: { version: reached } })}</span>
      {/if}
      <button type="button" class="cx-btn muted" disabled={loading || !url.trim()} onclick={check}
        ><PlugZap size="1.05em" />{$_("server.test_connection")}</button
      >
      <button type="submit" class="cx-btn" disabled={(!reached && !$wizardPreview) || loading}
        >{$_("common.continue")}<ArrowRight size="1.05em" /></button
      >
    </div>
  </form>
</SetupShell>
