<script lang="ts">
  /**
   * Last step, both branches: who you are now, and how this machine syncs.
   * Backup only is the default, the one that never overwrites a folder here.
   * Finishing also turns on starting with the system: an app that keeps saves
   * safe is only useful running. Where the system refuses (a sandbox), what did
   * stick goes back into the prefs, and nothing stops the way in.
   */
  import { push } from "svelte-spa-router";
  import { ArrowRight, DownloadCloud, HardDrive } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import { auth } from "../../lib/stores/auth";
  import { cloud } from "../../lib/stores/cloud";
  import { wizardPreview } from "../../lib/stores/debug";
  import { clearOnboarding } from "../../lib/stores/onboarding";
  import { prefs, updatePrefs, writePrefs } from "../../lib/stores/prefs";
  import SetupShell from "./SetupShell.svelte";

  let mode = $state<api.SyncMode>("backup_only");
  let finishing = $state(false);

  const name = $derived($auth.user?.username ?? $cloud.account?.display_name ?? null);

  const MODES = [
    { m: "backup_only" as const, icon: HardDrive, title: "settings.mode_backup_title", desc: "settings.mode_backup_desc" },
    { m: "full_sync" as const, icon: DownloadCloud, title: "settings.mode_sync_title", desc: "settings.mode_sync_desc" },
  ];

  async function finish() {
    // A preview must not rewrite the real sync mode and autostart.
    if ($wizardPreview) {
      push("/collection");
      return;
    }
    finishing = true;
    await clearOnboarding();
    try {
      await writePrefs(() => api.setSyncMode(mode));
    } catch (e) {
      console.warn("setting sync mode on finish failed:", e);
    }
    try {
      const enabled = await api.setAutostart(true);
      await updatePrefs({ autostart: enabled });
    } catch (e) {
      console.warn("enabling autostart on finish failed:", e);
    }
    push("/collection");
  }
</script>

<SetupShell
  step="done"
  title={name
    ? $_("onboarding_done.title_named", { values: { username: name } })
    : $_("onboarding_done.title_generic")}
  lead={$_("onboarding_done.subtitle")}
>
  {#if $auth.user}
    <div class="cx-row">
      <div>
        <div class="rt">
          {$auth.user.username}
          {#if $auth.user.is_admin}<span class="cx-tag on">{$_("onboarding_done.administrator")}</span>{/if}
        </div>
        <div class="rd mono">{$auth.user.server_url}</div>
      </div>
    </div>
  {/if}
  <div class="cx-grp">{$_("settings.section_mode")}</div>
  {#each MODES as o (o.m)}
    <button
      type="button"
      class="cx-choice"
      aria-pressed={mode === o.m}
      data-nav-start={o.m === "backup_only" ? "" : undefined}
      onclick={() => (mode = o.m)}
    >
      <o.icon size="1.3em" />
      <span class="side">
        <span class="rt">{$_(o.title)}</span>
        <span class="rd">{$_(o.desc)}</span>
      </span>
    </button>
  {/each}
  <div class="cx-stepacts">
    <button type="button" class="cx-btn" disabled={finishing} onclick={finish}
      >{$_("console.setup_go")}<ArrowRight size="1.05em" /></button
    >
  </div>
</SetupShell>
