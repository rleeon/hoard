<script lang="ts">
  /** App: General and Notifications. */
  import Language from "./Language.svelte";
  import NoticeLog from "./NoticeLog.svelte";
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import { cloud } from "../../lib/stores/cloud";
  import { get } from "svelte/store";
  import { prefs, updatePrefs } from "../../lib/stores/prefs";
  import { osTag } from "../../lib/os";
  import Toggle from "./Toggle.svelte";

  let { id }: { id: "general" | "notifications" } = $props();

  /** macOS calls the tray the menu bar, and so do its texts. */
  const mac = osTag() === "macos" ? "_macos" : "";

  // Offered only where they change something (`titlebar.rs`, and no login
  // entry of our own inside the Flatpak).
  let titlebarToggleable = $state(false);
  let appAutostart = $state(false);
  onMount(() => {
    api.windowTitlebar().then((t) => (titlebarToggleable = t.toggleable)).catch(() => {});
    api.appAutostartAvailable().then((v) => (appAutostart = v)).catch(() => {});
    // The launcher entry can be removed by hand: the switch reads the OS.
    api
      .isAutostartEnabled()
      .then(async (real) => {
        const current = get(prefs);
        if (current && current.autostart !== real) await updatePrefs({ autostart: real });
      })
      .catch(() => {});
  });
</script>

{#if id === "general"}
  <!-- The language first (`Language.svelte`), and the same choice under the
       bar's language button. -->
  <Language />
  <Toggle
    field="close_to_tray"
    title={$_(`settings.close_to_tray_label${mac}`)}
    desc={$_(`settings.close_to_tray_desc${mac}`)}
    tip={$_("tip.close_to_tray")}
  />
  {#if titlebarToggleable}
    <Toggle
      field="system_titlebar"
      title={$_("settings.system_titlebar_label")}
      desc={$_("settings.system_titlebar_desc")}
      tip={$_("settings.system_titlebar_restart")}
    />
  {/if}
  {#if appAutostart}
    <Toggle
      field="autostart"
      title={$_("settings.autostart_label")}
      desc={$_("settings.autostart_desc")}
      tip={$_("tip.autostart")}
    />
    <Toggle
      field="start_minimised"
      title={$_("settings.start_minimised_label")}
      desc={$_(`settings.start_minimised_desc${mac}`)}
      tip={$_("tip.start_minimised")}
    />
  {/if}
{:else}
  <Toggle
    field="notify_on_success"
    title={$_("settings.notify_success_label")}
    desc={$_("settings.notify_success_desc")}
    tip={$_("tip.notify_success")}
  />
  <Toggle
    field="notify_on_failure"
    title={$_("settings.notify_failure_label")}
    desc={$_("settings.notify_failure_desc")}
    tip={$_("tip.notify_failure")}
  />
  <Toggle
    field="notify_on_restore_success"
    title={$_("settings.notify_restore_success_label")}
    desc={$_("settings.notify_restore_success_desc")}
    tip={$_("tip.notify_restore_success")}
  />
  <Toggle
    field="notify_on_restore_failure"
    title={$_("settings.notify_restore_failure_label")}
    desc={$_("settings.notify_restore_failure_desc")}
    tip={$_("tip.notify_restore_failure")}
  />
  <Toggle
    field="notify_on_game_activity"
    title={$_("settings.notify_game_label")}
    desc={$_("settings.notify_game_desc")}
    tip={$_("tip.notify_game")}
  />
  <Toggle
    field="notify_on_update"
    title={$_("settings.notify_update_label")}
    desc={$_("settings.notify_update_desc")}
    tip={$_("tip.notify_update")}
  />
  <Toggle
    field="notify_on_tracking"
    title={$_("settings.notify_tracking_label")}
    desc={$_("settings.notify_tracking_desc")}
    tip={$_("tip.notify_tracking")}
  />
  {#if $cloud.account}
    <Toggle
      field="live_activity_visible"
      title={$_("settings.live_activity_label")}
      desc={$_("settings.live_activity_desc")}
      tip={$_("activity.panel_move_hint")}
    />
  {/if}
  <NoticeLog />
{/if}
