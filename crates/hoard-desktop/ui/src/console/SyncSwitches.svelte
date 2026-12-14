<script lang="ts">
  /** Sync and Automatic: the two switches that change what the whole app does,
   *  kept in sight in their own floating dock (`SwitchDock.svelte`). */
  import { _ } from "svelte-i18n";
  import { RefreshCw } from "@lucide/svelte";
  import AnimIcon from "../lib/components/AnimIcon.svelte";
  import MarioStar from "../lib/components/MarioStar.svelte";
  import { automaticState } from "../lib/stores/automatic";
  import { cloud } from "../lib/stores/cloud";
  import * as api from "../lib/api";
  import { prefs, writePrefs } from "../lib/stores/prefs";
  import { formatBytes } from "../lib/utils/format";
  import { Intent } from "./intent.svelte";
  import { openSettings } from "./settings/open";
  import { showError } from "../lib/stores/error_dialog";
  import { toastInfo, toastSuccess } from "../lib/stores/toasts";

  const cloudAccount = $derived($cloud.account);
  const quotaText = $derived.by(() => {
    if (!cloudAccount) return null;
    const used = formatBytes(cloudAccount.storage_used_bytes);
    const cap = cloudAccount.storage_limit_bytes > 0 ? formatBytes(cloudAccount.storage_limit_bytes) : "∞";
    return `${used} / ${cap}`;
  });
  const quotaTip = $derived(
    cloudAccount?.storage_status === "full"
      ? $_("account.storage_full")
      : cloudAccount?.storage_status === "purging"
        ? $_("account.storage_purging")
        : $_("account.storage"),
  );
  const avatarUrl = $derived(cloudAccount?.avatar_url?.trim() || null);
  let avatarBroken = $state(false);
  $effect(() => {
    void avatarUrl;
    avatarBroken = false;
  });

  const syncOn = $derived($prefs?.global_sync ?? false);
  const autoOn = $derived($prefs?.automatic_mode ?? false);
  // "Everything by hand" has nothing for Sync to do: the switch goes.
  const manual = $derived($prefs?.manual_only ?? false);

  // What Automatic is doing right now, in place of its plain on/off while it
  // works through a phase.
  const phase = $derived.by(() => {
    const s = $automaticState;
    switch (s.kind) {
      case "idle":
        return null;
      case "detecting":
        return $_("automatic.detecting");
      case "tracking":
        return $_("automatic.tracking", { values: { done: s.done, total: s.total } });
      case "starting_agent":
        return $_("automatic.starting_agent");
      case "syncing":
        return $_("automatic.syncing");
    }
  });
  // They move when pressed and stay (`intent.svelte.ts`), as every switch:
  // greyed out until the service answered, they read as the app stalling.
  const sw = new Intent();
  const syncShown = $derived(sw.shown("sync", syncOn));
  const autoShown = $derived(sw.shown("auto", autoOn));
  const failed = (e: unknown) => {
    showError(e);
    throw e;
  };
  const writeSync = (v: boolean) =>
    writePrefs(() => api.setGlobalSync(v)).then(
      () => (v ? toastSuccess($_("sync.toggled_on")) : toastInfo($_("sync.toggled_off"))),
      failed,
    );
  const writeAuto = (v: boolean) =>
    writePrefs(() => api.setAutomaticMode(v)).then(
      () => (v ? toastSuccess($_("automatic.toggled_on")) : toastInfo($_("automatic.toggled_off"))),
      failed,
    );
</script>

<div class="cx-switches" data-tour="cx-switches">
  {#if !manual}
  <button
    type="button"
    class="cx-pill"
    class:off={!syncShown}
    role="switch"
    aria-checked={syncShown}
    aria-label={$_("sync.aria_toggle")}
    data-tip={$_("sync.help_tooltip")}
    use:sw.follow={["sync", syncOn]}
    onclick={() => sw.press("sync", syncOn, writeSync)}
  >
    <AnimIcon icon={RefreshCw} on={syncShown} kind="spin" size="1.1em" />{$_("sync.title")}
    <b>{syncShown ? $_("sync.on") : $_("sync.off")}</b>
  </button>
  {/if}
  <button
    type="button"
    class="cx-pill"
    class:off={!autoShown}
    role="switch"
    aria-checked={autoShown}
    aria-label={$_("automatic.aria_toggle")}
    data-tip={$_("automatic.help_tooltip")}
    use:sw.follow={["auto", autoOn]}
    onclick={() => sw.press("auto", autoOn, writeAuto)}
  >
    <AnimIcon
      icon={MarioStar}
      on={autoShown}
      kind="hop"
      size="1.1em"
      class={$automaticState.kind === "idle" ? "" : "animate-pulse"}
    />
    {#if phase}
      {phase}
    {:else}
      {$_("console.automatic")} <b>{autoShown ? $_("automatic.on") : $_("automatic.off")}</b>
    {/if}
  </button>
  {#if cloudAccount && quotaText}
    <button
      type="button"
      class="cx-pill cx-quota"
      class:warn={cloudAccount.storage_status === "purging"}
      class:bad={cloudAccount.storage_status === "full"}
      class:has-av={avatarUrl !== null && !avatarBroken}
      aria-label={$_("account.title")}
      data-tip={quotaTip}
      onclick={() => openSettings("account")}
    >
      <span>{quotaText}</span>
      {#if avatarUrl && !avatarBroken}
        <img
          class="cx-pill-av"
          src={avatarUrl}
          alt=""
          referrerpolicy="no-referrer"
          onerror={() => (avatarBroken = true)}
        />
      {/if}
    </button>
  {/if}
</div>
