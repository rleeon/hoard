<script lang="ts">
  /** Cloud › Server: the self-hosted server this machine is signed in to, what
   *  it allows and how it is, its upgrade, and forgetting it. The Hoard One
   *  account is `AccountSection`. */
  import { onMount } from "svelte";
  import { push } from "svelte-spa-router";
  import { _ } from "svelte-i18n";
  import Coded from "../../lib/components/Coded.svelte";
  import { RefreshCw } from "@lucide/svelte";
  import { auth, refreshQuota, signOut } from "../../lib/stores/auth";
  import { refreshDevices, remoteDevices } from "../../lib/stores/devices";
  import { healthCheck, type HealthInfo } from "../../lib/api";
  import { showError } from "../../lib/stores/error_dialog";
  import { clearOnboarding, clearTourSeen } from "../../lib/stores/onboarding";
  import { toastError, toastInfo, toastSuccess } from "../../lib/stores/toasts";
  import { checkForUpdates, lastReport, triggerServerUpgrade } from "../../lib/stores/updates";
  import { fmtNumber, formatBytes } from "../../lib/utils/format";
  import Dialog from "../Dialog.svelte";
  import { errorText } from "./prefs";

  const server = $derived($lastReport?.server ?? null);
  // The server upgrades itself over HTTP (ADR 0017), from any OS, and only for
  // an admin: anyone else gets the command to run on the box.
  const canUpgrade = $derived($auth.user?.is_admin === true && $auth.user?.is_cloud_server !== true);

  let checking = $state(false);
  let upgrading = $state(false);
  let forgetOpen = $state(false);
  let forgetting = $state(false);

  onMount(() => {
    // The boot probe may have run before there was a server to ask about.
    if ($lastReport == null || ($lastReport.server == null && $auth.user)) {
      checkForUpdates().catch(() => {});
    }
    void probe();
  });

  // ---- what the server allows, and how it is
  let health = $state<HealthInfo | null>(null);
  let refreshing = $state(false);

  /** Version and uptime of the box. An unreachable server leaves the row with
   *  a dash rather than an error over numbers that are still right. */
  async function probe() {
    const url = $auth.user?.server_url;
    if (!url) return;
    try {
      health = await healthCheck(url);
    } catch {
      health = null;
    }
    void refreshDevices();
  }

  async function refresh() {
    refreshing = true;
    try {
      await refreshQuota();
      await probe();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      refreshing = false;
    }
  }

  const used = $derived.by(() => {
    const u = $auth.user;
    if (!u || u.storage_quota_bytes <= 0) return null;
    const pct = Math.min(100, Math.round((u.storage_used_bytes / u.storage_quota_bytes) * 100));
    return { pct, tone: pct >= 90 ? "bad" : pct >= 60 ? "warn" : "" };
  });

  const cap = (n: number | null | undefined) => (n == null ? $_("account.selfhost_unlimited") : String(n));

  function uptime(secs: number): string {
    const days = Math.floor(secs / 86400);
    if (days >= 1) return $_("account.uptime_days", { values: { days } });
    const hours = Math.floor(secs / 3600);
    if (hours >= 1) return $_("account.uptime_hours", { values: { hours } });
    return $_("account.uptime_minutes", { values: { minutes: Math.max(1, Math.floor(secs / 60)) } });
  }

  async function recheck() {
    checking = true;
    try {
      await checkForUpdates();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      checking = false;
    }
  }

  async function upgrade() {
    upgrading = true;
    try {
      const outcome = await triggerServerUpgrade();
      if (outcome.kind === "confirmed") {
        toastSuccess($_("settings.server_remote_upgrade_confirmed", { values: { version: outcome.version } }));
      } else {
        toastInfo($_("settings.server_remote_upgrade_scheduled"));
      }
      checkForUpdates().catch(() => {});
    } catch (e) {
      showError(e);
    } finally {
      upgrading = false;
    }
  }

  async function copyCommand() {
    try {
      await navigator.clipboard.writeText("sudo hoard-server upgrade");
      toastSuccess($_("settings.server_command_copied"));
    } catch {
      toastInfo($_("settings.server_command_manual"));
    }
  }

  // Forgetting wipes the saved address and token, which is what stops the app
  // reconnecting to a dead server on every launch, and starts the welcome over.
  async function forget() {
    forgetting = true;
    try {
      await signOut();
      await clearOnboarding();
      await clearTourSeen();
      forgetOpen = false;
      toastSuccess($_("settings.forgotten_toast"));
      push("/onboarding/language");
    } catch (e) {
      toastError(errorText(e));
    } finally {
      forgetting = false;
    }
  }
