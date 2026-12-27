<script lang="ts">
  /**
   * Settings › Cloud › Account: the Hoard One account, whole, in the console.
   * Signed in, who it is, the plan and its dates, what it uses against what it
   * has, the export of everything, and leaving or deleting it. Signed out, the
   * way in, and for someone on their own server, that this is a second, separate
   * place their saves could go (their server has its own section).
   *
   * The old Account page stays routable; nothing links it.
   */
  import { onDestroy, onMount } from "svelte";
  import { push } from "svelte-spa-router";
  import { _ } from "svelte-i18n";
  import { CreditCard, Download, LogOut, RefreshCw, Trash2 } from "@lucide/svelte";
  import MaskedEmail from "../../lib/components/MaskedEmail.svelte";
  import { auth } from "../../lib/stores/auth";
  import {
    cloud,
    deleteCloudAccount,
    downloadCloudExport,
    exportAllCloudData,
    exportStatusCloud,
    hydrateCloud,
    openBillingPortal,
    openUpgradePage,
    openWebAccount,
    planLabel,
    refreshCloud,
    setMaxSaveSize,
    startCloudLogin,
    type CloudExportStatus,
  } from "../../lib/stores/cloud";
  import { openLiberate } from "../../lib/stores/liberate";
  import { pass } from "../../lib/stores/pass";
  import { signOutEverything } from "../../lib/stores/session";
  import { openPricing } from "../../lib/stores/telemetry";
  import { toastError, toastInfo, toastSuccess } from "../../lib/stores/toasts";
  import { formatCloudError } from "../../lib/utils/cloudErrors";
  import { fmtDate, fmtNumber, formatBytes } from "../../lib/utils/format";
  import Dialog from "../Dialog.svelte";
  import Stepper from "./Stepper.svelte";

  const account = $derived($cloud.account);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  type Busy = "signin" | "logout" | "refresh" | "export" | "delete" | null;
  let busy = $state<Busy>(null);

  async function act(what: Exclude<Busy, null>, work: () => Promise<unknown>, fmt = errText) {
    if (busy) return;
    busy = what;
    try {
      await work();
    } catch (e) {
      toastError(fmt(e));
    } finally {
      busy = null;
    }
  }

  // ---- export of everything
  // The worker builds the ZIP in the background; the link shows up here (and by
  // email) once it is ready, so the status is polled while it builds.
  let exportState = $state<CloudExportStatus | null>(null);
  let exportPoll: ReturnType<typeof setInterval> | null = null;
  const exportBusy = $derived(exportState?.status === "pending" || exportState?.status === "running");

  function stopPoll() {
    if (exportPoll) clearInterval(exportPoll);
    exportPoll = null;
  }
  function startPoll() {
    if (exportPoll) return;
    exportPoll = setInterval(async () => {
      try {
        exportState = await exportStatusCloud();
        if (!exportBusy) stopPoll();
      } catch {
        stopPoll();
      }
    }, 4000);
  }

  onMount(async () => {
    if (!$cloud.hydrated) await hydrateCloud();
    if (!$cloud.account) return;
    try {
      exportState = await exportStatusCloud();
      if (exportBusy) startPoll();
    } catch {
      // No earlier export to show; the button still works.
    }
  });
  onDestroy(stopPoll);

  const exportAll = () =>
    act("export", async () => {
      if (exportBusy) return;
      const job = await exportAllCloudData();
      toastInfo($_("account.export_started"));
      exportState = {
        job_id: job.job_id,
        status: job.status as CloudExportStatus["status"],
        requested_at: null,
        size_bytes: null,
        expires_at: null,
        download_url: null,
        error: null,
      };
      startPoll();
    });

  // ---- session
  const signIn = () =>
    act("signin", async () => {
      if (await startCloudLogin()) toastInfo($_("account.opened_browser"));
    });

  // The same exit as the tray's and the old page's: both sessions, the setup and
  // the tour reset. Staying on a signed-out view is what made it look like the
  // session "came back".
  const signOutAll = () =>
    act("logout", async () => {
      await signOutEverything();
      toastInfo($_("account.signed_out"));
      push("/onboarding/language");
    });

  let deleteOpen = $state(false);
  let deleteWord = $state("");
  const deleteArmed = $derived(deleteWord.trim().toUpperCase() === "DELETE");
  const deleteAccount = () =>
    act("delete", async () => {
      if (!deleteArmed) return;
      await deleteCloudAccount();
      await signOutEverything();
      deleteOpen = false;
      toastInfo($_("account.delete_scheduled"));
      push("/onboarding/language");
    });

  // ---- the per-game cap
  // Bytes on the wire, tenths of a gigabyte on screen; the server clamps what
  // arrives, so the range is for the hand. A wide range (Pro) moves by halves,
  // or the pad would take ninety presses to cross it.
  const GB = 1024 * 1024 * 1024;
  let capOpen = $state(false);
  let capGb = $state(1);
  let capSaving = $state(false);
  const capSteps = $derived.by(() => {
    const a = account;
    if (!a?.save_size_min_bytes || !a?.save_size_max_bytes) return null;
    const min = Math.round((a.save_size_min_bytes / GB) * 10) / 10;
    const max = Math.round((a.save_size_max_bytes / GB) * 10) / 10;
    const step = max - min > 3 ? 0.5 : 0.1;
    const out: number[] = [];
    for (let v = min; v < max - 1e-6; v = Math.round((v + step) * 10) / 10) out.push(v);
    out.push(max);
    return out;
  });
  function openCap() {
    if (!account || !capSteps) return;
    const now = account.max_save_size_bytes / GB;
    capGb = capSteps.reduce((best, v) => (Math.abs(v - now) < Math.abs(best - now) ? v : best), capSteps[0]);
    capOpen = true;
  }
  async function saveCap() {
    capSaving = true;
    try {
      await setMaxSaveSize(Math.round(capGb * GB));
      toastSuccess($_("account.max_save_size_saved"));
      capOpen = false;
    } catch (e) {
      toastError(formatCloudError(e));
    } finally {
      capSaving = false;
    }
  }

  // ---- what the account uses
  const storage = $derived.by(() => {
    const a = account;
    if (!a) return null;
    if (a.storage_limit_bytes <= 0) return { pct: 0, cap: "∞", tone: "", status: "ok" as const };
    const pct = Math.max(0, Math.min(100, Math.round((a.storage_used_bytes / a.storage_limit_bytes) * 100)));
    // The server says how pressed the account is (it knows the plan's purge
    // line); the raw percentage is only for servers too old to send it. Inside a
    // downgrade window nothing is wrong yet, so no warning colour; red never
    // comes without amber first.
    const status = a.storage_status ?? "ok";
    const tone =
      status === "grace"
        ? "grace"
        : status === "full" || pct >= 100 || status === "purging"
          ? "bad"
          : pct >= 60
            ? "warn"
            : "";
    return { pct, cap: formatBytes(a.storage_limit_bytes), tone, status };
  });

  const downgrade = $derived.by(() => {
    const a = account;
    if (!a?.storage_limit_change_at || a.pending_storage_limit_bytes == null) return null;
    const at = new Date(a.storage_limit_change_at);
    return {
      size: formatBytes(a.pending_storage_limit_bytes),
      date: $fmtDate(at),
      days: Math.max(0, Math.ceil((at.getTime() - Date.now()) / 86_400_000)),
    };
  });

  function day(iso: string | null | undefined): string {
    if (!iso) return "—";
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? iso : $fmtDate(d, { year: "numeric", month: "short", day: "numeric" });
  }

  /** What follows the plan's name: a pass ends, a subscription renews or is
   *  set to cancel. A scheduled cancellation shows only its end, never a
   *  renewal, or the two dates contradict each other. */
  const planLine = $derived.by(() => {
    const a = account;
    if (!a) return "";
    if (a.subscription_interval === "once" && a.renews_at) {
      return $pass?.phase === "grace"
        ? $_("account.pass_grace", { values: { date: day($pass.proUntil) } })
        : $_("account.pass_ends_on", { values: { date: day(a.renews_at) } });
    }
    if (!a.subscription_status) return "";
    const status = $_("account.status_" + a.subscription_status, { default: a.subscription_status });
    if (a.cancel_at) return `${status} · ${$_("account.cancels_on", { values: { date: day(a.cancel_at) } })}`;
    if (a.renews_at) return `${status} · ${$_("account.renews_on", { values: { date: day(a.renews_at) } })}`;
    return status;
  });

  const limit = (used: number, cap: number) => `${used} / ${cap > 0 ? cap : "∞"}`;
