<script lang="ts">
  /** The short ones: the shortcut over a game (shown under the controller and
   *  keys), Privacy, and About with the updates. */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { osTag } from "../../lib/os";
  import * as api from "../../lib/api";
  import { cloud } from "../../lib/stores/cloud";
  import {
    DEFAULT_HOTKEY,
    hotkeyEnabled,
    hotkeyAccel,
    setHotkeyEnabled,
    setHotkeyAccel,
  } from "../../lib/stores/hotkey";
  import { openRepoPage, updatePromptOpen } from "../../lib/stores/panels";
  import { toastError } from "../../lib/stores/toasts";
  import { checkForUpdates, lastReport } from "../../lib/stores/updates";
  import { APP_VERSION } from "../../lib/version";
  import { tapVersion } from "../../lib/stores/versionTap";
  import { welcomeAgain } from "../welcome";
  import AiModels from "./AiModels.svelte";
  import Toggle from "./Toggle.svelte";
  import { errorText } from "./prefs";

  let { id, onUnlock = () => {} }: { id: "overlay" | "privacy" | "about"; onUnlock?: () => void } = $props();

  // Five quick taps on the version open the diagnostics, as on the old
  // sidebar's label; here it is the only version on screen.
  function tap() {
    tapVersion($_("diagnostics.unlocked_toast"));
    if (sessionStorage.getItem("hoard-diagnostics-unlocked") === "1") onUnlock();
  }

  let installChannel = $state<api.InstallChannel | null>(null);
  // Formats are names and stay as they are; only the three that describe
  // something go through the locale.
  const KIND_NAME: Partial<Record<api.InstallChannel["kind"], string>> = {
    flatpak: "Flatpak",
    appimage: "AppImage",
    deb: ".deb",
    rpm: ".rpm",
    msi: ".msi",
    nsis: "setup.exe",
    setup: "Hoard Setup",
    mac_app: "macOS",
  };
  const kindLabel = (k: api.InstallChannel["kind"]) => KIND_NAME[k] ?? $_(`settings.install_kind_${k}`);
  onMount(() => {
    api.appInstallChannel().then((c) => (installChannel = c)).catch(() => {});
  });

  // ---- the shortcut over a game
  // Listened for in the capture phase, so the combination sets nothing off on
  // the page while it is being assigned, and only with a modifier: a global
  // single-key shortcut would eat that key in every application.
  let capturing = $state(false);
  const MODS: [keyof KeyboardEvent, string][] = [
    ["ctrlKey", "Ctrl"],
    ["altKey", "Alt"],
    ["shiftKey", "Shift"],
    ["metaKey", "Super"],
  ];
  function accelFrom(e: KeyboardEvent): string | null {
    const parts = MODS.filter(([k]) => e[k]).map(([, name]) => name);
    if (parts.length === 0) return null;
    const code = e.code;
    let key: string | null = null;
    if (/^Key[A-Z]$/.test(code)) key = code.slice(3);
    else if (/^Digit[0-9]$/.test(code)) key = code.slice(5);
    else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) key = code;
    else if (code === "Space") key = "Space";
    return key ? [...parts, key].join("+") : null;
  }
  function onCaptureKey(e: KeyboardEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape") {
      capturing = false;
      return;
    }
    const accel = accelFrom(e);
    if (!accel) return;
    capturing = false;
    setHotkeyAccel(accel);
  }
  $effect(() => {
    if (!capturing) return;
    window.addEventListener("keydown", onCaptureKey, true);
    return () => window.removeEventListener("keydown", onCaptureKey, true);
  });

  // ---- updates
  let checking = $state(false);
  async function check() {
    checking = true;
    try {
      await checkForUpdates();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      checking = false;
    }
  }
  const client = $derived($lastReport?.client ?? null);
</script>

