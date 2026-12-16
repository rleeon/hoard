<script lang="ts">
  /**
   * Settings, every persistent app preference lives here.
   *
   * Each row is its own atomic toggle: flipping a switch writes to disk
   * immediately, so users don't have to hunt for a Save button. The "danger"
   * actions (clear cache, sign out) sit at the bottom in a separate card so
   * they can't be hit by reflex.
   */
  import { onMount, onDestroy } from "svelte";
  import { push } from "svelte-spa-router";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { _, locale } from "svelte-i18n";
  import {
    Power,
    BellRing,
    BellOff,
    Minimize2,
    LogIn,
    LogOut,
    Info,
    FileText,
    ChevronRight,
    BarChart3,
    Clock,
    RefreshCw,
    Database,
    Languages,
    Palette,
    Activity,
    DownloadCloud,
    Hand,
    HardDrive,
    Server,
    ServerCog,
    Gamepad2,
    ZoomIn,
    PanelTop,
    Sparkles,
  } from "@lucide/svelte";

  import Card from "../lib/components/Card.svelte";
  import Button from "../lib/components/Button.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import AnimIcon from "../lib/components/AnimIcon.svelte";
  import { customNames } from "../lib/stores/gameNames";
  import { titleFromSlug, fmtNumber } from "../lib/utils/format";
  import MaskedEmail from "../lib/components/MaskedEmail.svelte";
  import SettingsRow from "../lib/components/SettingsRow.svelte";
  import Select from "../lib/components/Select.svelte";
  import GemIcon, { cutFor } from "../lib/components/GemIcon.svelte";
  import { prefs, hydratePrefs, updatePrefs } from "../lib/stores/prefs";
  import {
    accentHue,
    setAccentHue,
    gems,
    DEFAULT_GEM_HUE,
    gemFor,
    setSpecialChoice,
    setSpecialModeId,
    specialActive,
    specialModeId,
    specialModes,
    type SpecialModeId,
  } from "../lib/stores/theme";
  import {
    uiScale,
    setUiScale,
    resetUiScale,
    MIN_SCALE,
    MAX_SCALE,
  } from "../lib/stores/uiScale";
  import {
    overlayEnabled,
    overlayHotkey,
    setOverlayEnabled,
    setOverlayHotkey,
    DEFAULT_HOTKEY,
  } from "../lib/stores/gameOverlay";
  import { auth, signOut } from "../lib/stores/auth";
  import { cloud, planLabel } from "../lib/stores/cloud";
  import { supportedLocales, setLocale } from "../lib/i18n";
  import * as api from "../lib/api";
  import { APP_VERSION } from "../lib/version";
  import { toastError, toastInfo, toastSuccess } from "../lib/stores/toasts";
  import { showError } from "../lib/stores/error_dialog";
  import {
    checkForUpdates,
    lastReport,
    triggerServerUpgrade,
  } from "../lib/stores/updates";
  import { clearOnboarding, clearTourSeen } from "../lib/stores/onboarding";
  import { osTag } from "../lib/os";

  let saving = $state<string | null>(null);
  /** macOS calls the tray the menu bar, and so do its texts. */
  const onMac = osTag() === "macos";
  /** Whether the switch for the system title bar is offered at all: on macOS
   *  there is no bar of ours to turn off, and under gamescope or with
   *  `HOARD_SYSTEM_TITLEBAR` set the answer is already decided (`titlebar.rs`). */
  let titlebarToggleable = $state(false);
  /** The window's own login entry (and the minimised start that only it can
   *  trigger). Not offered inside the Flatpak (`app_autostart_supported`). */
  let appAutostart = $state(false);
  let installChannel = $state<api.InstallChannel | null>(null);
  let signingOut = $state(false);
  // Gate the "forget server" action behind a confirm modal. Forgetting wipes
  // the saved address + token (session.toml + keyring), which is what stops
  // the app reconnecting to a dead/abandoned self-hosted box on every launch.
  let forgetModalOpen = $state(false);

  // Accent picker: repoints the "gem" hue live via CSS variables on <html>.
  // Formats are names and stay as they are; only the three that describe
  // something go through the locale.
  function installKindLabel(kind: api.InstallChannel["kind"]): string {
    switch (kind) {
      case "flatpak":
        return "Flatpak";
      case "appimage":
        return "AppImage";
      case "deb":
        return ".deb";
      case "rpm":
        return ".rpm";
      case "msi":
        return ".msi";
      case "nsis":
        return "setup.exe";
      case "setup":
        return "Hoard Setup";
      case "mac_app":
        return "macOS";
      case "system":
        return $_("settings.install_kind_system");
      case "dev":
        return $_("settings.install_kind_dev");
      case "unknown":
        return $_("settings.install_kind_unknown");
    }
  }

  function onAccentInput(e: Event): void {
    const v = Number((e.currentTarget as HTMLInputElement).value);
    setAccentHue(Number.isFinite(v) ? v : null);
  }
  function resetAccent(): void {
    setAccentHue(null);
  }

  // The named gems; `gemFor` is null for a custom hue, which rings none of them.
  const selectedGem = $derived(gemFor($accentHue));

  /** A picked gem's edge, in its own colour rather than the accent's: the
   *  accent is the pumpkin while a special mode is on. */
  function gemEdge(hue: number | null): string {
    return `oklch(0.58 0.16 ${hue ?? DEFAULT_GEM_HUE} / 0.75)`;
  }

  // Interface scale. Engine zoom, so `onchange` would feel laggy, `oninput`
  // zooms while dragging, and the slider rides its own zoom, which is odd for
  // a second and then obviously right.
  function onScaleInput(e: Event): void {
    const v = Number((e.currentTarget as HTMLInputElement).value);
    if (Number.isFinite(v)) setUiScale(v / 100);
  }

  // ---- typing the scale
  // The number next to the slider is editable, and what you type is **not**
  // applied keystroke by keystroke: typing "120" would zoom to 1 %, then 12 %,
  // and the whole interface would jump twice under your hands before you got to
  // the number you wanted. It lands on Enter, on leaving the field, or three
  // seconds after you stop typing.
  const SCALE_COMMIT_DELAY = 3000;
  let scaleDraft = $state<string | null>(null);
  let scaleTimer: ReturnType<typeof setTimeout> | null = null;
  const scaleShown = $derived(
    scaleDraft ?? String(Math.round($uiScale * 100)),
  );

  function commitScale(): void {
    if (scaleTimer) {
      clearTimeout(scaleTimer);
      scaleTimer = null;
    }
    const raw = scaleDraft;
    scaleDraft = null;
    if (raw === null) return;
    const n = Number(raw.replace(/[^\d]/g, ""));
    if (!Number.isFinite(n) || n <= 0) return;
    const pct = Math.min(
      Math.round(MAX_SCALE * 100),
      Math.max(Math.round(MIN_SCALE * 100), Math.round(n)),
    );
    setUiScale(pct / 100);
  }

  function onScaleType(e: Event): void {
    scaleDraft = (e.currentTarget as HTMLInputElement).value;
    if (scaleTimer) clearTimeout(scaleTimer);
    scaleTimer = setTimeout(commitScale, SCALE_COMMIT_DELAY);
  }

  function onScaleKey(e: KeyboardEvent): void {
    if (e.key === "Enter") {
      e.preventDefault();
      commitScale();
      (e.currentTarget as HTMLInputElement).blur();
    } else if (e.key === "Escape") {
      if (scaleTimer) clearTimeout(scaleTimer);
      scaleTimer = null;
      scaleDraft = null;
      (e.currentTarget as HTMLInputElement).blur();
    }
  }

  // ---- capturing the overlay's shortcut
  //
  // It listens in the capture phase so the combination activates nothing on the
  // page while it is being assigned. It is only accepted with at least one
  // modifier: a global single-key shortcut would eat that key in EVERY
  // application, which is a very fast way to break somebody's keyboard.
  let capturingHotkey = $state(false);

  const MODS: [string, string][] = [
    ["ctrlKey", "Ctrl"],
    ["altKey", "Alt"],
    ["shiftKey", "Shift"],
    ["metaKey", "Super"],
  ];

  function accelFrom(e: KeyboardEvent): string | null {
    const parts = MODS.filter(([k]) => e[k as keyof KeyboardEvent]).map(
      ([, name]) => name,
    );
    if (parts.length === 0) return null;
    const code = e.code;
    let key: string | null = null;
    if (/^Key[A-Z]$/.test(code)) key = code.slice(3);
    else if (/^Digit[0-9]$/.test(code)) key = code.slice(5);
    else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) key = code;
    else if (code === "Space") key = "Space";
    if (!key) return null;
    return [...parts, key].join("+");
  }

  function onHotkeyDown(e: KeyboardEvent) {
    if (!capturingHotkey) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape") {
      capturingHotkey = false;
      return;
    }
    const accel = accelFrom(e);
    if (!accel) return; // aún sólo modificadores: se sigue esperando
    capturingHotkey = false;
    setOverlayHotkey(accel);
  }

  $effect(() => {
    if (!capturingHotkey) return;
    window.addEventListener("keydown", onHotkeyDown, true);
    return () => window.removeEventListener("keydown", onHotkeyDown, true);
  });

  // The single user-facing operating mode, derived from the internal flags.
  const syncMode = $derived(
    $prefs ? api.syncModeOf($prefs) : "backup_only",
  );

  async function commitSyncMode(mode: api.SyncMode) {
    if (!$prefs || mode === syncMode) return;
    saving = "sync_mode";
    try {
      const updated = await api.setSyncMode(mode);
      prefs.set(updated);
    } catch (e) {
      // Structured: "the service is too old for the manual mode" comes back
      // as a key with its own sentence.
      showError(e);
    } finally {
      saving = null;
    }
  }

  // User-blacklisted slugs from the Library page. Hydrated on mount; the
  // "Reactivar" button calls `unignoreDetectedGame` and re-fetches so the
  // list stays in step with disk state.
  let ignored = $state<string[]>([]);
  let ignoredBusy = $state<string | null>(null);

  async function refreshIgnored() {
    try {
      ignored = await api.listIgnoredSlugs();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  async function reactivateIgnored(slug: string) {
    ignoredBusy = slug;
    try {
      await api.unignoreDetectedGame(slug);
      await refreshIgnored();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      ignoredBusy = null;
    }
  }

  // Why the sync *service* isn't set to start at login, when it isn't. The
  // switch below registers two things, the app's launcher entry and the
  // service's own unit, and the second one can fail where the first can't:
  // an AppImage runs from a mount that's gone by the next login, and a machine
  // without systemd has nowhere to declare a unit. Saying so here is the whole
  // point: this used to be a line in the service's log, so the switch read "on"
  // while the sync only ever ran with the window open.
  let serviceAutostart = $state<api.ServiceAutostart | null>(null);

  async function refreshServiceAutostart() {
    try {
      serviceAutostart = await api.serviceAutostartState();
    } catch (e) {
      console.warn("serviceAutostartState failed:", e);
    }
  }

  /** The sentence for a login start that can't happen here. Only ever shown
   *  when the switch is on: with it off there's nothing to explain. */
  const serviceAutostartBlocked = $derived(
    serviceAutostart?.enabled && serviceAutostart?.unsupported
      ? serviceAutostart
      : null,
  );

  function serviceAutostartMessageKey(reason: api.ServiceAutostartBlock) {
    switch (reason) {
      case "no_stable_path":
        return "settings.service_autostart_no_stable_path";
      case "no_service_manager":
        return "settings.service_autostart_no_service_manager";
    }
  }

  // Catalog (Ludusavi) update state. We poll status once on mount and listen
  // for `catalog://update-progress` events while a refresh is in flight so
  // the button can show "Downloading…" / "Parsing…" / "Saving…" instead of a
  // mute spinner.
  let catalog = $state<api.CatalogStatus | null>(null);
  let updatingCatalog = $state(false);
  let catalogStage = $state<string>("");
  let unlistenCatalog: UnlistenFn | null = null;

  // Hidden diagnostics panel, only visible after 5 clicks on the sidebar
  // version. We re-poll every 2s while the page is open; the round-trip is
  // cheap (just locks a Mutex + a oneshot through the agent loop).
  let diagnosticsUnlocked = $state(false);
  let agentSlots = $state<api.AgentSlotStatus[]>([]);
  let diagnosticsTimer: ReturnType<typeof setInterval> | null = null;

  async function refreshAgentSlots() {
    try {
      agentSlots = await api.agentStatus();
    } catch (e) {
      console.warn("agentStatus failed:", e);
    }
  }

  function formatTimestamp(iso: string | null): string {
    if (!iso) return "—";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    const ageSecs = Math.max(0, Math.floor((Date.now() - d.getTime()) / 1000));
    if (ageSecs < 5) return $_("history.relative_just_now");
    if (ageSecs < 60)
      return $_("diagnostics.relative_seconds", { values: { count: ageSecs } });
    if (ageSecs < 3600)
      return $_("history.relative_minutes", {
        values: { count: Math.floor(ageSecs / 60) },
      });
    if (ageSecs < 86400)
      return $_("history.relative_hours", {
        values: { count: Math.floor(ageSecs / 3600) },
      });
    return $_("history.relative_days", {
      values: { count: Math.floor(ageSecs / 86400) },
    });
  }

  onMount(async () => {
    await hydratePrefs();
    // Re-sync autostart from the OS so the toggle reflects truth even if the
    // user removed the launcher entry manually.
    try {
      const real = await api.isAutostartEnabled();
      const current = $prefs;
      if (current && current.autostart !== real) {
        await updatePrefs({ autostart: real });
      }
    } catch (e) {
      console.warn("isAutostartEnabled probe failed:", e);
    }
    await refreshServiceAutostart();
    try {
      titlebarToggleable = (await api.windowTitlebar()).toggleable;
    } catch (e) {
      // Nothing to offer is the right answer when we can't ask.
      console.warn("windowTitlebar failed:", e);
    }
    try {
      appAutostart = await api.appAutostartAvailable();
    } catch (e) {
      console.warn("appAutostartAvailable failed:", e);
    }
    try {
      installChannel = await api.appInstallChannel();
    } catch (e) {
      console.warn("appInstallChannel failed:", e);
    }
    try {
      catalog = await api.catalogStatus();
    } catch (e) {
      console.warn("catalogStatus failed:", e);
    }
    unlistenCatalog = await listen<string>("catalog://update-progress", (ev) => {
      catalogStage = ev.payload;
    });

    await refreshIgnored();

    diagnosticsUnlocked =
      sessionStorage.getItem("hoard-diagnostics-unlocked") === "1";
    if (diagnosticsUnlocked) {
      await refreshAgentSlots();
      diagnosticsTimer = setInterval(refreshAgentSlots, 2000);
    }

    // If we don't have a cached update report yet (user opened Settings
    // before the boot-time probe finished, or before the 30-min poller
    // ran), fire one now so the Server panel can show the version + any
    // pending upgrade without forcing a manual click. Also when the cached one
    // has no server half while there is a server: the boot probe ran before the
    // onboarding signed in, and the version line said "Loading…" for good.
    if ($lastReport == null || ($lastReport.server == null && $auth.user)) {
      checkForUpdates().catch((e) =>
        console.warn("Settings update probe failed:", e),
      );
    }
  });

  onDestroy(() => {
    unlistenCatalog?.();
    if (diagnosticsTimer) clearInterval(diagnosticsTimer);
  });

  // Hoard-server panel. Shown for self-hosted sessions (local or public-DNS
  // boxes) but hidden when connected to the managed Hoard Cloud: the cloud
  // upgrades itself and has no `/v1/admin/upgrade` route, so the button there
  // only ever returned "HTTP 404 Not Found". `is_cloud_server` is classified
  // by Rust on login (see commands/auth.rs::classify_cloud).
  const serverUpdate = $derived($lastReport?.server ?? null);
  const showServerCard = $derived(
    $auth.user != null && $auth.user.is_cloud_server !== true,
  );
  // The remote-upgrade button asks the server to upgrade *itself* over HTTP
  // (ADR 0017), so it works from any OS and whether the server is local or on
  // another box. The only requirement is an admin token, the server rejects
  // the request otherwise. Non-admins fall back to copying the shell command.
  const canInAppUpgrade = $derived(
    $auth.user?.is_admin === true && $auth.user?.is_cloud_server !== true,
  );
  let refreshingServer = $state(false);
  let upgradingServer = $state(false);
  let copyingUpgrade = $state(false);

  async function handleServerRefresh() {
    refreshingServer = true;
    try {
      await checkForUpdates();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      refreshingServer = false;
    }
  }

  /**
   * Admin: ask the self-hosted server to upgrade itself over HTTP (ADR 0017).
   * The Rust command POSTs `/v1/admin/upgrade` and then polls `/v1/health`
   * until the version flips. `confirmed` means it came back on the new
   * version; `scheduled` means the request was accepted but we couldn't
   * confirm the restart before the poll window closed (still likely fine).
   */
  async function handleServerRemoteUpgrade() {
    if (upgradingServer) return;
    upgradingServer = true;
    try {
      const outcome = await triggerServerUpgrade();
      if (outcome.kind === "confirmed") {
        toastSuccess(
          $_("settings.server_remote_upgrade_confirmed", {
            values: { version: outcome.version },
          }),
        );
      } else {
        toastInfo($_("settings.server_remote_upgrade_scheduled"));
      }
      // Re-probe so the version line updates without forcing a manual click.
      checkForUpdates().catch((e) =>
        console.warn("post-upgrade probe failed:", e),
      );
    } catch (e) {
      // The command fails with a structured AppError (i18n keys), surface it
      // through the global error dialog so the user sees the actual reason
      // (not logged in, forbidden, unreachable…) rather than a raw string.
      showError(e);
    } finally {
      upgradingServer = false;
    }
  }

  /**
   * Remote server (or any non-Linux client): copy the command to the
   * clipboard so the user can paste it over SSH on the server host.
   */
  async function handleServerCopyCommand() {
    if (copyingUpgrade) return;
    copyingUpgrade = true;
    try {
      try {
        await navigator.clipboard.writeText("sudo hoard-server upgrade");
        toastSuccess($_("settings.server_command_copied"));
      } catch {
        toastInfo($_("settings.server_command_manual"));
      }
    } finally {
      copyingUpgrade = false;
    }
  }

  async function handleCatalogUpdate() {
    updatingCatalog = true;
    catalogStage = "downloading";
    try {
      const result = await api.updateCatalog();
      catalog = {
        games: result.games,
        has_runtime_override: true,
        updated_at: result.updated_at,
      };
      toastSuccess(
        $_("settings.catalog_updated_toast", {
          values: { count: $fmtNumber(result.games) },
        }),
      );
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      updatingCatalog = false;
      catalogStage = "";
    }
  }

  function formatRelative(epochSecs: number | null): string {
    if (!epochSecs) return $_("settings.catalog_using_bundled");
    const ageSecs = Math.max(0, Math.floor(Date.now() / 1000) - epochSecs);
    if (ageSecs < 60) return $_("settings.catalog_updated_just_now");
    if (ageSecs < 3600)
      return $_("settings.catalog_updated_minutes", {
        values: { count: Math.floor(ageSecs / 60) },
      });
    if (ageSecs < 86400)
      return $_("settings.catalog_updated_hours", {
        values: { count: Math.floor(ageSecs / 3600) },
      });
    const days = Math.floor(ageSecs / 86400);
    return days === 1
      ? $_("settings.catalog_updated_one_day")
      : $_("settings.catalog_updated_days", { values: { count: days } });
  }

  function stageLabel(stage: string): string {
    switch (stage) {
      case "downloading":
        return $_("settings.catalog_stage_downloading");
      case "parsing":
        return $_("settings.catalog_stage_parsing");
      case "saving":
        return $_("settings.catalog_stage_saving");
      case "done":
        return $_("settings.catalog_stage_done");
      default:
        return $_("settings.catalog_stage_working");
    }
  }

  /** Rows the service owns: the CLI and the Decky plugin move them too, so they
   *  go to it one by one instead of through the whole-file save below. */
  const NOTIFICATION_SWITCHES: Partial<
    Record<keyof api.Prefs, api.NotificationSwitch>
  > = {
    notify_on_success: "backup_success",
    notify_on_failure: "backup_problems",
    notify_on_restore_success: "restore_success",
    notify_on_restore_failure: "restore_problems",
    notify_on_game_activity: "game_activity",
    notify_on_update: "updates",
  };

  /** Self-hosted: the largest catalogue folder automatic mode tracks on its
   *  own, shown in GB, stored in MB (`Prefs::auto_track_max_folder_mb`). */
  const autoTrackCapGb = $derived(
    Math.round((($prefs?.auto_track_max_folder_mb ?? 3072) / 1024) * 10) / 10,
  );

  async function saveAutoTrackCap(gb: number) {
    if (!Number.isFinite(gb) || gb <= 0) return;
    saving = "auto_track_max_folder_mb";
    try {
      await updatePrefs({ auto_track_max_folder_mb: Math.round(Math.min(gb, 1024) * 1024) });
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      saving = null;
    }
  }

  async function toggle(field: keyof api.Prefs, value: boolean) {
    if (!$prefs) return;
    saving = field;
    try {
      const notification = NOTIFICATION_SWITCHES[field];
      if (notification) {
        await api.setNotificationSwitch(notification, value);
        await hydratePrefs();
      } else if (field === "autostart") {
        const actual = await api.setAutostart(value);
        if (actual !== value) {
          toastError($_("settings.autostart_rejected"));
        }
        await hydratePrefs();
        // The app's launcher entry and the sync service are two registrations,
        // and the second one can fail on its own (an AppImage with nowhere
        // stable to run from). `set_autostart` waits for it, so by now the
        // outcome is there to read.
        await refreshServiceAutostart();
      } else {
        await updatePrefs({ [field]: value });
        // Which bar a window wears is settled before it is shown, so the one
        // on screen keeps the one it opened with. Saying nothing here would
        // read as a switch that does nothing.
        if (field === "system_titlebar") {
          toastSuccess($_("settings.system_titlebar_restart"));
        }
      }
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      saving = null;
    }
  }

  /** The sync service's login start. Not a pref: it writes to the service
   *  manager, which is also where `hoard sync autostart` writes, so the answer
   *  is read back rather than assumed. */
  async function toggleServiceAutostart(value: boolean) {
    saving = "service_autostart" as keyof api.Prefs;
    try {
      serviceAutostart = await api.setServiceAutostart(value);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
      // The switch must not be left showing what we asked for when the service
      // manager refused it.
      await refreshServiceAutostart();
    } finally {
      saving = null;
    }
  }

  async function handleForgetServer() {
    signingOut = true;
    try {
      await signOut();
      // Reset the wizard + tour so forgetting drops the user back on the
      // welcome flow (instead of leaving them sitting in Settings), and the
      // tour replays when they connect to a server again.
      await clearOnboarding();
      await clearTourSeen();
      forgetModalOpen = false;
      toastSuccess($_("settings.forgotten_toast"));
      push("/onboarding/language");
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      signingOut = false;
    }
  }

  type Row = {
    field: keyof api.Prefs;
    label: string;
    description: string;
    icon: any;
    /** Paints the switch red while it is off. For the one setting whose "off"
     *  is not a neutral choice but a feature switched off: with Wrapple's
     *  telemetry down there is nothing to build the recap from, and a grey
     *  switch does not say that. */
    alarmWhenOff?: boolean;
  };

  // Rows are derived so they re-render when the active locale changes. Using
  // `$derived` instead of plain `const` keeps the labels reactive without
  // forcing a remount of the Settings page on language switch.
  // How the mode behaves while a game is open. Each save can answer for
  // itself in History; this is the default they fall back to.
  const modeRows: Row[] = $derived([
    {
      field: "backup_on_close",
      label: $_("settings.backup_on_close_label"),
      // The sandbox hides every process outside it; only what Steam and Lutris
      // write about their games gets through.
      description:
        installChannel?.kind === "flatpak"
          ? `${$_("settings.backup_on_close_desc")} ${$_("settings.backup_on_close_flatpak")}`
          : $_("settings.backup_on_close_desc"),
      icon: Gamepad2,
    },
  ]);

  const generalRows: Row[] = $derived([
    {
      field: "close_to_tray",
      label: $_(
        onMac ? "settings.close_to_tray_label_macos" : "settings.close_to_tray_label",
      ),
      description: $_(
        onMac ? "settings.close_to_tray_desc_macos" : "settings.close_to_tray_desc",
      ),
      icon: Minimize2,
    },
    // The escape hatch for a desktop that draws an undecorated window badly.
    // Hidden where it would change nothing, so the switch never lies.
    ...(titlebarToggleable
      ? [
          {
            field: "system_titlebar" as keyof api.Prefs,
            label: $_("settings.system_titlebar_label"),
            description: $_("settings.system_titlebar_desc"),
            icon: PanelTop,
          },
        ]
      : []),
  ]);

  const startupRows: Row[] = $derived(
    appAutostart
      ? [
          {
            field: "autostart",
            label: $_("settings.autostart_label"),
            description: $_("settings.autostart_desc"),
            icon: LogIn,
            anim: "pop",
          },
          {
            field: "start_minimised",
            label: $_("settings.start_minimised_label"),
            description: $_(
              onMac
                ? "settings.start_minimised_desc_macos"
                : "settings.start_minimised_desc",
            ),
            icon: Power,
            anim: "pop",
          },
        ]
      : [],
  );

  // Two switches, not one: the diagnostics telemetry promises in its own text that
  // it never sends game names, and playtime is game names by construction. Turning
  // Wrapple's off sends nothing, not even a notice that it is off, and its
  // description says what that costs.
  const privacyRows: Row[] = $derived([
    {
      field: "anonymous_telemetry",
      label: $_("settings.telemetry_label"),
      description: $_("settings.telemetry_desc"),
      icon: BarChart3,
    },
    {
      field: "wrapple_telemetry",
      label: $_("settings.wrapple_telemetry_label"),
      description: $_("settings.wrapple_telemetry_desc"),
      icon: Clock,
      alarmWhenOff: true,
    },
  ]);

  const notifyRows: Row[] = $derived([
    {
      field: "notify_on_success",
      label: $_("settings.notify_success_label"),
      description: $_("settings.notify_success_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
    {
      field: "notify_on_failure",
      label: $_("settings.notify_failure_label"),
      description: $_("settings.notify_failure_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
    {
      field: "notify_on_restore_success",
      label: $_("settings.notify_restore_success_label"),
      description: $_("settings.notify_restore_success_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
    {
      field: "notify_on_restore_failure",
      label: $_("settings.notify_restore_failure_label"),
      description: $_("settings.notify_restore_failure_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
    {
      field: "notify_on_game_activity",
      label: $_("settings.notify_game_label"),
      description: $_("settings.notify_game_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
    {
      field: "notify_on_update",
      label: $_("settings.notify_update_label"),
      description: $_("settings.notify_update_desc"),
      icon: BellRing,
      iconOff: BellOff,
      anim: "ring",
      animBothWays: true,
    },
  ]);

  // Cloud-only toggles. The old "Modo ahorro (solo subida)"
  // (`cloud_savings_mode`) toggle was removed from the UI (2026-07-04): it
  // confused more than it helped and the pref was never actually consumed by
  // the agent. The pref field is kept as dead code for possible future use,
  // see `Prefs.cloud_savings_mode`.
  const cloudRows: Row[] = $derived([
    {
      field: "live_activity_visible",
      label: $_("settings.live_activity_label"),
      description: $_("settings.live_activity_desc"),
      icon: Activity,
    },
  ]);

  async function handleLanguageChange(next: string) {
    try {
      await setLocale(next, "Settings");
      // `setLocale` already persists to prefs; refresh the local store so the
      // value sticks if the page is remounted.
      await hydratePrefs();
    } catch (err) {
      toastError(typeof err === "string" ? err : (err as Error).message);
    }
  }
</script>

<!-- In layers for the arrows (`spatialNav.ts`): each section one, its title
     with it, so the sections are what Up and Down pick between. -->
<div data-nav-page class="mx-auto max-w-3xl px-8 py-8">
  <header class="mb-6">
    <h1 class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] text-zinc-50">
      {$_("settings.title")}
    </h1>
    <p class="mt-2 text-sm text-zinc-400">{$_("settings.subtitle")}</p>
  </header>

  {#if !$prefs}
    <Card>
      <div class="shimmer py-12 text-center text-sm text-zinc-400">
        {$_("common.loading")}
      </div>
    </Card>
  {:else}
    <div class="space-y-6">
      <section data-nav-layer tabindex="-1" class="keep-emerald rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_mode")}
        </h2>
        <Card>
          <div class="space-y-2">
            {#each [{ mode: "manual", icon: Hand, title: $_("settings.mode_manual_title"), desc: $_("settings.mode_manual_desc") }, { mode: "backup_only", icon: HardDrive, title: $_("settings.mode_backup_title"), desc: $_("settings.mode_backup_desc") }, { mode: "full_sync", icon: DownloadCloud, title: $_("settings.mode_sync_title"), desc: $_("settings.mode_sync_desc") }] as opt (opt.mode)}
              <button
                type="button"
                disabled={saving === "sync_mode"}
                onclick={() => commitSyncMode(opt.mode as api.SyncMode)}
                class="anim-host flex w-full items-start gap-3 rounded-lg border p-3 text-left transition-colors disabled:opacity-60 {syncMode ===
                opt.mode
                  ? 'border-emerald-500/60 bg-emerald-500/10'
                  : 'border-white/[0.08] hover:bg-layer-hover'}"
              >
                <span
                  class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md {syncMode ===
                  opt.mode
                    ? 'bg-emerald-500/20 text-emerald-400'
                    : 'bg-zinc-800 text-zinc-400'}"
                >
                  <AnimIcon
                    icon={opt.icon}
                    on={syncMode === opt.mode}
                    kind="pop"
                    size={16}
                  />
                </span>
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="text-sm font-medium text-zinc-100"
                      >{opt.title}</span
                    >
                    {#if syncMode === opt.mode}
                      <span
                        class="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-emerald-400"
                        >{$_("settings.mode_active_badge")}</span
                      >
                    {/if}
                  </div>
                  <p class="mt-0.5 text-xs text-zinc-400">{opt.desc}</p>
                </div>
              </button>
            {/each}
          </div>
          <div class="mt-2 divide-y divide-white/[0.06] border-t border-white/[0.06]">
            {#each modeRows as row (row.field)}
              <SettingsRow
                {row}
                value={$prefs[row.field] as boolean}
                disabled={saving === row.field}
                onChange={(v) => toggle(row.field, v)}
              />
            {/each}
          </div>
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_general")}
        </h2>
        <Card>
          <div class="divide-y divide-white/[0.06]">
            {#each generalRows as row (row.field)}
              <SettingsRow
                {row}
                value={$prefs[row.field] as boolean}
                disabled={saving === row.field}
                onChange={(v) => toggle(row.field, v)}
              />
            {/each}
          </div>
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_account")}
        </h2>
        <Card>
          <button
            type="button"
            onclick={() => push("/account")}
            class="-mx-2 -my-1 flex w-[calc(100%+1rem)] items-center justify-between gap-3 rounded-md px-2 py-1 text-left transition-colors hover:bg-layer-hover"
          >
            <div class="flex min-w-0 flex-1 items-start gap-3">
              <Server size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium text-zinc-100">
                  {$_("settings.account_label")}
                </p>
                <p class="mt-0.5 text-xs text-zinc-500">
                  {#if $cloud.account}
                    <MaskedEmail email={$cloud.account.email} /> · {$_("settings.account_plan", {
                      values: { plan: planLabel($cloud.account.plan) },
                    })}
                  {:else}
                    {$_("settings.account_desc")}
                  {/if}
                </p>
              </div>
            </div>
            <ChevronRight size={16} class="shrink-0 text-zinc-500" data-anim="pop" />
          </button>
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_language")}
        </h2>
        <Card>
          <div class="flex items-start justify-between gap-4">
            <div class="flex min-w-0 flex-1 items-start gap-3">
              <Languages size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium text-zinc-100">
                  {$_("settings.language_label")}
                </p>
                <p class="mt-0.5 text-xs text-zinc-500">
                  {$_("settings.language_desc")}
                </p>
              </div>
            </div>
            <Select
              class="shrink-0"
              value={$locale ?? "en"}
              onchange={handleLanguageChange}
              aria-label={$_("settings.language_label")}
              options={supportedLocales.map((loc) => ({ value: loc.code, label: loc.label }))}
            />
          </div>
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_appearance")}
        </h2>
        <Card>
          <!-- Named gems, with the hue wheel always open under them: nobody
               thinks "I want 265 degrees", they think "I want it blue". Emerald
               is the `null` hue, the default gem, so picking it is what Reset
               used to be. -->
          <div>
            <div class="flex items-start gap-3">
              <Palette size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium text-zinc-100">
                  {$_("settings.accent_label")}
                </p>
                <p class="mt-0.5 text-xs text-zinc-500">
                  {$_("settings.accent_desc")}
                </p>
              </div>
            </div>
            <div class="mt-3 flex flex-wrap gap-1">
              {#each gems as g (g.id)}
                {@const active = selectedGem?.id === g.id}
                <!-- The stone itself, cut the way that gem is known for. Only
                     the edge answers the pointer; picked, it takes the stone's
                     colour. -->
                <button
                  type="button"
                  disabled={$specialActive}
                  onclick={() => setAccentHue(g.hue)}
                  aria-pressed={active}
                  class="flex w-[4.5rem] flex-col items-center gap-1.5 rounded-xl border pb-1.5 pt-2.5 transition-colors disabled:pointer-events-none disabled:opacity-40 {active
                    ? ''
                    : 'border-transparent hover:border-white/[0.14]'}"
                  style:border-color={active ? gemEdge(g.hue) : undefined}
                >
                  <GemIcon cut={cutFor(g.id)} hue={g.hue} size={34} />
                  <span
                    class="w-full truncate px-1 text-center text-[11px] {active
                      ? 'text-zinc-100'
                      : 'text-zinc-500'}"
                  >
                    {$_(g.labelKey)}
                  </span>
                </button>
              {/each}
            </div>
            <div class="mt-3 flex items-center gap-3">
              <input
                type="range"
                min="0"
                max="359"
                step="1"
                value={$accentHue ?? 160}
                oninput={onAccentInput}
                disabled={$specialActive}
                class="hue-slider min-w-0 flex-1 disabled:opacity-40"
                aria-label={$_("settings.accent_label")}
              />
              <button
                type="button"
                onclick={resetAccent}
                disabled={$specialActive}
                class="shrink-0 rounded-md border border-white/[0.08] px-2 py-1 text-xs text-zinc-400 transition-colors hover:bg-layer-hover hover:text-zinc-100 disabled:pointer-events-none disabled:opacity-40"
              >
                {$_("settings.accent_reset")}
              </button>
            </div>

            <!-- Special modes, a seasonal look worn over the gem. While one is on
                 the gems above are dimmed rather than live: a pick would show
                 nothing until the mode ends, and it used to end the mode. -->
            <div class="mt-4 flex items-start justify-between gap-4">
              <div class="flex min-w-0 flex-1 items-start gap-3">
                <Sparkles size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
                <div class="min-w-0 flex-1">
                  <p class="text-sm font-medium text-zinc-100">
                    {$_("settings.special_label")}
                  </p>
                  <p class="mt-0.5 text-xs text-zinc-500">
                    {$_("settings.special_desc")}
                  </p>
                </div>
              </div>
              <div class="flex shrink-0 items-center gap-3">
                <Select
                  value={$specialModeId}
                  onchange={(v) => setSpecialModeId(v as SpecialModeId)}
                  aria-label={$_("settings.special_label")}
                  options={specialModes.map((m) => ({ value: m.id, label: $_(m.labelKey) }))}
                />
                <label class="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center">
                  <input
                    type="checkbox"
                    class="peer sr-only"
                    checked={$specialActive}
                    onchange={(e) =>
                      setSpecialChoice((e.currentTarget as HTMLInputElement).checked ? "on" : "off")}
                    aria-label={$_("settings.special_label")}
                  />
                  <span
                    class="absolute inset-0 rounded-full bg-zinc-700 transition-colors peer-checked:bg-emerald-600/90"
                  ></span>
                  <span
                    class="absolute left-0.5 top-0.5 h-4 w-4 rounded-full bg-zinc-100 shadow transition-transform peer-checked:translate-x-4"
                  ></span>
                </label>
              </div>
            </div>
          </div>

          <!-- Interface scale. This is the engine's own zoom, not a CSS trick:
               the app has ~130 hard-coded pixel sizes and icons sized by
               number, and none of those would move for a font-size hack. Also
               bound to Ctrl+wheel and Ctrl +/-/0 app-wide, which is the first
               thing anyone tries. -->
          <div class="mt-4 flex items-center gap-3 border-t border-white/[0.08] pt-4">
            <ZoomIn size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
            <div class="min-w-0 flex-1">
              <p class="text-sm font-medium text-zinc-100">
                {$_("settings.scale_label")}
              </p>
              <p class="mt-0.5 text-xs text-zinc-500">
                {$_("settings.scale_desc")}
              </p>
            </div>
            <input
              type="range"
              min={Math.round(MIN_SCALE * 100)}
              max={Math.round(MAX_SCALE * 100)}
              step="5"
              value={Math.round($uiScale * 100)}
              oninput={onScaleInput}
              class="scale-slider w-40 shrink-0"
              aria-label={$_("settings.scale_label")}
              aria-valuetext="{Math.round($uiScale * 100)}%"
            />
            <span
              class="flex shrink-0 items-center gap-0.5 rounded-md border border-white/[0.08] bg-white/[0.03] px-1.5 py-1 text-xs text-zinc-400 transition-colors focus-within:border-emerald-500/60 focus-within:ring-2 focus-within:ring-emerald-500/25"
            >
              <input
                type="text"
                inputmode="numeric"
                value={scaleShown}
                oninput={onScaleType}
                onkeydown={onScaleKey}
                onblur={commitScale}
                aria-label={$_("settings.scale_label")}
                class="field-inner w-8 bg-transparent text-right tabular-nums outline-none"
              />
              <span class="text-zinc-500">%</span>
            </span>
            <button
              type="button"
              onclick={resetUiScale}
              class="shrink-0 rounded-md border border-white/[0.08] px-2 py-1 text-xs text-zinc-400 transition-colors hover:bg-layer-hover hover:text-zinc-100"
            >
              {$_("settings.scale_reset")}
            </button>
          </div>

        </Card>
      </section>

      <!-- ── Overlay sobre el juego ─────────────────────────────────── -->
      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_overlay")}
        </h2>
        <Card>
          <div class="flex items-start gap-3">
            <Gamepad2 size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
            <div class="min-w-0 flex-1">
              <p class="text-sm font-medium text-zinc-100">
                {$_("settings.overlay_label")}
              </p>
              <p class="mt-0.5 text-xs leading-relaxed text-zinc-500">
                {$_("settings.overlay_desc")}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={$overlayEnabled}
              aria-label={$_("settings.overlay_label")}
              onclick={() => setOverlayEnabled(!$overlayEnabled)}
              class="mt-0.5 flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 transition-colors {$overlayEnabled
                ? 'bg-emerald-600'
                : 'bg-zinc-700'}"
            >
              <span
                class="h-5 w-5 rounded-full bg-white transition-transform {$overlayEnabled
                  ? 'translate-x-5'
                  : ''}"
              ></span>
            </button>
          </div>

          {#if $overlayEnabled}
            <div class="mt-4 flex items-center gap-3 border-t border-white/[0.08] pt-4">
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium text-zinc-100">
                  {$_("settings.overlay_hotkey_label")}
                </p>
                <p class="mt-0.5 text-xs text-zinc-500">
                  {$_("settings.overlay_hotkey_desc")}
                </p>
              </div>
              <button
                type="button"
                onclick={() => (capturingHotkey = true)}
                class="w-56 shrink-0 rounded-md border px-3 py-1.5 text-xs transition-colors {capturingHotkey
                  ? 'animate-pulse border-emerald-500 bg-emerald-600/20 text-emerald-200'
                  : 'border-white/[0.08] text-zinc-200 hover:bg-layer-hover'}"
              >
                {capturingHotkey
                  ? $_("settings.overlay_hotkey_capture")
                  : $overlayHotkey}
              </button>
              {#if $overlayHotkey !== DEFAULT_HOTKEY && !capturingHotkey}
                <button
                  type="button"
                  onclick={() => setOverlayHotkey(DEFAULT_HOTKEY)}
                  class="shrink-0 rounded-md border border-white/[0.08] px-2 py-1 text-xs text-zinc-400 hover:bg-layer-hover hover:text-zinc-100"
                  >{$_("settings.overlay_hotkey_reset")}</button
                >
              {/if}
            </div>
          {/if}
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_startup")}
        </h2>
        <Card>
          <div class="divide-y divide-white/[0.06]">
            {#each startupRows as row (row.field)}
              <SettingsRow
                {row}
                value={$prefs[row.field] as boolean}
                disabled={saving === row.field}
                onChange={(v) => toggle(row.field, v)}
              />
            {/each}
            <SettingsRow
              row={{
                field: "service_autostart",
                label: $_("settings.service_autostart_label"),
                description: $_("settings.service_autostart_desc"),
                icon: RefreshCw,
                anim: "spin",
              }}
              value={serviceAutostart?.enabled ?? false}
              disabled={saving === ("service_autostart" as keyof api.Prefs)}
              onChange={toggleServiceAutostart}
            />
          </div>
          {#if serviceAutostartBlocked}
            <div
              class="border-t border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-200"
            >
              <p>
                {$_(
                  serviceAutostartMessageKey(
                    serviceAutostartBlocked.unsupported!,
                  ),
                )}
              </p>
              {#if serviceAutostartBlocked.detail}
                <p class="mt-1 break-words text-xs text-amber-200/70">
                  {serviceAutostartBlocked.detail}
                </p>
              {/if}
            </div>
          {/if}
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_notifications")}
        </h2>
        <Card>
          <div class="divide-y divide-white/[0.06]">
            {#each notifyRows as row (row.field)}
              <SettingsRow
                {row}
                value={$prefs[row.field] as boolean}
                disabled={saving === row.field}
                onChange={(v) => toggle(row.field, v)}
              />
            {/each}
          </div>
        </Card>
      </section>

      <!--
        Cloud-only settings section. Shown only when signed in to Hoard Cloud.
        (The former "Modo ahorro (solo subida)" toggle was removed on
        2026-07-04 — it was confusing and never wired to the agent.)
      -->
      {#if $cloud.account}
        <section data-nav-layer tabindex="-1" class="rounded-xl">
          <h2
            class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
          >
            {$_("settings.section_cloud")}
          </h2>
          <Card>
            <div class="divide-y divide-white/[0.06]">
              {#each cloudRows as row (row.field)}
                <SettingsRow
                  {row}
                  value={$prefs[row.field] as boolean}
                  disabled={saving === row.field}
                  onChange={(v) => toggle(row.field, v)}
                />
              {/each}
            </div>
          </Card>
        </section>
      {/if}

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_privacy")}
        </h2>
        <Card>
          <div class="divide-y divide-white/[0.06]">
            {#each privacyRows as row (row.field)}
              <SettingsRow
                {row}
                value={$prefs[row.field] as boolean}
                disabled={saving === row.field}
                onChange={(v) => toggle(row.field, v)}
              />
            {/each}
          </div>
        </Card>
      </section>

      <!-- Self-hosted session card. Hidden entirely for cloud-only users:
           showing "Sin sesión" next to a dead sign-out button was confusing
           ("habla de servidor local, pero yo tengo la nube"). The cloud
           account lives in its own section above. -->
      {#if $auth.user}
        <section data-nav-layer tabindex="-1" class="rounded-xl">
          <h2
            class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
          >
            {$_("settings.section_selfhost")}
          </h2>
          <Card>
            <div class="flex items-start justify-between gap-4">
              <div class="min-w-0 flex-1">
                <p class="text-sm text-zinc-100">
                  {$_("settings.signed_in_as")}
                  <span class="font-medium">{$auth.user.username}</span>
                </p>
                <p class="mt-1 truncate text-xs text-zinc-500">
                  {$auth.user.server_url}
                </p>
              </div>
              <Button
                variant="danger"
                onclick={() => (forgetModalOpen = true)}
                loading={signingOut}
              >
                <LogOut size={14} />
                {$_("settings.forget_server")}
              </Button>
            </div>
            <p class="mt-3 text-xs leading-relaxed text-zinc-500">
              {$_("settings.forget_server_desc")}
            </p>
            <div class="mt-4 flex items-start justify-between gap-4 border-t border-white/[0.06] pt-4">
              <div class="min-w-0 flex-1">
                <label for="auto-track-cap" class="text-sm text-zinc-100">
                  {$_("settings.auto_track_cap_title")}
                </label>
                <p class="mt-1 text-xs leading-relaxed text-zinc-500">
                  {$_("settings.auto_track_cap_desc")}
                </p>
              </div>
              <div class="flex shrink-0 items-center gap-2 text-sm text-zinc-300">
                <input
                  id="auto-track-cap"
                  type="number"
                  min="0.5"
                  max="1024"
                  step="0.5"
                  value={autoTrackCapGb}
                  disabled={saving === "auto_track_max_folder_mb"}
                  onchange={(e) => saveAutoTrackCap(e.currentTarget.valueAsNumber)}
                  class="block w-20 rounded-md border border-zinc-700 bg-layer-2 px-2.5 py-1.5 text-right text-sm text-zinc-100 outline-none transition-colors focus:border-[var(--color-accent)] focus:ring-1 focus:ring-[var(--color-accent)]"
                />
                {$_("settings.auto_track_cap_unit")}
              </div>
            </div>
          </Card>
        </section>
      {/if}

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_catalog")}
        </h2>
        <Card>
          <div class="flex items-start justify-between gap-4">
            <div class="flex min-w-0 flex-1 items-start gap-3">
              <Database size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
              <div class="min-w-0 flex-1">
                <p class="text-sm text-zinc-100">
                  {#if catalog}
                    {$_("settings.catalog_games", {
                      values: { count: $fmtNumber(catalog.games) },
                    })}
                    <span class="text-zinc-500">·</span>
                    <span class="text-zinc-400">
                      {catalog.has_runtime_override
                        ? formatRelative(catalog.updated_at)
                        : $_("settings.catalog_using_bundled")}
                    </span>
                  {:else}
                    {$_("common.loading")}
                  {/if}
                </p>
                <p class="mt-1 text-xs text-zinc-500">
                  {$_("settings.catalog_desc")}
                </p>
                {#if updatingCatalog}
                  <p class="mt-2 text-xs text-zinc-400">
                    {stageLabel(catalogStage)}
                  </p>
                {/if}
              </div>
            </div>
            <Button
              variant="ghost"
              onclick={handleCatalogUpdate}
              loading={updatingCatalog}
              disabled={updatingCatalog}
            >
              <AnimIcon
                icon={RefreshCw}
                on={updatingCatalog}
                kind="spin"
                size={14}
              />
              {$_("settings.catalog_check")}
            </Button>
          </div>
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.ignored_section_title")}
        </h2>
        <Card class="!py-4">
          {#if ignored.length === 0}
            <p class="py-1 text-sm text-zinc-500">
              {$_("settings.ignored_empty")}
            </p>
          {:else}
            <ul class="divide-y divide-white/[0.06]">
              {#each ignored as slug (slug)}
                <li
                  class="flex items-center justify-between gap-3 py-2 first:pt-0 last:pb-0"
                >
                  <span class="truncate text-sm text-zinc-200" title={slug}>
                    {$customNames[slug] ?? titleFromSlug(slug)}
                  </span>
                  <Button
                    variant="ghost"
                    onclick={() => reactivateIgnored(slug)}
                    loading={ignoredBusy === slug}
                    disabled={ignoredBusy === slug}
                  >
                    {$_("settings.ignored_reactivate")}
                  </Button>
                </li>
              {/each}
            </ul>
          {/if}
        </Card>
      </section>

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_advanced")}
        </h2>
        <Card>
          <div class="divide-y divide-white/[0.06]">
            <button
              type="button"
              onclick={() => push("/logs")}
              class="-mx-6 -mt-6 {showServerCard
                ? 'rounded-t-[var(--radius-panel)]'
                : '-mb-6 rounded-[var(--radius-panel)]'} flex w-[calc(100%+3rem)] items-center justify-between gap-4 px-6 py-4 text-left transition-colors hover:bg-layer-hover"
            >
              <div class="flex items-start gap-3">
                <FileText size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
                <div>
                  <p class="text-sm font-medium text-zinc-100">
                    {$_("settings.view_logs_title")}
                  </p>
                  <p class="mt-0.5 text-xs text-zinc-500">
                    {$_("settings.view_logs_desc")}
                  </p>
                </div>
              </div>
              <ChevronRight size={16} class="shrink-0 text-zinc-500" data-anim="pop" />
            </button>

            {#if showServerCard}
              <!--
                Self-hosted server panel. Only renders when the user signed in
                against a private-network server (RFC1918 / localhost / .local);
                a future cloud-hosted Hoard won't expose this subsection because
                the upgrade is handled server-side.
              -->
              <div class="-mx-6 px-6 pb-2 pt-6">
                <div class="flex items-start gap-3">
                  <Server size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
                  <div class="min-w-0 flex-1">
                    <p class="text-sm font-medium text-zinc-100">
                      {$_("settings.server_section_title")}
                    </p>
                    <p class="mt-0.5 text-xs text-zinc-500">
                      {$_("settings.server_section_desc")}
                    </p>

                    <dl
                      class="mt-3 grid grid-cols-[max-content,1fr] gap-x-3 gap-y-1 text-xs"
                    >
                      <dt class="text-zinc-500">
                        {$_("settings.server_url_label")}
                      </dt>
                      <dd class="truncate font-mono text-zinc-300">
                        {$auth.user?.server_url ?? "—"}
                      </dd>
                      <dt class="text-zinc-500">
                        {$_("settings.server_version_label")}
                      </dt>
                      <dd class="text-zinc-300">
                        {#if serverUpdate}
                          v{serverUpdate.current}
                          {#if serverUpdate.available && serverUpdate.latest}
                            <span class="text-amber-300">
                              → v{serverUpdate.latest}
                            </span>
                          {/if}
                        {:else}
                          {$_("common.loading")}
                        {/if}
                      </dd>
                    </dl>

                    {#if serverUpdate?.available}
                      <p class="mt-3 text-xs text-amber-300">
                        {$_("settings.server_update_available", {
                          values: { latest: serverUpdate.latest ?? "?" },
                        })}
                      </p>
                      {#if canInAppUpgrade}
                        <!--
                          Admin: trigger the upgrade remotely over HTTP. The
                          server upgrades itself and restarts; we show the
                          shell command underneath as a subtle hint for users
                          who'd rather run it on the box themselves.
                        -->
                        <p class="mt-2 text-xs text-zinc-500">
                          {$_("settings.server_remote_upgrade_hint")}
                        </p>
                        <div class="mt-3 flex flex-wrap gap-2">
                          <Button
                            variant="primary"
                            onclick={handleServerRemoteUpgrade}
                            loading={upgradingServer}
                            disabled={upgradingServer}
                          >
                            <ServerCog size={14} />
                            {$_("settings.server_upgrade_button")}
                          </Button>
                          <Button
                            variant="ghost"
                            onclick={handleServerRefresh}
                            loading={refreshingServer}
                            disabled={refreshingServer || upgradingServer}
                          >
                            <RefreshCw size={14} />
                            {$_("settings.server_recheck")}
                          </Button>
                        </div>
                      {:else}
                        <pre
                          class="mt-2 overflow-x-auto rounded-md border border-zinc-800 bg-zinc-950 px-3 py-2 font-mono text-xs text-emerald-300">sudo hoard-server upgrade</pre>
                        <div class="mt-3 flex flex-wrap gap-2">
                          <Button
                            variant="primary"
                            onclick={handleServerCopyCommand}
                            loading={copyingUpgrade}
                            disabled={copyingUpgrade}
                          >
                            <ServerCog size={14} />
                            {$_("settings.server_copy_command")}
                          </Button>
                          <Button
                            variant="ghost"
                            onclick={handleServerRefresh}
                            loading={refreshingServer}
                            disabled={refreshingServer}
                          >
                            <RefreshCw size={14} />
                            {$_("settings.server_recheck")}
                          </Button>
                        </div>
                      {/if}
                    {:else if serverUpdate && !serverUpdate.error}
                      <p class="mt-3 text-xs text-emerald-300">
                        {$_("settings.server_up_to_date")}
                      </p>
                      <div class="mt-3">
                        <Button
                          variant="ghost"
                          onclick={handleServerRefresh}
                          loading={refreshingServer}
                          disabled={refreshingServer}
                        >
                          <RefreshCw size={14} />
                          {$_("settings.server_recheck")}
                        </Button>
                      </div>
                    {:else if serverUpdate?.error}
                      <p class="mt-3 text-xs text-red-400">
                        {$_("settings.server_probe_failed")}
                      </p>
                      <div class="mt-3">
                        <Button
                          variant="ghost"
                          onclick={handleServerRefresh}
                          loading={refreshingServer}
                          disabled={refreshingServer}
                        >
                          <RefreshCw size={14} />
                          {$_("settings.server_recheck")}
                        </Button>
                      </div>
                    {/if}
                  </div>
                </div>
              </div>
            {/if}
          </div>
        </Card>
      </section>

      {#if diagnosticsUnlocked}
        <section data-nav-layer tabindex="-1" class="rounded-xl">
          <h2
            class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
          >
            {$_("diagnostics.section_title")}
          </h2>

          <Card>
            <button
              type="button"
              onclick={() => push("/diagnostics")}
              class="-m-4 flex w-[calc(100%+2rem)] items-center justify-between gap-3 rounded-lg p-4 text-left transition-colors hover:bg-layer-hover"
            >
              <span class="flex items-start gap-3">
                <Activity size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
                <span class="min-w-0">
                  <span class="block text-sm font-medium text-zinc-100">
                    {$_("diagnostics.title")}
                  </span>
                  <span class="mt-0.5 block text-xs text-zinc-500">
                    {$_("diagnostics.no_trace")}
                  </span>
                </span>
              </span>
              <ChevronRight size={16} class="shrink-0 text-zinc-500" data-anim="pop" />
            </button>
          </Card>

          <Card>
            <div class="flex items-start gap-3">
              <Activity size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium text-zinc-100">
                  {$_("diagnostics.heading")}
                </p>
                <p class="mt-0.5 text-xs text-zinc-500">
                  {$_("diagnostics.subtitle")}
                </p>

                {#if agentSlots.length === 0}
                  <p class="mt-4 text-xs text-zinc-500">
                    {$_("diagnostics.agent_stopped")}
                  </p>
                {:else}
                  <ul class="mt-4 space-y-3">
                    {#each agentSlots as slot (slot.save_id)}
                      <li
                        class="rounded-md border border-zinc-800 bg-layer-2 p-3 text-xs"
                      >
                        <div class="flex items-center justify-between gap-2">
                          <span class="truncate font-medium text-zinc-100">
                            {slot.display_name}
                          </span>
                          <span class="flex shrink-0 items-center gap-1.5">
                            {#if slot.watcher_armed}
                              <span
                                class="rounded border border-emerald-500/40 bg-emerald-500/10 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300"
                                >{$_("diagnostics.watcher_armed")}</span
                              >
                            {:else}
                              <span
                                class="rounded border border-amber-500/40 bg-amber-500/10 px-1.5 py-0.5 text-[10px] font-medium text-amber-300"
                                >{$_("diagnostics.watcher_off")}</span
                              >
                            {/if}
                            {#if slot.process_running}
                              <span
                                class="rounded border border-sky-500/40 bg-sky-500/10 px-1.5 py-0.5 text-[10px] font-medium text-sky-300"
                                >{$_("diagnostics.process_running")}</span
                              >
                            {/if}
                          </span>
                        </div>
                        <p class="mt-1 truncate text-[11px] text-zinc-500" title={slot.path}>
                          {slot.path}
                        </p>
                        <dl
                          class="mt-2 grid grid-cols-2 gap-x-3 gap-y-1 text-[11px]"
                        >
                          <dt class="text-zinc-500">
                            {$_("diagnostics.last_fs_event")}
                          </dt>
                          <dd class="text-zinc-300">
                            {formatTimestamp(slot.last_fs_event_at)}
                          </dd>
                          <dt class="text-zinc-500">
                            {$_("diagnostics.next_backup")}
                          </dt>
                          <dd class="text-zinc-300">
                            {formatTimestamp(slot.next_scheduled_backup_at)}
                          </dd>
                        </dl>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </div>
            </div>
          </Card>
        </section>
      {/if}

      <section data-nav-layer tabindex="-1" class="rounded-xl">
        <h2
          class="mb-2 text-xs font-semibold uppercase tracking-wider text-zinc-500"
        >
          {$_("settings.section_about")}
        </h2>
        <Card>
          <div class="flex items-start gap-3 text-sm text-zinc-300">
            <Info size={16} class="mt-0.5 shrink-0 text-zinc-500" data-anim="pop" />
            <div>
              <p>
                <!-- The self-hosted copy talks about your server; on Cloud it
                     would be telling a Cloud user something untrue. -->
                {$_($cloud.account ? "settings.about_cloud_line_1" : "settings.about_line_1", {
                  values: { version: APP_VERSION },
                })}
              </p>
              <p class="mt-1 text-xs text-zinc-500">
                {$_($cloud.account ? "settings.about_cloud_line_2" : "settings.about_line_2")}
              </p>
              <!-- Attribution for the save-path catalogue. CC BY-NC-SA 3.0
                   requires crediting the source wherever the data is used, and
                   the app is where it is actually used. -->
              <p class="mt-2 text-xs text-zinc-600">
                {$_("settings.about_catalog_credit")}
              </p>
              {#if installChannel}
                <p class="mt-2 text-xs text-zinc-500">
                  {$_("settings.about_install", {
                    values: { kind: installKindLabel(installChannel.kind) },
                  })}
                  <span class="break-all font-mono text-zinc-600">{installChannel.detail}</span>
                </p>
              {/if}
            </div>
          </div>
        </Card>
      </section>
    </div>
  {/if}
</div>

<Modal
  open={forgetModalOpen}
  title={$_("settings.forget_confirm_title")}
  dismissible={!signingOut}
  onClose={() => (forgetModalOpen = false)}
>
  <p class="text-sm leading-relaxed text-zinc-300">
    {$_("settings.forget_confirm_body", {
      values: { url: $auth.user?.server_url ?? "—" },
    })}
  </p>
  {#snippet footer()}
    <Button
      variant="secondary"
      onclick={() => (forgetModalOpen = false)}
      disabled={signingOut}
    >
      {$_("common.cancel")}
    </Button>
    <Button variant="danger" onclick={handleForgetServer} loading={signingOut}>
      <LogOut size={14} />
      {$_("settings.forget_confirm_cta")}
    </Button>
  {/snippet}
</Modal>

<!--
  The actual row UI lives in `lib/components/SettingsRow.svelte`. Keeping it
  as its own component makes it reusable from future Settings sub-pages and
  keeps this file focused on the page composition.
-->
