<script lang="ts">
  /** Saves: Sync, Detection and Versions. */
  import { onDestroy, onMount, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { _ } from "svelte-i18n";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { DownloadCloud, FolderMinus, FolderSearch, Hand, HardDrive, Plus, ScanSearch, Search } from "@lucide/svelte";
  import ScanFolderModal, { type ScanTarget } from "../../lib/components/ScanFolderModal.svelte";
  import ManualTrackModal from "../../lib/components/ManualTrackModal.svelte";
  import { showHiddenAgain } from "../collection/session";
  import * as api from "../../lib/api";
  import { auth } from "../../lib/stores/auth";
  import { showError } from "../../lib/stores/error_dialog";
  import { prefs, updatePrefs, writePrefs } from "../../lib/stores/prefs";
  import { toastError, toastInfo, toastSuccess } from "../../lib/stores/toasts";
  import { customNames, gameTitle } from "../../lib/stores/gameNames";
  import { fmtNumber } from "../../lib/utils/format";
  import { openGame } from "../collection/open";
  import VersionCaps from "../VersionCaps.svelte";
  import Stepper from "./Stepper.svelte";
  import Toggle from "./Toggle.svelte";
  import { errorText } from "./prefs";
  import { setSteamGames } from "./steamGames";
  import { glide } from "../glide";

  let { id }: { id: "sync" | "detection" | "versions" } = $props();

  let installChannel = $state<api.InstallChannel | null>(null);
  let serviceAutostart = $state<api.ServiceAutostart | null>(null);
  let catalog = $state<api.CatalogStatus | null>(null);
  let catalogStage = $state("");
  let updatingCatalog = $state(false);
  let ignored = $state<string[]>([]);
  let unignoring = $state<string | null>(null);
  let excluded = $state<string[]>([]);
  let excluding = $state(false);
  let unlisten: UnlistenFn | null = null;
  let unlistenScan: UnlistenFn | null = null;

  onMount(async () => {
    api.appInstallChannel().then((c) => (installChannel = c)).catch(() => {});
    api.serviceAutostartState().then((s) => (serviceAutostart = s)).catch(() => {});
    api.catalogStatus().then((c) => (catalog = c)).catch(() => {});
    api.listIgnoredSlugs().then((l) => (ignored = l)).catch(() => {});
    api.listExcludedPaths().then((l) => (excluded = l)).catch(() => {});
    unlisten = await listen<string>("catalog://update-progress", (ev) => (catalogStage = ev.payload));
    unlistenScan = await listen<api.ScanProgress>("library://scan-progress", (ev) => (progress = ev.payload));
  });
  onDestroy(() => {
    unlisten?.();
    unlistenScan?.();
  });
  // Sync, Detection and Versions are one component that stays mounted while
  // the list moves between them: Detection reads what was found each time it
  // opens, not only when Settings opened on it.
  $effect(() => {
    if (id === "detection") untrack(() => void loadFound());
  });

  // ---- sync

  const MODES: { mode: api.SyncMode; icon: typeof Hand; title: string; desc: string; tip: string }[] = [
    {
      mode: "manual",
      icon: Hand,
      title: "settings.mode_manual_title",
      desc: "settings.mode_manual_desc",
      tip: "tip.mode_manual",
    },
    {
      mode: "backup_only",
      icon: HardDrive,
      title: "settings.mode_backup_title",
      desc: "settings.mode_backup_desc",
      tip: "tip.mode_backup",
    },
    {
      mode: "full_sync",
      icon: DownloadCloud,
      title: "settings.mode_sync_title",
      desc: "settings.mode_sync_desc",
      tip: "tip.mode_sync",
    },
  ];
  // The chosen card lights when pressed, not after the service answers (see
  // `Toggle.svelte`); a refusal puts it back.
  let pendingMode = $state<api.SyncMode | null>(null);
  const syncMode = $derived(pendingMode ?? ($prefs ? api.syncModeOf($prefs) : "backup_only"));

  async function pickMode(mode: api.SyncMode) {
    if (!$prefs || mode === syncMode || pendingMode) return;
    pendingMode = mode;
    try {
      await writePrefs(() => api.setSyncMode(mode));
    } catch (e) {
      // "The service is too old for the manual mode" comes back as a key.
      showError(e);
    } finally {
      pendingMode = null;
    }
  }

  async function setServiceAutostart(on: boolean) {
    try {
      serviceAutostart = await api.setServiceAutostart(on);
    } catch (e) {
      toastError(errorText(e));
      // Never leave the switch showing what the service manager refused.
      serviceAutostart = await api.serviceAutostartState().catch(() => serviceAutostart);
    }
  }

  // An AppImage runs from a mount gone by the next login, and a machine without
  // systemd has nowhere to declare a unit: the switch can be on and the service
  // still not start. This says so, instead of a line in the service's log.
  const blocked = $derived(serviceAutostart?.enabled && serviceAutostart.unsupported ? serviceAutostart : null);
  const BLOCK_KEY: Record<api.ServiceAutostartBlock, string> = {
    no_stable_path: "settings.service_autostart_no_stable_path",
    no_service_manager: "settings.service_autostart_no_service_manager",
  };

  // ---- detection

  async function setAutomatic(on: boolean) {
    try {
      await writePrefs(() => api.setAutomaticMode(on));
      if (on) toastSuccess($_("automatic.toggled_on"));
      else toastInfo($_("automatic.toggled_off"));
    } catch (e) {
      showError(e);
    }
  }

  async function updateCatalog() {
    updatingCatalog = true;
    catalogStage = "downloading";
    try {
      const r = await api.updateCatalog();
      catalog = { games: r.games, has_runtime_override: true, updated_at: r.updated_at };
      toastSuccess($_("settings.catalog_updated_toast", { values: { count: $fmtNumber(r.games) } }));
    } catch (e) {
      toastError(errorText(e));
    } finally {
      updatingCatalog = false;
      catalogStage = "";
    }
  }

  function catalogAge(epochSecs: number | null): string {
    if (!epochSecs) return $_("settings.catalog_using_bundled");
    const age = Math.max(0, Math.floor(Date.now() / 1000) - epochSecs);
    if (age < 60) return $_("settings.catalog_updated_just_now");
    if (age < 3600) return $_("settings.catalog_updated_minutes", { values: { count: Math.floor(age / 60) } });
    if (age < 86400) return $_("settings.catalog_updated_hours", { values: { count: Math.floor(age / 3600) } });
    const days = Math.floor(age / 86400);
    return days === 1 ? $_("settings.catalog_updated_one_day") : $_("settings.catalog_updated_days", { values: { count: days } });
  }

  const STAGE_KEY: Record<string, string> = {
    downloading: "settings.catalog_stage_downloading",
    parsing: "settings.catalog_stage_parsing",
    saving: "settings.catalog_stage_saving",
    done: "settings.catalog_stage_done",
  };

  // Self-hosted only: the largest catalogue folder automatic mode tracks on
  // its own. Stored in MB (`Prefs::auto_track_max_folder_mb`), shown in GB.
  const selfHosted = $derived($auth.user != null && $auth.user.is_cloud_server !== true);
  const CAP_GB = [1, 2, 3, 5, 10, 20, 50, 100];
  const capGb = $derived(Math.round((($prefs?.auto_track_max_folder_mb ?? 3072) / 1024) * 10) / 10);
  async function setCap(gb: number) {
    try {
      await updatePrefs({ auto_track_max_folder_mb: Math.round(gb * 1024) });
    } catch (e) {
      toastError(errorText(e));
    }
  }

  // ---- the wait before a backup

  const WAITS = [3, 5, 10, 15];
  const wait = $derived($prefs?.backup_wait_secs ?? 5);
  // The CLI takes any number in between: the one it left is a stop too.
  const waits = $derived([...new Set([...WAITS, wait])].sort((a, b) => a - b));
  async function setWait(secs: number) {
    try {
      await updatePrefs({ backup_wait_secs: secs });
    } catch (e) {
      toastError(errorText(e));
    }
  }

  const STEAM_GAMES = [
    { keep: "steam", title: "console.steam_cloud_steam" },
    { keep: "both", title: "console.steam_cloud_both" },
  ] as const;

  // ---- finding games
  // What the Library's buttons did: scan again, scan where the periodic scan
  // does not look, scan one folder, or track by hand what no scan finds.

  let report = $state<api.DetectionReport | null>(null);
  let trackedSlugs = $state<ReadonlySet<string>>(new Set());
  let scanning = $state<"normal" | "deep" | null>(null);
  let progress = $state<api.ScanProgress | null>(null);
  let scanFolderOpen = $state(false);
  let manualOpen = $state(false);
  let scanFor = $state<ScanTarget | null>(null);

  async function loadFound() {
    const [r, t] = await Promise.allSettled([api.cachedDetection(), api.listTrackedSaves()]);
    if (r.status === "fulfilled") report = r.value;
    if (t.status === "fulfilled") trackedSlugs = new Set(t.value.map((s) => s.game_slug));
  }

  async function scan(deep: boolean) {
    if (scanning) return;
    scanning = deep ? "deep" : "normal";
    progress = null;
    // An explicit scan means "show me everything again": the games hidden
    // for this session come back.
    showHiddenAgain();
    try {
      report = deep ? await api.deepScanLibrary() : report ? await api.rescanLibrary() : await api.scanLibrary();
      toastSuccess($_("library.scan_toast", { values: { count: report.games.length } }));
    } catch (e) {
      toastError(errorText(e));
    } finally {
      scanning = null;
      progress = null;
    }
  }

  /** Installed games where detection found no save folder: the Library showed
   *  them with a way to look for it. */
  const noFolder = $derived(
    (report?.games ?? []).filter((g) => g.found_paths.length === 0 && !trackedSlugs.has(g.slug)),
  );

  function lookFor(g: api.DetectedGame) {
    scanFor = {
      slug: g.slug,
      display_name: $customNames[g.slug] ?? g.display_name,
      install_dir: g.install_dir ?? null,
      seed_path: null,
      steam_app_id: g.steam_app_id,
      no_paths: true,
    };
  }

  /** The folder found becomes the game's folder for detection, and the game
   *  then shows in the Collection with it, where tracking it asks what it has
   *  to ask (slots, a save in the cloud to join). */
  async function useFound(path: string) {
    const target = scanFor;
    if (!target) return;
    try {
      await api.setManualPath(target.slug, path);
      toastSuccess($_("library.manual_path_set", { values: { name: target.display_name } }));
      openGame(target.slug);
    } catch (e) {
      toastError(errorText(e));
    }
  }

  async function changeExcluded(work: () => Promise<void>) {
    excluding = true;
    try {
      await work();
      excluded = await api.listExcludedPaths();
      void loadFound();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      excluding = false;
    }
  }

  async function excludeFolder() {
    const picked = await openDialog({
      directory: true,
      multiple: false,
      title: $_("excluded.title"),
    }).catch(() => null);
    if (typeof picked === "string" && picked) await changeExcluded(() => api.excludePath(picked));
  }

  async function unignore(slug: string) {
    unignoring = slug;
    try {
      await api.unignoreDetectedGame(slug);
      ignored = await api.listIgnoredSlugs();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      unignoring = null;
    }
  }
</script>

{#if id === "sync"}
  <!-- The bar's Sync switch is the same choice (`syncModeOf`): on is "sync",
       off is "back up only". -->
  {#each MODES as m (m.mode)}
    <button
      type="button"
      class="cx-row cx-opt"
      aria-pressed={syncMode === m.mode}
      data-tip={$_(m.tip)}
      onclick={() => pickMode(m.mode)}
    >
      <m.icon size="1.3em" />
      <div>
        <div class="rt">{$_(m.title)}</div>
        <div class="rd">{$_(m.desc)}</div>
      </div>
      {#if syncMode === m.mode}<span class="tag">{$_("settings.mode_active_badge")}</span>{/if}
    </button>
  {/each}
  <div class="cx-grp">{$_("settings.section_backups")}</div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("settings.backup_wait_label")}</div>
      <div class="rd">{$_("settings.backup_wait_desc")}</div>
    </div>
    <div class="rc">
      <Stepper
        value={wait}
        options={waits}
        label={(n) => $fmtNumber(n, { style: "unit", unit: "second", unitDisplay: "short" })}
        onchange={setWait}
        tip={$_("tip.backup_wait")}
        clamp
      />
    </div>
  </div>
  <Toggle
    field="backup_on_close"
    title={$_("settings.backup_on_close_label")}
    desc={installChannel?.kind === "flatpak"
      ? `${$_("settings.backup_on_close_desc")} ${$_("settings.backup_on_close_flatpak")}`
      : $_("settings.backup_on_close_desc")}
    tip={$_("tip.backup_on_close")}
  />
  <div class="cx-row" data-tip={$_("tip.steam_games")}>
    <div>
      <div class="rt">{$_("settings.steam_games_label")}</div>
      <div class="rd">{$_("settings.steam_games_desc")}</div>
    </div>
    <div class="rc">
      <div class="cx-seg" role="group" aria-label={$_("settings.steam_games_label")} use:glide>
        {#each STEAM_GAMES as o (o.keep)}
          <button
            type="button"
            aria-pressed={($prefs?.steam_games ?? "both") === o.keep}
            onclick={() => void setSteamGames(o.keep)}>{$_(o.title)}</button
          >
        {/each}
      </div>
    </div>
  </div>
  <div class="cx-grp">{$_("settings.section_startup")}</div>
  <Toggle
    title={$_("settings.service_autostart_label")}
    desc={$_("settings.service_autostart_desc")}
    tip={$_("tip.service_autostart")}
    checked={serviceAutostart?.enabled ?? false}
    disabled={serviceAutostart === null}
    onchange={setServiceAutostart}
  >
    {#if blocked?.unsupported}
      <div class="cx-warn">
        {$_(BLOCK_KEY[blocked.unsupported])}
        {#if blocked.detail}<span class="mono">{blocked.detail}</span>{/if}
      </div>
    {/if}
  </Toggle>
{:else if id === "detection"}
  <Toggle
    title={$_("automatic.title")}
    desc={$_("automatic.help_tooltip")}
    tip={$_("tip.automatic")}
    checked={$prefs?.automatic_mode ?? false}
    onchange={setAutomatic}
  />
  <div class="cx-row">
    <div>
      <div class="rt">{$_("settings.section_catalog")}</div>
      <div class="rd">
        {#if catalog}
          {$_("settings.catalog_games", { values: { count: $fmtNumber(catalog.games) } })} · {catalogAge(catalog.updated_at)}
        {:else}
          {$_("common.loading")}
        {/if}
      </div>
      <div class="rd">{$_("settings.catalog_desc")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn" disabled={updatingCatalog} data-tip={$_("tip.catalog_check")} onclick={updateCatalog}>
        {updatingCatalog ? $_(STAGE_KEY[catalogStage] ?? "settings.catalog_stage_working") : $_("settings.catalog_check")}
      </button>
    </div>
  </div>
  {#if selfHosted}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("settings.auto_track_cap_title")}</div>
        <div class="rd">{$_("settings.auto_track_cap_desc")}</div>
      </div>
      <div class="rc">
        <Stepper
          value={CAP_GB.includes(capGb) ? capGb : CAP_GB.reduce((a, b) => (Math.abs(b - capGb) < Math.abs(a - capGb) ? b : a))}
          options={CAP_GB}
          label={(gb) => `${gb} ${$_("settings.auto_track_cap_unit")}`}
          onchange={setCap}
          clamp
        />
      </div>
    </div>
  {/if}
  <div class="cx-grp">{$_("library.search")}</div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("library.rescan")}</div>
      <div class="rd">{$_("library.no_scan_body")}</div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn"
        disabled={scanning !== null}
        data-tip={$_("tip.rescan")}
        onclick={() => scan(false)}
        ><Search size="1.05em" />{scanning === "normal"
          ? progress && progress.total > 0
            ? `${$_("library.scanning")} ${progress.done}/${progress.total}`
            : $_("library.scanning")
          : $_("library.scan_now")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("library.deep_scan_title")}</div>
      <div class="rd">{$_("library.deep_scan_hint")}</div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        disabled={scanning !== null}
        data-tip={$_("tip.deep_scan")}
        onclick={() => scan(true)}
        ><ScanSearch size="1.05em" />{scanning === "deep" ? $_("library.scanning") : $_("library.deep_scan_subtitle")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("scan_folder.title")}</div>
      <div class="rd">{$_("scan_folder.description")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" data-tip={$_("tip.scan_any_folder")} onclick={() => (scanFolderOpen = true)}
        ><FolderSearch size="1.05em" />{$_("scan_folder.pick")}</button
      >
    </div>
  </div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("manual.title")}</div>
      <div class="rd">{$_("manual.description_game")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" data-tip={$_("tip.manual_track")} onclick={() => (manualOpen = true)}
        ><Plus size="1.05em" />{$_("manual.add_button")}</button
      >
    </div>
  </div>
  {#if noFolder.length > 0}
    <div class="cx-grp">{$_("library.no_save_folder_yet")}</div>
    {#each noFolder as g (g.slug)}
      <div class="cx-row">
        <div>
          <div class="rt">{$customNames[g.slug] ?? g.display_name}</div>
          {#if g.install_dir}<div class="rd mono"><PathLink path={g.install_dir} /></div>{/if}
        </div>
        <div class="rc">
          <button type="button" class="cx-btn muted" onclick={() => lookFor(g)}
            ><Search size="1.05em" />{$_("scan_folder.title")}</button
          >
        </div>
      </div>
    {/each}
  {/if}
  <div class="cx-grp">{$_("excluded.group")}</div>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("excluded.title")}</div>
      <div class="rd">{$_("excluded.body")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" disabled={excluding} onclick={excludeFolder}
        ><FolderMinus size="1.05em" />{$_("scan_folder.pick")}</button
      >
    </div>
  </div>
  {#each excluded as path (path)}
    <div class="cx-row">
      <div><div class="rd mono"><PathLink {path} /></div></div>
      <div class="rc">
        <button
          type="button"
          class="cx-btn muted"
          disabled={excluding}
          onclick={() => changeExcluded(() => api.unexcludePath(path))}>{$_("excluded.undo")}</button
        >
      </div>
    </div>
  {/each}
  <div class="cx-grp">{$_("settings.ignored_section_title")}</div>
  {#each ignored as slug (slug)}
    <div class="cx-row">
      <div><div class="rt">{$gameTitle(slug)}</div></div>
      <div class="rc">
        <button
          type="button"
          class="cx-btn muted"
          disabled={unignoring === slug}
          data-tip={$_("tip.reactivate_ignored")}
          onclick={() => unignore(slug)}
          >{$_("settings.ignored_reactivate")}</button
        >
      </div>
    </div>
  {:else}
    <p class="cx-empty">{$_("settings.ignored_empty")}</p>
  {/each}
{:else}
  <VersionCaps rows />
{/if}

<ScanFolderModal open={scanFolderOpen} onClose={() => (scanFolderOpen = false)} onAdded={() => void loadFound()} />
<ScanFolderModal
  open={scanFor !== null}
  target={scanFor}
  onClose={() => (scanFor = null)}
  onAdded={() => void loadFound()}
  onPick={(path) => void useFound(path)}
/>
<ManualTrackModal open={manualOpen} onClose={() => (manualOpen = false)} onAdded={() => void loadFound()} />