</script>

{#if !$cloud.hydrated}
  <p class="cx-logempty">{$_("common.loading")}</p>
{:else if account}
  <div class="cx-row">
    <div class="cx-who">
      <!-- A picture or nothing: no letter stands in for a face (13-12-2026). -->
      {#if account.avatar_url}
        <img src={account.avatar_url} alt="" referrerpolicy="no-referrer" />
      {/if}
      <div>
        <div class="rt">
          {#if account.display_name}{account.display_name}{:else}<MaskedEmail email={account.email} />{/if}
        </div>
        <div class="rd"><MaskedEmail email={account.email} /></div>
      </div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        disabled={busy !== null}
        data-tip={$_("tip.account_refresh")}
        onclick={() => act("refresh", refreshCloud, formatCloudError)}
        ><RefreshCw size="1.05em" />{$_("account.refresh")}</button
      >
    </div>
  </div>

  <div class="cx-grp">{$_("account.plan")}</div>
  <div class="cx-row">
    <div>
      <div class="rt acc">{planLabel(account.plan)}</div>
      {#if planLine}<div class="rd">{planLine}</div>{/if}
    </div>
    <div class="rc">
      {#if account.plan === "free"}
        <button type="button" class="cx-btn muted" data-tip={$_("tip.see_plans")} onclick={() => openPricing("account")}
          >{$_("console.see_plans")}</button
        >
      {/if}
      {#if $pass}
        <button
          type="button"
          class="cx-btn muted"
          onclick={() => void openUpgradePage("pro", "once").catch((e) => toastError(formatCloudError(e)))}
          >{$_("pass.buy")}</button
        >
      {/if}
      {#if account.plan !== "free"}
        <!-- A pass has nothing to manage, only receipts. -->
        <button
          type="button"
          class="cx-btn muted"
          onclick={() => void openBillingPortal().catch((e) => toastError(formatCloudError(e)))}
          ><CreditCard size="1.05em" />{account.subscription_interval === "once"
            ? $_("account.view_invoices")
            : $_("account.manage_billing")}</button
        >
      {/if}
    </div>
  </div>

  {#if storage}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.storage")}</div>
        <div class="rd">
          {formatBytes(account.storage_used_bytes)} / {storage.cap}{#if storage.cap !== "∞"}&nbsp;· {$fmtNumber(storage.pct / 100, { style: "percent" })}{/if}
        </div>
        <div class="cx-meter {storage.tone}"><i style:width="{storage.cap === '∞' ? 100 : storage.pct}%"></i></div>
        {#if downgrade}
          <div class="rd">{$_("account.storage_downgrade_pending", { values: downgrade })}</div>
        {/if}
        {#if storage.status === "purging"}
          <div class="rd bad">{$_("account.storage_purging")}</div>
        {:else if storage.status === "full"}
          <div class="rd bad">{$_("account.storage_full")}</div>
        {/if}
      </div>
      <div class="rc">
        {#if storage.status === "full"}
          <button type="button" class="cx-btn" onclick={openLiberate}>{$_("liberate.cta")}</button>
        {/if}
      </div>
    </div>
  {/if}

  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.devices")}</div>
      <div class="rd">{limit(account.devices_used, account.devices_limit)}</div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        data-tip={$_("tip.devices_web")}
        onclick={() => void openWebAccount().catch((e) => toastError(formatCloudError(e)))}
        >{$_("account.devices_see")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.saves")}</div>
      <div class="rd">{limit(account.saves_used, account.saves_limit)}</div>
    </div>
  </div>
  {#if account.version_history_forever}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.history")}</div>
        <div class="rd">{$_("account.history_forever")}</div>
      </div>
    </div>
  {/if}
  {#if account.max_save_size_bytes > 0}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.max_save_size")}</div>
        <div class="rd">{formatBytes(account.max_save_size_bytes)}</div>
      </div>
      {#if capSteps}
        <div class="rc">
          <button type="button" class="cx-btn muted" data-tip={$_("tip.max_save_size")} onclick={openCap}
            >{$_("account.max_save_size_edit")}</button
          >
        </div>
      {/if}
    </div>
  {/if}
  {#if account.bandwidth_quota_bytes > 0}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.bandwidth")}</div>
        <div class="rd">
          {$_("account.bandwidth_value", {
            values: {
              amount: formatBytes(account.bandwidth_quota_bytes),
              minutes: Math.round(account.bandwidth_window_secs / 60),
            },
          })}
        </div>
      </div>
    </div>
  {/if}

  <div class="cx-grp">{$_("account.data_section")}</div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.export_all")}</div>
      <div class="rd">{$_("account.data_section_body")}</div>
      {#if exportBusy}
        <div class="rd">{$_("account.export_building")}</div>
      {:else if exportState?.status === "done" && exportState.download_url}
        <div class="rd acc">{$_("account.export_ready")}</div>
      {:else if exportState?.status === "expired" || (exportState?.status === "done" && !exportState.download_url)}
        <div class="rd">{$_("account.export_expired")}</div>
      {:else if exportState?.status === "failed"}
        <div class="rd bad">{$_("account.export_failed")}</div>
      {/if}
    </div>
    <div class="rc">
      {#if exportState?.status === "done" && exportState.download_url}
        {@const url = exportState.download_url}
        <button
          type="button"
          class="cx-btn"
          data-tip={$_("tip.export_download")}
          onclick={() => downloadCloudExport(url).catch((e) => toastError(errText(e)))}
          ><Download size="1.05em" />{$_("account.export_download")}</button
        >
      {/if}
      <button
        type="button"
        class="cx-btn muted"
        disabled={busy !== null || exportBusy}
        data-tip={$_("tip.export_all")}
        onclick={exportAll}
        ><Download size="1.05em" />{$_("account.export_all")}</button
      >
    </div>
  </div>

  <div class="cx-grp">{$_("console.session")}</div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("account.sign_out")}</div>
      <div class="rd">{$_("console.sign_out_desc")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" disabled={busy !== null} data-tip={$_("tip.sign_out")} onclick={signOutAll}
        ><LogOut size="1.05em" />{$_("account.sign_out")}</button
      >
    </div>
  </div>
  <div class="cx-row danger">
    <div>
      <div class="rt">{$_("account.delete_account")}</div>
      <div class="rd">{$_("account.danger_zone_body")}</div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn danger"
        disabled={busy !== null}
        data-tip={$_("tip.delete_account")}
        onclick={() => {
          deleteWord = "";
          deleteOpen = true;
        }}><Trash2 size="1.05em" />{$_("account.delete_account")}</button
      >
    </div>
  </div>
{:else}
  <div class="cx-row">
    <div>
      <div class="rt">{$_($auth.user ? "account.selfhost_cloud_title" : "account.signin_title")}</div>
      <div class="rd">{$_($auth.user ? "account.selfhost_cloud_body" : "account.signin_subtitle")}</div>
      <div class="rd">{$_("account.signin_hint")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn" data-nav-start disabled={busy !== null} onclick={signIn}
        >{$_("account.signin_button")}</button
      >
    </div>
  </div>
  <div class="cx-feats">
    {#each ["storage", "sync", "privacy"] as f (f)}
      <div>
        <b>{$_(`account.feature_${f}`)}</b>
        <span>{$_(`account.feature_${f}_body`)}</span>
      </div>
    {/each}
  </div>
  {#if !$auth.user}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("account.selfhost_title")}</div>
        <div class="rd">{$_("account.selfhost_body")}</div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn muted" onclick={() => push("/onboarding/server?from=account")}
          >{$_("account.selfhost_action")}</button
        >
      </div>
    </div>
  {/if}
{/if}

<Dialog
  open={capOpen}
  title={$_("account.max_save_size_modal_title")}
  dismissible={!capSaving}
  onClose={() => (capOpen = false)}
>
  <p>{$_("account.max_save_size_modal_body")}</p>
  {#if capSteps}
    <div class="cx-capline">
      <span>{$_("account.max_save_size_limit")}</span>
      <Stepper
        value={capGb}
        options={capSteps}
        label={(v) => formatBytes(v * GB)}
        onchange={(v) => (capGb = v)}
        clamp
        disabled={capSaving}
      />
    </div>
    {#if account && account.storage_limit_bytes > 0 && capGb * GB > account.storage_limit_bytes / 2}
      <p class="note warn">
        {$_("account.max_save_size_eats_storage", { values: { total: formatBytes(account.storage_limit_bytes) } })}
      </p>
    {/if}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={capSaving} onclick={() => (capOpen = false)}
      >{$_("common.cancel")}</button
    >
    <button type="button" class="cx-btn" disabled={capSaving} onclick={saveCap}>{$_("common.save")}</button>
  {/snippet}
</Dialog>

<Dialog
  open={deleteOpen}
  title={$_("account.delete_modal_title")}
  dismissible={busy !== "delete"}
  onClose={() => (deleteOpen = false)}
>
  <p>{$_("account.delete_modal_body")}</p>
  <p class="note">{$_("account.delete_modal_grace")}</p>
  <label class="cx-field">
    <span>{$_("account.delete_type_confirm")}</span>
    <input
      class="cx-input"
      type="text"
      bind:value={deleteWord}
      placeholder="DELETE"
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy === "delete"} onclick={() => (deleteOpen = false)}
      >{$_("common.cancel")}</button
    >
    <button
      type="button"
      class="cx-btn danger"
      data-nav-danger
      disabled={busy !== null || !deleteArmed}
      onclick={deleteAccount}><Trash2 size="1.05em" />{$_("account.delete_confirm")}</button
    >
  {/snippet}
</Dialog>