</script>

{#if $auth.user}
  <div class="cx-row">
    <div>
      <div class="rt">
        {$_("settings.signed_in_as")}
        {#if $auth.user.is_admin}<span class="cx-tag">{$_("onboarding_done.administrator")}</span>{/if}
      </div>
      <div class="rd mono">{$auth.user.username} @ {$auth.user.server_url}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" disabled={refreshing} onclick={refresh}
        ><RefreshCw size="1.05em" />{$_("account.refresh")}</button
      >
    </div>
  </div>
  {#if used}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.storage")}</div>
        <div class="rd">
          {formatBytes($auth.user.storage_used_bytes)} / {formatBytes($auth.user.storage_quota_bytes)}&nbsp;· {$fmtNumber(used.pct / 100, { style: "percent" })}
        </div>
        <div class="cx-meter {used.tone}"><i style:width="{used.pct}%"></i></div>
      </div>
    </div>
  {/if}
  <!-- The ceiling that turns a backup into a 413. It is the operator's own
       knob, and until it was shown the only way to learn it existed was to hit it. -->
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.selfhost_max_snapshot")}</div>
      <div class="rd">
        {#if $auth.user.max_snapshot_size_bytes && $auth.user.max_snapshot_size_bytes > 0}
          {formatBytes($auth.user.max_snapshot_size_bytes)}&nbsp;· <Coded text={$_("account.selfhost_max_snapshot_hint")} />
        {:else}—{/if}
      </div>
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.selfhost_versions")}</div>
      <div class="rd">
        {cap($auth.user.max_versions)}&nbsp;· {$_("account.selfhost_versions_manual", {
          values: { count: cap($auth.user.max_manual_versions) },
        })}
      </div>
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.devices")}</div>
      <div class="rd">{$remoteDevices.length > 0 ? $remoteDevices.length : "—"}</div>
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.selfhost_server")}</div>
      <div class="rd">{health ? `${health.version} · ${uptime(health.uptime_secs)}` : "—"}</div>
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("settings.server_version_label")}</div>
      <div class="rd">
        {#if !server}
          {$_("common.loading")}
        {:else if server.available && server.latest}
          {server.current ?? "?"} · {$_("settings.server_update_available", { values: { latest: server.latest } })}
        {:else if server.error}
          {$_("settings.server_probe_failed")}
        {:else}
          {server.current ?? ""} · {$_("settings.server_up_to_date")}
        {/if}
      </div>
    </div>
    <div class="rc">
      {#if server?.available}
        {#if canUpgrade}
          <button type="button" class="cx-btn" disabled={upgrading} onclick={upgrade}
            >{$_("settings.server_upgrade_button")}</button
          >
        {:else}
          <button type="button" class="cx-btn" onclick={copyCommand}>{$_("settings.server_copy_command")}</button>
        {/if}
      {/if}
      <button type="button" class="cx-btn muted" disabled={checking} onclick={recheck}
        >{$_("settings.server_recheck")}</button
      >
    </div>
  </div>
  <div class="cx-row danger">
    <div>
      <div class="rt">{$_("settings.forget_server")}</div>
      <div class="rd">{$_("settings.forget_server_desc")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn danger" onclick={() => (forgetOpen = true)}>{$_("settings.forget_server")}</button>
    </div>
  </div>

  <Dialog
    open={forgetOpen}
    title={$_("settings.forget_confirm_title")}
    dismissible={!forgetting}
    onClose={() => (forgetOpen = false)}
  >
    <p>{$_("settings.forget_confirm_body", { values: { url: $auth.user.server_url } })}</p>
    {#snippet actions()}
      <button type="button" class="cx-btn muted" disabled={forgetting} onclick={() => (forgetOpen = false)}
        >{$_("common.cancel")}</button
      >
      <button type="button" class="cx-btn danger" data-nav-danger disabled={forgetting} onclick={forget}
        >{$_("settings.forget_confirm_cta")}</button
      >
    {/snippet}
  </Dialog>
{/if}