{#if id === "overlay"}
  <Toggle
    title={$_("settings.overlay_label")}
    desc={$_("settings.overlay_desc")}
    tip={osTag() === "linux" ? $_("tip.overlay_wayland") : undefined}
    checked={$hotkeyEnabled}
    onchange={(on) => setHotkeyEnabled(on)}
  />
  {#if $hotkeyEnabled}
    <div class="cx-row" data-tip={$_("tip.overlay_hotkey")}>
      <div>
        <div class="rt">{$_("settings.overlay_hotkey_label")}</div>
        <div class="rd">{$_("settings.overlay_hotkey_desc")}</div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn" class:muted={!capturing} onclick={() => (capturing = true)}>
          {capturing ? $_("settings.overlay_hotkey_capture") : $hotkeyAccel}
        </button>
        {#if $hotkeyAccel !== DEFAULT_HOTKEY && !capturing}
          <button type="button" class="cx-btn muted" onclick={() => setHotkeyAccel(DEFAULT_HOTKEY)}
            >{$_("settings.overlay_hotkey_reset")}</button
          >
        {/if}
      </div>
    </div>
  {/if}
{:else if id === "privacy"}
  <Toggle
    field="anonymous_telemetry"
    title={$_("settings.telemetry_label")}
    desc={$_("settings.telemetry_desc")}
    tip={$_("tip.telemetry")}
  />
  <Toggle
    field="wrapple_telemetry"
    title={$_("settings.wrapple_telemetry_label")}
    desc={$_("settings.wrapple_telemetry_desc")}
    alarm
  />
{:else if id === "about"}
  <div class="cx-row">
    <div>
      <!-- The self-hosted copy talks about your server; on Hoard One it would
           be telling someone something untrue. Five quick taps on it open the
           diagnostics, as on the old sidebar's version. -->
      <button type="button" class="rt" tabindex="-1" data-nav-skip onclick={tap}>
        {$_($cloud.account ? "settings.about_cloud_line_1" : "settings.about_line_1", {
          values: { version: APP_VERSION },
        })}
      </button>
      <div class="rd">{$_($cloud.account ? "settings.about_cloud_line_2" : "settings.about_line_2")}</div>
      <!-- CC BY-NC-SA 3.0 asks for the credit wherever the data is used. -->
      <div class="rd">{$_("settings.about_catalog_credit")}</div>
      <!-- So does CC BY-SA, for the photos that have it (`consoles` in covers.json). -->
      <div class="rd">{$_("settings.about_photo_credit")}</div>
      {#if installChannel}
        <div class="rd">
          {$_("settings.about_install", { values: { kind: kindLabel(installChannel.kind) } })}
          <span class="mono"><PathLink path={installChannel.detail} /></span>
        </div>
      {/if}
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("console.sec_updates")}</div>
      {#if client}
        <div class="rd">
          {client.available && client.latest
            ? $_("updates.client_available", { values: { latest: client.latest } })
            : $_("console.up_to_date")}
        </div>
      {/if}
    </div>
    <div class="rc">
      <!-- The same question the top bar's update icon asks, from where people
           look for it. -->
      {#if client?.available}
        <button type="button" class="cx-btn" data-tip={$_("tip.update_now")} onclick={() => updatePromptOpen.set(true)}
          >{$_("console.update_now")}</button
        >
      {/if}
      <button type="button" class="cx-btn" disabled={checking} data-tip={$_("tip.check_updates")} onclick={check}
        >{$_("console.check_updates")}</button
      >
    </div>
  </div>
  <AiModels />
  <div class="cx-row">
    <div><div class="rt">{$_("console.welcome_again")}</div></div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        data-tip={$_("tip.welcome_again")}
        onclick={() => welcomeAgain.update((n) => n + 1)}>{$_("console.open")}</button
      >
    </div>
  </div>
  <!-- Also in the top bar, as a star. -->
  <div class="cx-row">
    <div><div class="rt">{$_("github.star_label")}</div></div>
    <div class="rc">
      <button type="button" class="cx-btn muted" data-tip={$_("tip.github")} onclick={openRepoPage}>GitHub</button>
    </div>
  </div>
{/if}
