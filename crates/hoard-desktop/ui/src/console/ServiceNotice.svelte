<script lang="ts">
  /**
   * Two things that stop backups and that the user can act on. A self-hosted
   * server that does not answer (`stores/serverReach.ts`), with Retry and
   * Forget server, so a dead session can be dropped without reinstalling.
   * And the sync service not running, and why: the reason the service reports
   * (`AgentStatus.reason`), the raw error under it for a bug report, and the
   * one action that fixes the session cases. Same copy as the Panel's banner.
   *
   * Waits three seconds of the service being down before showing: the store
   * starts blank, and a notice that read the blank painted "the service is
   * stopped" over an app that was still opening.
   */
  import { _ } from "svelte-i18n";
  import { push } from "svelte-spa-router";
  import { AlertTriangle, RotateCw } from "@lucide/svelte";
  import { auth } from "../lib/stores/auth";
  import { showError } from "../lib/stores/error_dialog";
  import {
    forgetUnreachableServer,
    probeSelfHostedServer,
    probingServer,
    serverUnreachable,
  } from "../lib/stores/serverReach";
  import type { EngineDownReason, KeyringFault } from "../lib/api";
  import { status } from "../lib/stores/agent";
  import { signOutEverything } from "../lib/stores/session";
  import { toastError, toastSuccess } from "../lib/stores/toasts";

  const down = $derived($status.known && !$status.running);
  // No reason and no error yet: the engine is still starting, not stopped. It
  // checks the session with the server first, and on a bad network that takes
  // a while; "stopped" for those seconds was the complaint of 07-12-2026. An
  // older service says no reason at all (`undefined`), and keeps the generic
  // line.
  const starting = $derived($status.reason === "unknown" && !$status.last_error);
  let settled = $state(false);
  $effect(() => {
    if (!down) {
      settled = false;
      return;
    }
    // A start takes a few seconds by itself: only a slow one is worth a line.
    const t = setTimeout(() => (settled = true), starting ? 10_000 : 3000);
    return () => clearTimeout(t);
  });

  // An older service, or a failure it does not classify, says nothing: then
  // the generic line is the honest answer.
  function messageKey(reason: EngineDownReason | undefined, keyring: KeyringFault | null | undefined): string {
    switch (reason) {
      case "no_session":
        return "dashboard.service_offline_no_session";
      case "keyring_unreadable":
        return keyringKey(keyring);
      case "session_expired":
        return "dashboard.service_offline_expired";
      case "unreachable":
        return "dashboard.service_offline_unreachable";
      default:
        return "dashboard.service_offline_banner";
    }
  }

  // One reason with four different next steps: a machine with no keyring
  // daemon has nothing to unlock.
  function keyringKey(fault: KeyringFault | null | undefined): string {
    switch (fault) {
      case "missing":
        return "dashboard.service_offline_keyring_missing";
      case "locked":
        return "dashboard.service_offline_keyring_locked";
      case "refused":
        return "dashboard.service_offline_keyring_refused";
      case "damaged":
        return "dashboard.service_offline_keyring_damaged";
      default:
        return "dashboard.service_offline_keyring";
    }
  }

  // Signing in again hands the service a session and rewrites the keyring item
  // under it. For anything else the button would be a placebo.
  const fixable = $derived(
    $status.reason === "no_session" || $status.reason === "keyring_unreadable" || $status.reason === "session_expired",
  );

  let forgetting = $state(false);
  async function forgetServer() {
    forgetting = true;
    try {
      await forgetUnreachableServer();
      push("/onboarding/language");
    } catch (e) {
      showError(e);
    } finally {
      forgetting = false;
    }
  }

  let signingOut = $state(false);
  async function signInAgain() {
    signingOut = true;
    try {
      await signOutEverything();
      toastSuccess($_("dashboard.signed_out"));
      push("/onboarding/language");
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      signingOut = false;
    }
  }
</script>

{#if $serverUnreachable && $auth.user}
  <div class="cx-row warn cx-notice" role="status">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("server.unreachable_title")}</div>
      <div class="rd">{$_("server.unreachable_body", { values: { url: $auth.user.server_url } })}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn" disabled={$probingServer || forgetting} onclick={() => void probeSelfHostedServer()}
        ><RotateCw size="1.05em" />{$_("server.retry")}</button
      >
      <button type="button" class="cx-btn muted" disabled={$probingServer || forgetting} onclick={forgetServer}
        >{$_("server.forget")}</button
      >
    </div>
  </div>
{/if}

{#if settled}
  <div class="cx-row warn cx-notice" role="status">
    <div>
      {#if starting}
        <div class="rt"><RotateCw size="1em" />{$_("dashboard.service_starting")}</div>
        <div class="rd">{$_("dashboard.service_starting_hint")}</div>
      {:else}
        <div class="rt"><AlertTriangle size="1em" />{$_(messageKey($status.reason, $status.keyring))}</div>
        {#if $status.last_error}<div class="rd mono">{$status.last_error}</div>{/if}
      {/if}
    </div>
    {#if fixable}
      <div class="rc">
        <button type="button" class="cx-btn" disabled={signingOut} onclick={signInAgain}
          >{$_("dashboard.service_offline_signin")}</button
        >
      </div>
    {/if}
  </div>
{/if}
