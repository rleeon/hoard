<script lang="ts">
  /**
   * The chosen game's page: its name and cover, one line of facts, what can be
   * done with it, and tabs. What is offered follows what the game is: a folder
   * backed up here, a save that only lives in the cloud, something detection
   * found, or an online game Hoard only counts hours for.
   *
   * The versions, and everything done with them, are the Versions tab
   * (`GameVersions.svelte`). What takes more than a press (names, numbers,
   * taking a save away, hiding a game) is in `Manage.svelte`; finding a folder
   * by scanning one, and linking a cloud save to a folder detection knows, open
   * the dialogs the Library had.
   */
  import { tick, untrack } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import {
    ChevronDown,
    Cloud,
    CloudOff,
    Download,
    ExternalLink,
    EyeOff,
    FolderOpen,
    FolderPlus,
    FolderSync,
    History,
    ImageUp,
    Link2,
    Pencil,
    Play,
    Plus,
    RotateCcw,
    RotateCw,
    Search,
    Snowflake,
    Square,
    Trash2,
    Undo2,
    Upload,
    X,
  } from "@lucide/svelte";
  import { listen } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import Cover from "../../lib/components/Cover.svelte";
  import { artEdits, coverKey, hasCustomCover, removeCustomCover, setCustomCover } from "../../lib/stores/covers";
  import * as api from "../../lib/api";
  import type { PlaytimeSummary, SnapshotEntry, TrackedSave } from "../../lib/api";
  import { togglePin, pinPosition, pinnedCount, setPinPosition } from "../../lib/stores/pins.svelte";
  import { archivedSaves, openExternal, reactivateAndRefresh } from "../../lib/stores/cloud";
  import ScanFolderModal, { type ScanTarget } from "../../lib/components/ScanFolderModal.svelte";
  import OtherDevices from "./OtherDevices.svelte";
  import LinkOrphanModal from "../../lib/components/LinkOrphanModal.svelte";
  import Stepper from "../settings/Stepper.svelte";
  import Manage from "./Manage.svelte";
  import ArtShop from "./ArtShop.svelte";
  import SaveWarnings from "./SaveWarnings.svelte";
  import { forSave, type Warnings } from "./warnings";
  import { toastError, toastInfo, toastSuccess } from "../../lib/stores/toasts";
  import { formatBytes, fmtDate, fmtRelativeTime } from "../../lib/utils/format";
  import { slotMap } from "../../lib/utils/slots";
  import { byKeys } from "../../lib/actions/spatialNav";
  import { enter } from "../enter";
  import RestoreDialog from "../history/RestoreDialog.svelte";
  import ExportDialog from "../history/ExportDialog.svelte";
  import { Intent } from "../intent.svelte";
  import { glide } from "../glide";
  import Dialog from "../Dialog.svelte";
  import StateMark from "./StateMark.svelte";
  import FolderFlow from "./FolderFlow.svelte";
  import { askRemoveMirror, askResolveMirror, mirrorsOf, refreshMirrors, type MirrorFolder } from "../../lib/stores/mirrors.svelte";
  import { prefs } from "../../lib/stores/prefs";
  import GameStats from "./GameStats.svelte";
  import GameVersions from "./GameVersions.svelte";
  import LaunchPanel from "./LaunchPanel.svelte";
  import { takeWantedTab, type GameTab as Tab } from "./open";
  import { shortHours, type ConsoleGame, type GameState } from "./model";

  let {
    game,
    name,
    status,
    versionCounts,
    playtime,
    now,
    warnings,
    trackedPaths,
    onChanged,
  }: {
    game: ConsoleGame;
    name: string;
    status: GameState;
    versionCounts: Record<string, number>;
    playtime: PlaytimeSummary | null;
    now: number;
    warnings: Warnings;
    /** Every folder this machine tracks, for the link dialog to leave out. */
    trackedPaths: string[];
    /** Reload the list; resolves once the page holds what it read. */
    onChanged: () => void | Promise<void>;
  } = $props();

  // ---- what the page is about, as plain values
  // `game` is a new object each time the list reloads (after any change, and on
  // its own every few seconds), even when it is the same game. An effect that
  // reads `game.slug` runs again on each of those: it sent you back to Details,
  // emptied Versions and rebuilt the Actions panel under a switch being pressed
  // (Dec 2026). A derived string only changes when the game does.
  const slug = $derived(game.slug);
  const kind = $derived(game.kind);

  const TAB_KEY: Record<Tab, string> = {
    details: "console.tab_details",
    versions: "history.versions",
    stats: "console.tab_stats",
    actions: "console.tab_actions",
    launch: "console.tab_launch",
    compat: "console.tab_compat",
    perf: "console.tab_perf",
  };

  // How the game starts here, from the service (`hoard launch show`). Refreshes
  // when opening the page, after a scan discovers an install dir, and when the
  // game enters or leaves `running` (since `hoardd` may have just learned its exe).
  const isRunning = $derived(status.kind === "running");
  const detectedInstallDir = $derived(game.detected?.install_dir ?? null);
  let gl = $state<api.GameLaunch | null>(null);
  let glSlug: string | null = null;
  $effect(() => {
    const of = slug;
    void isRunning;
    void detectedInstallDir;
    let alive = true;
    if (glSlug !== of) {
      glSlug = of;
      gl = null;
      confirmExe = null;
      confirming = false;
      confirmStop = null;
    }
    api
      .gameLaunch(of)
      .then((l) => alive && (gl = l))
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  $effect(() => {
    if (isRunning && starting) startingSlug = null;
    if (!isRunning) {
      if (confirmStop === slug) confirmStop = null;
      if (forceOfferedSlug === slug) forceOfferedSlug = null;
      if (stoppingSlug === slug) stoppingSlug = null;
    }
  });
  const opens = $derived(gl != null && gl.opener.kind !== "nothing" && !(gl.opener.kind === "steam" && !gl.opener.installed));
  const linux = $derived(gl?.os === "linux");
  /** Its own launcher (Heroic, Lutris, Epic) starts it from a link. */
  const byLauncher = $derived(gl?.opener.kind === "store" && gl.opener.uri != null);
  /** Proton or Wine has a part in it, or players' reports have something to say. */
  const compatible = $derived.by(() => {
    if (!gl) return false;
    const o = gl.opener;
    const native = o.kind === "program" && !o.wine;
    return gl.prefixes.length > 0 || (opens && o.kind !== "program") || (o.kind === "program" && o.wine) || (gl.steam_app_id != null && !native);
  });

  const tabs = $derived<Tab[]>([
    "details",
    ...(game.kind === "tracked" || game.kind === "cloud" ? (["versions"] as const) : []),
    // Whenever it has hours, whatever Hoard does with its saves: a game only
    // found here, or only in the cloud, is played too (20-12-2026).
    ...(game.seconds > 0 ? (["stats"] as const) : []),
    // Every game has its own: pin, rename, its cover and background (13-12-2026,
    // off the cover itself), hide.
    "actions",
    "launch",
    ...(linux && compatible ? (["compat"] as const) : []),
    ...(linux && opens && !byLauncher ? (["perf"] as const) : []),
  ]);
  let tab = $state<Tab>("details");
  $effect(() => {
    void slug;
    untrack(() => (tab = takeWantedTab(slug) ?? "details"));
  });
  // A tab can go while it is open: the last folder untracked, say.
  $effect(() => {
    if (gl && !tabs.includes(tab)) tab = "details";
  });

  const saveTitle = (s: TrackedSave) =>
    s.name ??
    (game.saves.length > 1 ? $_("console.folder_n", { values: { n: s.slot ?? 1 } }) : $_("overlay.saves_title"));

  const primary = $derived<TrackedSave | null>(game.saves[0] ?? null);
  const localBytes = $derived(game.saves.reduce((n, s) => n + (s.local_size_bytes ?? 0), 0));
  const cloudBytes = $derived(game.saves.reduce((n, s) => n + s.total_size_bytes, 0));
  const countOf = (s: TrackedSave) => versionCounts[s.save_id] ?? s.cloud_version_num ?? 0;
  const versions = $derived(game.saves.reduce((n, s) => n + countOf(s), 0));
  /** The folders the top Restore can bring back. */
  const restorable = $derived(game.saves.filter((s) => countOf(s) > 0));
  const pinned = $derived(pinPosition(game.slug) > 0);


  // ---- actions

  let busy = $state(false);
  async function run(fn: () => Promise<unknown>, done?: string) {
    if (busy) return;
    busy = true;
    try {
      await fn();
      if (done) toastSuccess(done);
      onChanged();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      busy = false;
    }
  }

  const backUp = () =>
    run(() => Promise.all(game.saves.filter((s) => !s.paused).map((s) => api.backupNow(s.save_id))));

  // ---- switches move when pressed and stay there (`../intent.svelte.ts`)
  // The real value comes back with the game's next load. Each write sets a
  // value: `!s.paused` read off a copy of the page from before the last reload
  // could send the opposite of what the switch shows.
  const sw = new Intent();
  const failed = (e: unknown) => {
    toastError(typeof e === "string" ? e : (e as Error).message);
    throw e;
  };
  const writePaused = (id: string) => (paused: boolean) =>
    api.setSavePaused(id, paused).then(() => onChanged(), failed);
  const writeCounted = (count: boolean) =>
    (count ? api.includePlaytimeGame(slug) : api.excludePlaytimeGame(slug)).then(() => onChanged(), failed);
  const openFolder = (path: string) => api.openFolder(path).catch((e) => toastError(String(e)));

  // ---- folders: adding one, and a save's second folders
  let flow = $state<FolderFlow>();
  const track = (path: string) => void flow?.add(path);
  async function pickFolder(title: string) {
    const path = await flow?.pick(title);
    if (path) await flow?.add(path);
  }
  // Second folders are the service's to report; looked at when a page with
  // folders opens, and chased by the store after a change.
  $effect(() => {
    void slug;
    if (kind === "tracked") untrack(() => void refreshMirrors(false));
  });
  // ---- another cloud that keeps the game (Steam Cloud)
  // Asked once per game page, and again after each choice: the service keeps the
  // choice, and what it did about it shows in the folders' pauses.
  let otherCloud = $state<api.GameCloud | null>(null);
  let otherCloudOpen = $state(false);
  $effect(() => {
    const of = slug;
    otherCloud = null;
    otherCloudOpen = false;
    if (kind !== "tracked") return;
    let alive = true;
    api
      .gameCloud(of)
      .then((c) => alive && (otherCloud = c))
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  const steamKeeps = $derived(!!otherCloud && (otherCloud.steam || otherCloud.steam_seen.length > 0));
  const allPaused = $derived(game.saves.length > 0 && game.saves.every((s) => s.paused));
  const steamOnly = $derived(allPaused && game.saves.some((s) => s.left_to_steam));
  const STEAM_CHOICES = ["default", "steam", "both"] as const;
  type SteamChoice = (typeof STEAM_CHOICES)[number];
  const STEAM_KEY: Record<SteamChoice, string> = {
    default: "console.steam_cloud_default",
    steam: "console.steam_cloud_steam",
    both: "console.steam_cloud_both",
  };
  let steamWish = $state<SteamChoice | null>(null);
  const steamChoice = $derived<SteamChoice>(steamWish ?? otherCloud?.choice ?? "default");
  // Lights when pressed. Pressed again while the first is on its way, the last one
  // is what is sent after it.
  async function pickSteam(choice: SteamChoice) {
    if (choice === steamChoice) return;
    const sending = steamWish !== null;
    steamWish = choice;
    if (sending) return;
    const of = slug;
    try {
      let sent: SteamChoice;
      do {
        sent = steamWish;
        await api.setSteamSaves(of, sent === "default" ? null : sent);
      } while (steamWish !== sent);
      const cloud = await api.gameCloud(of);
      await onChanged();
      if (slug === of) otherCloud = cloud;
    } catch (e) {
      toastError(errText(e));
    } finally {
      steamWish = null;
    }
  }
  const keptVersions = $derived(game.saves.reduce((n, s) => n + (versionCounts[s.save_id] ?? 0), 0));

  function mirrorText(f: MirrorFolder): string {
    return f.keep ? $_("second_folder.status_copying") : $_(`second_folder.status_${f.status}`);
  }

  // ---- finding a folder by scanning one
  // The game's own folder comes back to it; a result for another game is that
  // other game's folder and gets tracked as what it is (`ScanFolderModal`).
  let scanFor = $state<ScanTarget | null>(null);
  function scanForFolder() {
    const here = game.saves.find((s) => !s.orphan && s.local_path)?.local_path;
    scanFor = {
      slug: game.slug,
      display_name: name,
      install_dir: game.detected?.install_dir ?? gl?.install_dir ?? null,
      seed_path: here ?? game.detected?.found_paths[0] ?? null,
      steam_app_id: game.steamAppId,
      no_paths: !here && !game.detected?.found_paths.length,
    };
  }
  /** The first folder of a game is remembered as its folder, so a later scan
   *  does not go back to the guess. If that is refused, the folder is another
   *  game's, and tracking it anyway is exactly what must not happen. */
  async function useScanned(path: string) {
    const first = slotMap([...game.saves, ...game.cloudOnly]).every((o) => o.kind === "free");
    if (first) {
      try {
        await api.setManualPath(game.slug, path);
        toastSuccess($_("library.manual_path_set", { values: { name } }));
      } catch (e) {
        toastError(errText(e));
        return;
      }
    }
    await flow?.add(path);
  }
  const revertToAuto = () =>
    run(() => api.clearManualPath(game.slug), $_("library.manual_path_cleared", { values: { name } }));

  // ---- the game's own cover and background, kept on this machine only
  const artKey = $derived(coverKey(game.steamAppId, game.slug));
  let ownCover = $state(false);
  let ownBackground = $state(false);
  $effect(() => {
    const k = artKey;
    // Also after the cover's own pencil changes it.
    void $artEdits;
    if (k == null) return;
    let alive = true;
    void hasCustomCover(k)
      .then((v) => {
        if (alive) ownCover = v;
      })
      .catch(() => {});
    void hasCustomCover(k, true)
      .then((v) => {
        if (alive) ownBackground = v;
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  async function pickArt(background: boolean) {
    const k = artKey;
    if (k == null) return;
    const file = await openDialog({
      multiple: false,
      filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"] }],
    }).catch(() => null);
    if (typeof file !== "string" || file.length === 0) return;
    await run(() => setCustomCover(k, file, background));
  }
  const dropArt = (background: boolean) => {
    const k = artKey;
    if (k != null) void run(() => removeCustomCover(k, background));
  };
  // The picture shop (`ArtShop.svelte`), open on its covers or its backgrounds.
  let shop = $state<"cover" | "background" | null>(null);

  // ---- a cloud save onto this machine, from what detection knows
  let linking = $state(false);

  // ---- frozen saves (the black box after a plan change)
  let reactivating = $state<string | null>(null);
  async function reactivate(s: TrackedSave) {
    if (reactivating) return;
    reactivating = s.save_id;
    try {
      await reactivateAndRefresh(s.save_id);
      toastSuccess($_("archived.reactivated_toast", { values: { name } }));
      onChanged();
    } catch (e) {
      toastError(errText(e));
    } finally {
      reactivating = null;
    }
  }

  let manage = $state<Manage>();
  const pinCount = $derived(pinned ? pinnedCount() : 0);

  const link = (path: string) =>
    run(async () => {
      if (!primary) return;
      await api.adoptSave({
        save_id: primary.save_id,
        game_slug: game.slug,
        label: primary.label,
        local_path: path,
      });
    }, $_("library.now_linked", { values: { name } }));

  // ---- more of the game's own, on Actions (13-12-2026)

  /** On unless switched off: the service only lists a game with a save here
   *  once it is off (`library::playtime_games`). */
  const counted = $derived(!(game.played?.excluded ?? false));

  let exporter = $state<ExportDialog>();
  let exportOf = $state<TrackedSave | null>(null);
  /** The folders with a version to download; the newest is the one offered. */
  const exportable = $derived(game.saves.filter((s) => (s.cloud_version_num ?? 0) > 0));
  async function exportNewest(s: TrackedSave) {
    exportOf = s;
    await tick();
    await exporter?.show(s.cloud_version_num!);
  }

  /** The store the game came from. Steam only when no other store installed
   *  it: the catalog knows the Steam id of games bought elsewhere too, and its
   *  page would sell them again. GOG and Epic address a page by a slug Hoard
   *  does not have, so those open the store's search for the name. */
  const storePage = $derived.by(() => {
    if (!gl) return null;
    const st = gl.store;
    if (st) {
      const q = encodeURIComponent(st.name || name);
      if (st.store === "gog") return { store: "GOG", url: `https://www.gog.com/en/games?query=${q}` };
      if (st.store === "epic") return { store: "Epic Games Store", url: `https://store.epicgames.com/browse?q=${q}` };
      return null;
    }
    const id = game.steamAppId ?? gl.steam_app_id;
    return id ? { store: "Steam", url: `https://store.steampowered.com/app/${id}/` } : null;
  });
  const openStore = () => storePage && openExternal(storePage.url).catch((e) => toastError(errText(e)));

  const onServer = $derived(game.saves.some((s) => s.cloud_version_num != null || s.total_size_bytes > 0));

  // ---- launch
  // Through Steam only when detection found the game in Steam's library on
  // this machine: the catalog knows the app id of games bought elsewhere too,
  // and Steam would offer to sell them again. Anything else opens with the
  // program picked on the Launch tab.

  const canPlay = $derived(opens);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  // Steam takes a few seconds to bring a game up, and the cloud may go first:
  // track the launching slug so switching pages does not label other games as launching.
  let startingSlug = $state<string | null>(null);
  const starting = $derived(startingSlug === slug);
  let startTimer: ReturnType<typeof setTimeout> | undefined;
  // App.svelte says why, on any page; here the button stops saying it opens.
  $effect(() => {
    const off = listen<api.LaunchFailed>("launch://failed", ({ payload }) => {
      if (startingSlug === payload.slug) startingSlug = null;
    });
    return () => void off.then((stop) => stop());
  });
  let confirmExe = $state<{ program: string; source: api.GuessSource | null } | null>(null);
  let confirming = $state(false);
  let confirmStop = $state<string | null>(null);
  let stoppingSlug = $state<string | null>(null);
  const stopping = $derived(stoppingSlug === slug);
  let forceOfferedSlug = $state<string | null>(null);
  const guessedSourceKey = (source: api.GuessSource | null | undefined) =>
    source ? `console.launch_via_guessed_${source}` : "console.launch_via_guessed";

  async function stopNow(force: boolean) {
    const target = confirmStop ?? slug;
    if (stoppingSlug === target) return;
    stoppingSlug = target;
    try {
      const res = await api.stopGame(target, force);
      if (res.denied) {
        if (confirmStop === target) confirmStop = null;
        toastError($_("console.stop_denied"));
      } else if (res.needs_force && !force) {
        forceOfferedSlug = target;
      } else if (res.signaled === 0) {
        if (confirmStop === target) confirmStop = null;
        toastInfo($_("console.stop_not_found"));
      } else {
        if (confirmStop === target) confirmStop = null;
        if (!force) {
          forceOfferedSlug = target;
          toastInfo($_("console.stop_requested"));
        } else {
          toastInfo($_("console.stop_forced"));
        }
      }
    } catch (e) {
      if (confirmStop === target) confirmStop = null;
      toastError(errText(e));
    } finally {
      if (stoppingSlug === target) stoppingSlug = null;
    }
  }

  async function launchNow(target = slug) {
    if (startingSlug === target) return;
    startingSlug = target;
    clearTimeout(startTimer);
    try {
      await api.launchGame(target);
      startTimer = setTimeout(() => {
        if (startingSlug === target) startingSlug = null;
      }, 6000);
    } catch (e) {
      if (startingSlug === target) startingSlug = null;
      toastError(errText(e));
    }
  }

  async function play() {
    if (!canPlay) {
      tab = "launch";
      return;
    }
    if (gl?.opener.kind === "program" && gl.opener.guessed) {
      confirmExe = { program: gl.opener.program, source: gl.opener.source ?? null };
      return;
    }
    await launchNow();
  }

  async function confirmAndPlay() {
    if (!gl || !confirmExe || confirming) return;
    confirming = true;
    const target = gl.slug;
    const picked = confirmExe.program;
    try {
      const updated = await api.setGameLaunch(target, { ...gl.config, program: picked });
      if (slug === target) {
        gl = updated;
        confirmExe = null;
      }
    } catch (e) {
      toastError(errText(e));
      confirming = false;
      return;
    }
    confirming = false;
    await launchNow(target);
  }

  // ---- when a save backs up (per save; the default is in Settings)

  const BACKUP_WHEN = ["default", "saving", "closing"] as const;
  const backupWhenLabel = (v: (typeof BACKUP_WHEN)[number]) =>
    v === "saving"
      ? $_("backup_when.saving")
      : v === "closing"
        ? $_("backup_when.closing")
        : $prefs?.backup_on_close
          ? $_("backup_when.default_closing")
          : $_("backup_when.default_saving");
  const backupWhen = (s: TrackedSave) =>
    s.backup_on_close == null ? "default" : s.backup_on_close ? "closing" : "saving";
  async function changeBackupWhen(s: TrackedSave, value: string) {
    busy = true;
    try {
      await api.setSaveBackupOnClose(s.save_id, value === "closing" ? true : value === "saving" ? false : null);
      toastSuccess($_("backup_when.updated"));
      onChanged();
    } catch (e) {
      toastError(errText(e));
    } finally {
      busy = false;
    }
  }

  // ---- versions

  let restoreTarget = $state<SnapshotEntry | null>(null);
  /** The folder the dialog below works on. Always set together with what it
   *  restores, and never cleared: falling back to the first folder in between
   *  would put one folder's version over another. */
  let restoreFor = $state<TrackedSave | null>(null);
  let restorer = $state<ReturnType<typeof RestoreDialog>>();
  // What the top Restore is doing, in its own label; `null` when idle.
  let restoring = $state<string | null>(null);

  /** The top Restore: the newest version, at once. Asked for fresh rather than
   *  read from the tab's list, which may be a visit old. */
  async function restoreLatest(save: TrackedSave) {
    if (restoring) return;
    let newest: SnapshotEntry | undefined;
    try {
      const list = await api.listSaveSnapshots(save.save_id, false);
      newest = list
        .filter((v) => !v.deleted_at)
        .reduce<SnapshotEntry | undefined>((a, b) => (!a || b.version_num > a.version_num ? b : a), undefined);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
      return;
    }
    if (!newest) {
      toastInfo($_("console.versions_empty"));
      return;
    }
    restoreFor = save;
    await tick();
    await restorer?.restoreNow(newest);
  }

  // With several folders the top Restore asks which: they do not go back
  // together, and bringing the mods back is not bringing the saves back.
  let askingFolders = $state(false);
  let chosen = $state<string[]>([]);
  function restoreTop() {
    if (restorable.length > 1) {
      chosen = [restorable[0].save_id];
      askingFolders = true;
    } else if (primary) void restoreLatest(restorable[0] ?? primary);
  }
  function choose(id: string) {
    chosen = chosen.includes(id) ? chosen.filter((c) => c !== id) : [...chosen, id];
  }
  async function restoreChosen() {
    const saves = restorable.filter((s) => chosen.includes(s.save_id));
    askingFolders = false;
    for (const s of saves) await restoreLatest(s);
  }

  /** Focus landing on a tab picks it: the arrows read the tabs like the grid. */
  /** A version's number, or a dash where there is none yet. */
  const vn = (n: number | null | undefined) => (n == null ? "—" : `v${n}`);

  function onTabFocus(t: Tab) {
    if (byKeys()) tab = t;
  }
</script>

<section data-game-page>
  <div class="cx-hero">
    <!-- The cover opens the picture shop: where anyone looks to change it.
         Off the arrows' path (`data-nav-skip`): Actions has it for a pad. -->
    <button
      type="button"
      class="cx-coverbtn"
      data-nav-skip
      data-tip={$_("tip.art_cover")}
      aria-label={$_("console.art_title")}
      disabled={artKey == null}
      onclick={() => (shop = "cover")}
    >
      <Cover
        appId={game.steamAppId}
        slug={game.slug}
        {name}
        class="cover"
        fit={game.slug.startsWith("emu-") ? "smart" : "cover"}
      />
    </button>
    <!-- The name renames where anyone looks for it first: a tracked launcher
         called «larp» had to become GTA 6 and the way was not found
         (13-12-2026). The arrows and a controller reach it too. -->
    <h1>
      <button
        type="button"
        class="cx-rename"
        data-nav-down="play"
        data-tip={$_("tip.rename_title")}
        onclick={() => manage?.renameGame()}>{name}</button
      >
    </h1>
    <div class="cx-meta">
      <StateMark {status} {now} />
      {#if game.kind === "tracked" || game.kind === "cloud"}
        {#if versions > 0}<span>{$_("history.versions_count", { values: { count: versions } })}</span>{/if}
        {#if localBytes > 0}<span>{$_("console.size_here", { values: { size: formatBytes(localBytes) } })}</span>{/if}
        {#if cloudBytes > 0}<span>{$_("console.size_cloud", { values: { size: formatBytes(cloudBytes) } })}</span>{/if}
      {/if}
      {#if game.seconds > 0}
        <span>{$_("history.played_time", { values: { time: shortHours(game.seconds) } })}</span>
      {/if}
    </div>
    <div class="cx-acts">
      <button
        type="button"
        class="cx-btn"
        class:play={!isRunning}
        class:danger={isRunning}
        class:solid={isRunning}
        class:muted={!isRunning && !canPlay}
        data-nav-id="play"
        disabled={isRunning ? stopping : starting}
        data-tip={isRunning
          ? $_("tip.stop_game")
          : canPlay
            ? $_("tip.play")
            : $_("console.launch_none")}
        onclick={() => (isRunning ? (confirmStop = slug) : void play())}
        >{#if isRunning}<Square size="0.95em" />{stopping
            ? $_("console.stopping")
            : $_("console.stop_game")}{:else}<Play size="1.05em" />{starting
            ? $_("console.launching")
            : $_("console.play")}{/if}</button
      >
      {#if game.kind === "tracked" && primary}
        <button
          type="button"
          class="cx-btn"
          disabled={busy || game.saves.every((s) => s.paused)}
          data-tip={$_("tip.back_up")}
          onclick={backUp}><Upload size="1.05em" />{$_("dashboard.back_up")}</button
        >
        <button
          type="button"
          class="cx-btn muted"
          disabled={!!restoring || versions === 0}
          data-tip={$_(
            versions === 0
              ? "console.versions_empty"
              : restorable.length > 1
                ? "tip.restore_latest_many"
                : "tip.restore_latest",
            { values: { version: (restorable[0] ?? primary).cloud_version_num ?? versions } },
          )}
          onclick={restoreTop}><RotateCcw size="1.05em" />{restoring ?? $_("console.restore")}</button
        >
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.open_folder")}
          onclick={() => openFolder(primary.local_path)}
          ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
        >
      {:else if game.kind === "cloud" && primary}
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.see_versions")}
          onclick={() => (tab = "versions")}
          ><History size="1.05em" />{$_("console.see_versions")}</button
        >
      {:else if game.kind === "detected" && game.detected}
        <button
          type="button"
          class="cx-btn"
          disabled={busy}
          data-tip={$_("tip.track")}
          onclick={() => track(game.detected!.found_paths[0])}
          ><Plus size="1.05em" />{$_("console.track")}</button
        >
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.open_folder")}
          onclick={() => openFolder(game.detected!.found_paths[0])}
          ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
        >
      {/if}
    </div>
  </div>

  <div class="cx-dtabs" style:--n={tabs.length}>
    <div class="cx-seg" role="tablist" use:glide>
      {#each tabs as t (t)}
        <button
          type="button"
          role="tab"
          class="cx-dt"
          aria-selected={tab === t}
          tabindex={tab === t ? 0 : -1}
          data-tip={$_(`tip.tab_${t}`)}
          onclick={() => (tab = t)}
          onfocus={() => onTabFocus(t)}>{$_(TAB_KEY[t])}</button
        >
      {/each}
    </div>
  </div>

  <div class="cx-body" use:enter={tab}>
    {#if tab === "actions"}
      {#if game.kind === "tracked"}
        {#each game.saves as s (s.save_id)}
          {#if game.saves.length > 1}<div class="cx-grp">{saveTitle(s)}</div>{/if}
          <div class="cx-row" data-tip={$_("tip.pause_row")}>
            <div>
              <div class="rt">{$_("dashboard.pause")}</div>
              <div class="rd">{$_("console.pause_desc")}</div>
            </div>
            <div class="rc">
              <button
                type="button"
                class="cx-sw"
                role="switch"
                aria-checked={sw.shown(`pause:${s.save_id}`, s.paused)}
                aria-label={$_("dashboard.pause")}
                use:sw.follow={[`pause:${s.save_id}`, s.paused]}
                onclick={() => sw.press(`pause:${s.save_id}`, s.paused, writePaused(s.save_id))}
              ></button>
            </div>
          </div>
          <div class="cx-row">
            <div>
              <div class="rt">{$_("backup_when.label")}</div>
              {#if s.backup_on_close ?? $prefs?.backup_on_close}<div class="rd">{$_("backup_when.closing_desc")}</div>{/if}
            </div>
            <div class="rc">
              <Stepper
                value={backupWhen(s)}
                options={[...BACKUP_WHEN]}
                label={backupWhenLabel}
                onchange={(v) => changeBackupWhen(s, v)}
                disabled={busy}
                tip={(s.backup_on_close ?? $prefs?.backup_on_close)
                  ? $_("tip.backup_when_where")
                  : $_("tip.backup_saving")}
              />
            </div>
          </div>
        {/each}
        {#if game.saves.length > 1 && gl}<div class="cx-grp">{$_("console.tab_launch")}</div>{/if}
      {/if}
      {#if gl}<LaunchPanel section="actions" {gl} tracked={game.kind === "tracked"} onchange={(n) => (gl = n)} />{/if}
      <div class="cx-grp">{$_("console.group_game")}</div>
      <div class="cx-row" data-tip={$_("tip.pin")}>
        <div>
          <div class="rt">{$_("pin.add")}</div>
          <div class="rd">{$_("console.pin_desc")}</div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-sw"
            role="switch"
            aria-checked={pinned}
            aria-label={$_("pin.add")}
            onclick={() => togglePin(game.slug)}
          ></button>
        </div>
      </div>
      {#if pinned && pinCount > 1}
        <div class="cx-row">
          <div><div class="rt">{$_("pin.position")}</div></div>
          <div class="rc">
            <Stepper
              value={pinPosition(game.slug)}
              options={Array.from({ length: pinCount }, (_, i) => i + 1)}
              label={(n) => String(n)}
              onchange={(n) => setPinPosition(game.slug, n)}
              clamp
              tip={$_("tip.pin_position")}
            />
          </div>
        </div>
      {/if}
      <div class="cx-row" data-tip={$_("tip.rename_game")}>
        <div>
          <div class="rt">{$_("dashboard.rename_modal_title")}</div>
          <div class="rd">{$_("dashboard.rename_modal_body")}</div>
        </div>
        <div class="rc">
          <button type="button" class="cx-btn muted" onclick={() => manage?.renameGame()}
            ><Pencil size="1.05em" />{$_("console.rename")}</button
          >
        </div>
      </div>
      <div class="cx-row" data-tip={$_("tip.own_cover")}>
        <div>
          <div class="rt">{$_("console.own_cover")}</div>
          <div class="rd">{$_("console.own_cover_desc")}</div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-btn muted"
            disabled={busy || artKey == null}
            data-tip={$_("tip.art_find")}
            onclick={() => (shop = "cover")}><Search size="1.05em" />{$_("console.art_find")}</button
          >
          <button type="button" class="cx-btn muted" disabled={busy} onclick={() => pickArt(false)}
            ><ImageUp size="1.05em" />{$_("console.pick_image")}</button
          >
          {#if ownCover}
            <button type="button" class="cx-btn muted" disabled={busy} onclick={() => dropArt(false)}
              ><Undo2 size="1.05em" />{$_("console.drop_own")}</button
            >
          {/if}
        </div>
      </div>
      <div class="cx-row" data-tip={$_("tip.own_background")}>
        <div>
          <div class="rt">{$_("console.own_background")}</div>
          <div class="rd">{$_("console.own_background_desc")}</div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-btn muted"
            disabled={busy || artKey == null}
            data-tip={$_("tip.art_find")}
            onclick={() => (shop = "background")}><Search size="1.05em" />{$_("console.art_find")}</button
          >
          <button type="button" class="cx-btn muted" disabled={busy} onclick={() => pickArt(true)}
            ><ImageUp size="1.05em" />{$_("console.pick_image")}</button
          >
          {#if ownBackground}
            <button type="button" class="cx-btn muted" disabled={busy} onclick={() => dropArt(true)}
              ><Undo2 size="1.05em" />{$_("console.drop_own")}</button
            >
          {/if}
        </div>
      </div>
      <div class="cx-row" data-tip={$_("tip.count_time")}>
        <div>
          <div class="rt">{$_("console.count_time")}</div>
          <div class="rd">{$_("console.count_time_desc")}</div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-sw"
            role="switch"
            aria-checked={sw.shown("count", counted)}
            aria-label={$_("console.count_time")}
            use:sw.follow={["count", counted]}
            onclick={() => sw.press("count", counted, writeCounted)}
          ></button>
        </div>
      </div>
      {#if exportable.length > 0}
        <div class="cx-row" data-tip={$_("tip.export_newest")}>
          <div>
            <div class="rt">{$_("console.export_newest")}</div>
            <div class="rd">{$_("console.export_newest_desc")}</div>
          </div>
          <div class="rc">
            {#each exportable as s (s.save_id)}
              <button type="button" class="cx-btn muted" onclick={() => exportNewest(s)}
                ><Download size="1.05em" />{exportable.length > 1 ? saveTitle(s) : $_("history.export")}</button
              >
            {/each}
          </div>
        </div>
      {/if}
      {#if storePage}
        <div class="cx-row">
          <div>
            <div class="rt">{$_("console.store_page")}</div>
            <div class="rd">{$_("console.store_page_desc", { values: { store: storePage.store } })}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" onclick={openStore}
              ><ExternalLink size="1.05em" />{$_("console.open")}</button
            >
          </div>
        </div>
      {/if}
      {#if game.kind === "tracked" && !game.detected}
        <div class="cx-row" data-tip={$_("tip.remove_save")}>
          <div>
            <div class="rt">{$_("console.hide_game")}</div>
            <div class="rd">{$_("console.remove_game_desc")}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" onclick={() => manage?.removeGame()}
              ><Trash2 size="1.05em" />{$_("console.remove")}</button
            >
          </div>
        </div>
      {/if}
      {#if game.kind === "played" || (game.detected && (game.kind === "detected" || game.kind === "tracked"))}
        <div class="cx-row" data-tip={$_("library.ignore_where")}>
          <div>
            <div class="rt">{$_("console.hide_game")}</div>
            <div class="rd">{$_(
              game.kind === "tracked"
                ? "console.hide_game_desc_tracked"
                : game.kind === "played"
                  ? "console.hide_game_desc_played"
                  : "console.hide_game_desc",
            )}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" onclick={() => manage?.hide()}
              ><EyeOff size="1.05em" />{$_("console.hide")}</button
            >
          </div>
        </div>
      {/if}
      {#if onServer}
        <div class="cx-row danger">
          <div>
            <div class="rt">{$_("console.delete_cloud")}</div>
            <div class="rd">{$_("console.delete_cloud_desc")}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" data-nav-danger onclick={() => manage?.deleteGameFromServer()}
              ><CloudOff size="1.05em" />{$_("console.space_clear")}</button
            >
          </div>
        </div>
      {/if}
    {:else if tab === "launch" || tab === "compat" || tab === "perf"}
      {#if gl}
        <LaunchPanel section={tab} {gl} tracked={game.kind === "tracked"} onchange={(n) => (gl = n)} />
      {:else}
        <div class="cx-row"><div><div class="rd">{$_("common.loading")}</div></div></div>
      {/if}
    {:else if tab === "details"}
      {#if game.kind === "tracked"}
        {#each game.saves as s (s.save_id)}
          <div class="cx-grp">{saveTitle(s)}</div>
          <SaveWarnings w={forSave(warnings, s.save_id)} saveId={s.save_id} game={name} onFixed={onChanged} />
          {@render frozen(s)}
          <div class="cx-row">
            <div>
              <div class="rt">{$_("console.folder")}</div>
              <div class="rd mono"><PathLink path={s.local_path} /></div>
            </div>
            <div class="rc">
              <button
                type="button"
                class="cx-btn muted"
                data-tip={$_("tip.open_folder")}
                onclick={() => openFolder(s.local_path)}
                ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
              >
              <button
                type="button"
                class="cx-btn muted"
                aria-label={$_("library.rename_modal_title", { values: { name } })}
                data-tip={$_("tip.rename_folder")}
                onclick={() => manage?.renameSlot(s)}><Pencil size="1.05em" /></button
              >
              <button
                type="button"
                class="cx-btn muted"
                aria-label={$_("dashboard.delete_choose_title")}
                data-tip={$_("tip.remove_save")}
                onclick={() => manage?.remove(s)}><Trash2 size="1.05em" /></button
              >
            </div>
          </div>
          {#each mirrorsOf(s.save_id) as f (f.path)}
            <div class="cx-row">
              <div>
                <div class="rt">
                  {$_("second_folder.side_mirror")}
                  <span class="cx-tag" class:warn={f.status === "conflict" || f.status === "missing"}>{mirrorText(f)}</span>
                </div>
                <div class="rd mono"><PathLink path={f.path} /></div>
                {#if f.status === "conflict" && !f.keep}
                  <div class="rd">{$_("second_folder.conflict_hint")}</div>
                {/if}
              </div>
              <div class="rc">
                {#if f.status === "conflict" && !f.keep}
                  <button type="button" class="cx-btn" onclick={() => askResolveMirror(s, f)}
                    >{$_("second_folder.resolve_button")}</button
                  >
                {/if}
                <button
                  type="button"
                  class="cx-btn muted"
                  aria-label={$_("second_folder.remove_title")}
                  data-tip={$_("tip.remove_mirror")}
                  onclick={() => askRemoveMirror(s, f)}><X size="1.05em" />{$_("console.remove")}</button
                >
              </div>
            </div>
          {/each}
          <div class="cx-row" data-tip={$_("tip.mirror_add")}>
            <div>
              <div class="rt">{$_("second_folder.add_title")}</div>
              <div class="rd">{$_("console.mirror_add_desc")}</div>
            </div>
            <div class="rc">
              <button type="button" class="cx-btn muted" disabled={busy} onclick={() => flow?.addMirrorTo(s)}
                ><FolderSync size="1.05em" />{$_("library.pick_folder_button")}</button
              >
            </div>
          </div>
          <div class="cx-row">
            <div>
              <div class="rt">{$_("console.version_title")}</div>
              <div class="rd">
                {$_("console.version_line", {
                  values: { here: vn(s.local_version_num), cloud: vn(s.cloud_version_num) },
                })}
              </div>
            </div>
          </div>
          <OtherDevices save={s} />
        {/each}
        <div class="cx-grp">{$_("console.more_folders")}</div>
        <div class="cx-row">
          <div>
            <div class="rt">{$_("console.add_folder")}</div>
            <div class="rd">{$_("console.add_folder_desc")}</div>
          </div>
          <div class="rc">
            <button
              type="button"
              class="cx-btn muted"
              disabled={busy}
              data-tip={$_("tip.add_folder_pick")}
              onclick={() => pickFolder($_("library.pick_folder_title", { values: { name } }))}
              ><FolderPlus size="1.05em" />{$_("library.pick_folder_button")}</button
            >
            <button type="button" class="cx-btn muted" disabled={busy} data-tip={$_("tip.scan_folder")} onclick={scanForFolder}
              ><Search size="1.05em" />{$_("scan_folder.title")}</button
            >
          </div>
        </div>
        {#if steamKeeps && otherCloud}
          <div class="cx-grp">{$_("console.game_cloud")}</div>
          <div class="cx-row cx-fold" class:open={otherCloudOpen}>
            <button
              type="button"
              class="cx-fold-head"
              aria-expanded={otherCloudOpen}
              onclick={() => (otherCloudOpen = !otherCloudOpen)}
            >
              <Cloud size="1.1em" />
              <span class="rt">{$_("console.steam_cloud_title")}</span>
              <span class="cx-fold-state"
                >· {$_(
                  steamOnly
                    ? "console.steam_cloud_state_only"
                    : allPaused
                      ? "dashboard.paused"
                      : "console.steam_cloud_state_both",
                )}</span
              >
              <ChevronDown size="1.05em" class="cx-fold-chev" />
            </button>
            {#if otherCloudOpen}
              <div class="cx-fold-body">
                <div class="rd">
                  {$_(otherCloud.steam_seen.length > 0 ? "console.steam_cloud_seen" : "console.steam_cloud_catalog")}
                  {keptVersions > 1
                    ? $_("console.steam_cloud_why_n", { values: { n: keptVersions } })
                    : $_("console.steam_cloud_why")}
                  {#if steamOnly}{$_("console.steam_cloud_only_desc")}{/if}
                  {#if steamChoice === "default"}
                    <p>
                      {$_("console.steam_cloud_default_is", {
                        values: {
                          choice: $_(STEAM_KEY[$prefs?.steam_games ?? "both"]),
                          where: `${$_("nav.settings")} › ${$_("console.sec_sync")}`,
                        },
                      })}
                      {#if $prefs?.steam_games === "steam" && !otherCloud.steam_copied}{$_(
                          "console.steam_cloud_not_yet",
                        )}{/if}
                    </p>
                  {/if}
                </div>
                <div class="cx-seg" role="group" aria-label={$_("console.game_cloud")} use:glide>
                  {#each STEAM_CHOICES as c (c)}
                    <button type="button" aria-pressed={steamChoice === c} onclick={() => pickSteam(c)}
                      >{$_(STEAM_KEY[c])}</button
                    >
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/if}
      {:else if game.kind === "cloud"}
        <div class="cx-grp">{$_("console.cloud_title")}</div>
        {#each game.saves as s (s.save_id)}
          {@render frozen(s)}
          <div class="cx-row">
            <div>
              <div class="rt">
                {s.name ?? (game.saves.length > 1 ? $_("console.folder_n", { values: { n: s.slot ?? 1 } }) : $_("overlay.saves_title"))}
              </div>
              <div class="rd">
                {$_("console.version_line", { values: { here: vn(null), cloud: vn(s.cloud_version_num) } })}
              </div>
            </div>
            <div class="rc">
              <button
                type="button"
                class="cx-btn muted"
                aria-label={$_("console.delete_cloud")}
                data-tip={$_("tip.remove_cloud")}
                onclick={() => manage?.remove(s)}><Trash2 size="1.05em" /></button
              >
            </div>
          </div>
        {/each}
        {#each game.detected?.found_paths ?? [] as path (path)}
          <div class="cx-row">
            <div>
              <div class="rt">{$_("library.link_detected_heading")}</div>
              <div class="rd mono"><PathLink {path} /></div>
            </div>
            <div class="rc">
              <button type="button" class="cx-btn" disabled={busy} onclick={() => link(path)}
                ><Link2 size="1.05em" />{$_("console.link")}</button
              >
            </div>
          </div>
        {:else}
          <div class="cx-row">
            <div>
              <div class="rt">{$_("console.cloud_nowhere")}</div>
              <div class="rd">{$_("console.cloud_nowhere_desc")}</div>
            </div>
            <div class="rc">
              <button
                type="button"
                class="cx-btn"
                disabled={busy}
                onclick={() => pickFolder($_("library.pick_folder_title", { values: { name } }))}
                ><FolderPlus size="1.05em" />{$_("library.pick_folder_button")}</button
              >
            </div>
          </div>
        {/each}
        {#if primary}
          <div class="cx-row">
            <div>
              <div class="rt">{$_("console.link_pick_title")}</div>
              <div class="rd">{$_("console.link_pick_desc")}</div>
            </div>
            <div class="rc">
              <button type="button" class="cx-btn muted" disabled={busy} onclick={() => (linking = true)}
                ><Link2 size="1.05em" />{$_("library.link_to_machine")}</button
              >
            </div>
          </div>
        {/if}
      {:else if game.kind === "detected" && game.detected}
        <div class="cx-grp">{$_("library.link_detected_heading")}</div>
        {#each game.detected.found_paths as path (path)}
          <div class="cx-row">
            <div>
              <div class="rt">{$_("console.folder")}</div>
              <div class="rd mono"><PathLink {path} /></div>
            </div>
            <div class="rc">
              <button type="button" class="cx-btn muted" data-tip={$_("tip.open_folder")} onclick={() => openFolder(path)}
                ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
              >
              {#if game.detected.found_paths.length > 1}
                <button type="button" class="cx-btn" disabled={busy} data-tip={$_("tip.track")} onclick={() => track(path)}
                  ><Plus size="1.05em" />{$_("console.track")}</button
                >
              {/if}
            </div>
          </div>
        {/each}
        <div class="cx-row">
          <div>
            <div class="rt">{$_("library.track_pick_folder_aria")}</div>
            <div class="rd">{$_("scan_folder.description")}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" disabled={busy} data-tip={$_("tip.scan_folder")} onclick={scanForFolder}
              ><Search size="1.05em" />{$_("scan_folder.title")}</button
            >
            <button
              type="button"
              class="cx-btn muted"
              disabled={busy}
              data-tip={$_("tip.pick_save_folder")}
              onclick={() => pickFolder($_("library.pick_folder_title", { values: { name } }))}
              ><FolderPlus size="1.05em" />{$_("library.pick_folder_button")}</button
            >
          </div>
        </div>
      {:else if game.kind === "played" && game.played}
        <!-- What this game is to Hoard; whether to count it is on Actions, as
             for every other game. Second, the way out when the catalogue is
             wrong and it does keep saves here (20-12-2026): from then on it is
             a game like any other. -->
        <div class="cx-row">
          <div>
            <div class="rt">{$_("library.playtime_badge")}</div>
            <div class="rd">{$_("library.playtime_hint")}</div>
          </div>
        </div>
        <div class="cx-row">
          <div>
            <div class="rt">{$_("console.played_saves")}</div>
            <div class="rd">{$_("console.played_saves_desc")}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" disabled={busy} data-tip={$_("tip.scan_folder")} onclick={scanForFolder}
              ><Search size="1.05em" />{$_("scan_folder.title")}</button
            >
            <button
              type="button"
              class="cx-btn muted"
              disabled={busy}
              data-tip={$_("tip.pick_save_folder")}
              onclick={() => pickFolder($_("library.pick_folder_title", { values: { name } }))}
              ><FolderPlus size="1.05em" />{$_("library.pick_folder_button")}</button
            >
          </div>
        </div>
      {/if}
      {#if game.detected?.source === "manual_override"}
        <div class="cx-row">
          <div>
            <div class="rt">{$_("library.use_auto_detection")}</div>
            <div class="rd mono"><PathLink path={game.detected.found_paths[0]} /></div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" disabled={busy} onclick={revertToAuto}
              ><Undo2 size="1.05em" />{$_("library.use_auto_detection")}</button
            >
          </div>
        </div>
      {/if}
    {:else if tab === "versions"}
      {#key slug}
        <GameVersions
          saves={game.saves}
          titleOf={saveTitle}
          {countOf}
          {playtime}
          {now}
          {onChanged}
          onRestore={(save, v) => {
            restoreFor = save;
            restoreTarget = v;
          }}
        />
      {/key}
    {:else if tab === "stats"}
      <GameStats {slug} {playtime} seconds={game.secondsHere} {now} />
    {/if}
  </div>
  <ExportDialog bind:this={exporter} saveId={exportOf?.save_id ?? ""} slug={game.slug} />
  <RestoreDialog
    bind:this={restorer}
    bind:working={restoring}
    save={restoreFor}
    target={restoreTarget}
    onClose={() => (restoreTarget = null)}
    onRestored={() => void onChanged()}
  />
  <Dialog open={askingFolders} title={$_("console.restore_which")} onClose={() => (askingFolders = false)}>
    {#each restorable as s (s.save_id)}
      <button
        type="button"
        class="cx-choice"
        role="checkbox"
        aria-checked={chosen.includes(s.save_id)}
        onclick={() => choose(s.save_id)}
      >
        <span class="cx-check" aria-hidden="true"></span>
        <div>
          <div class="rt">{saveTitle(s)}</div>
          <div class="rd">
            {#if s.cloud_version_num != null}v{s.cloud_version_num}{/if}{#if s.last_backup_at}&nbsp;· {$fmtRelativeTime(
                s.last_backup_at,
                now,
              )}{/if}
          </div>
        </div>
      </button>
    {/each}
    {#snippet actions()}
      <button type="button" class="cx-btn muted" onclick={() => (askingFolders = false)}>{$_("common.cancel")}</button>
      <button type="button" class="cx-btn" data-tip={$_("tip.restore_which")} disabled={chosen.length === 0} onclick={restoreChosen}
        ><RotateCcw size="1.05em" />{$_("console.restore")}</button
      >
    {/snippet}
  </Dialog>
</section>

{#snippet frozen(s: TrackedSave)}
  {#if $archivedSaves[s.save_id]}
    <div class="cx-row warn">
      <div>
        <div class="rt">
          <Snowflake size="1em" />{$_("archived.frozen_note", { values: { date: $fmtDate($archivedSaves[s.save_id]) } })}
        </div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn" disabled={reactivating !== null} onclick={() => reactivate(s)}
          ><RotateCw size="1.05em" />{$_("archived.reactivate")}</button
        >
      </div>
    </div>
  {/if}
{/snippet}

<Dialog
  open={confirmExe !== null}
  title={$_("console.launch_confirm_title")}
  dismissible={!confirming}
  onClose={() => (confirmExe = null)}
>
  <p>{$_("console.launch_confirm_body")}</p>
  {#if confirmExe}
    <div class="rd" style="margin-top: calc(var(--u) * 8)">{$_(guessedSourceKey(confirmExe.source))}</div>
    <div class="rd mono" style="margin-top: calc(var(--u) * 6); word-break: break-all"><PathLink path={confirmExe.program} /></div>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn play" disabled={confirming} onclick={confirmAndPlay}>
      <Play size="1.05em" />{$_("console.launch_confirm_play")}
    </button>
    <button
      type="button"
      class="cx-btn muted"
      disabled={confirming}
      onclick={() => {
        confirmExe = null;
        tab = "launch";
      }}>{$_("console.launch_confirm_change")}</button
    >
    <button type="button" class="cx-btn muted" disabled={confirming} onclick={() => (confirmExe = null)}>
      {$_("common.cancel")}
    </button>
  {/snippet}
</Dialog>
<Dialog
  open={confirmStop !== null}
  title={$_("console.stop_confirm_title")}
  dismissible={!stopping}
  onClose={() => (confirmStop = null)}
>
  <p>{$_("console.stop_confirm_body")}</p>
  {#if forceOfferedSlug === slug}
    <p class="rd" style="margin-top: calc(var(--u) * 8)">{$_("console.stop_force_hint")}</p>
  {/if}
  {#snippet actions()}
    <button
      type="button"
      class="cx-btn"
      class:danger={forceOfferedSlug !== slug}
      class:solid={forceOfferedSlug !== slug}
      class:muted={forceOfferedSlug === slug}
      disabled={stopping}
      onclick={() => void stopNow(false)}
    >
      <Square size="0.95em" />{$_("console.stop_game")}
    </button>
    {#if forceOfferedSlug === slug}
      <button type="button" class="cx-btn danger solid" disabled={stopping} onclick={() => void stopNow(true)}>
        {$_("console.stop_force")}
      </button>
    {/if}
    <button type="button" class="cx-btn muted" disabled={stopping} onclick={() => (confirmStop = null)}>
      {$_("common.cancel")}
    </button>
  {/snippet}
</Dialog>
<FolderFlow bind:this={flow} {game} {name} {onChanged} />
<Manage bind:this={manage} {game} {name} {onChanged} />
{#if shop && artKey != null}
  <ArtShop
    {artKey}
    {name}
    appId={game.steamAppId}
    start={shop}
    {ownCover}
    {ownBackground}
    onPickFile={(background) => {
      shop = null;
      void pickArt(background);
    }}
    onDrop={dropArt}
    onClose={() => (shop = null)}
  />
{/if}
<ScanFolderModal
  open={scanFor !== null}
  target={scanFor}
  onClose={() => (scanFor = null)}
  onAdded={() => onChanged()}
  onPick={(path) => void useScanned(path)}
/>
<LinkOrphanModal
  open={linking}
  orphan={primary}
  {name}
  {trackedPaths}
  onClose={() => (linking = false)}
  onPick={(path) => {
    linking = false;
    link(path);
  }}
  onScanned={() => onChanged()}
/>
